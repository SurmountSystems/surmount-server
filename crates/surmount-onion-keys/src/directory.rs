//! Signed public onion directory publication and merge.
//!
//! Private keys never leave this host. Restricted services
//! (`management-admin`, `replication`, `probes`) are omitted from the
//! public bundle even when a record forgot the `restricted` flag.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::types::{
    DIRECTORY_TTL_SECONDS, DirectoryConfig, Epoch, KeyError, NodeDirectory, NodeId,
    OnionDirectoryBundle, OnionRecord, PinnedDirectoryKey, PublicIdentitySet, QuorumCertificate,
    RoutingDirectory, SIGNED_ENVELOPE_DOMAIN, SIGNED_ENVELOPE_SCHEMA, SignedEnvelope,
    looks_like_private_key_material, service_is_restricted_by_name,
};

/// Linux `O_NOFOLLOW`. Spec 3.1: write with O_NOFOLLOW.
const O_NOFOLLOW: i32 = 0x20000;

const PAYLOAD_NODE_DIRECTORY: &str = "node_directory";
const PAYLOAD_ROUTING_DIRECTORY: &str = "routing_directory";
const PAYLOAD_QUORUM_VOTE: &str = "quorum_vote";

const PUBLIC_BUNDLE_NAME: &str = "directory.json";
const PRIVATE_BUNDLE_NAME: &str = "directory.json";
const NODE_ENVELOPE_NAME: &str = "node-directory.json";
const WATERMARK_NAME: &str = "watermark.json";
const LOCK_NAME: &str = ".onion-directory.lock";

/// Issued_at skew allowed into the future (spec section 3).
const MAX_FUTURE_SKEW_SECS: i64 = 30;

/// Publish this node's signed public directory. Restricted identities are
/// written only to the private directory and never appear in the envelope.
pub fn publish_node(
    config: &DirectoryConfig,
    identities: &PublicIdentitySet,
) -> Result<SignedEnvelope, KeyError> {
    if identities.node != config.node {
        return Err(KeyError::DirectoryVerify {
            detail: format!(
                "identity set node {} does not match directory node {}",
                identities.node, config.node
            ),
        });
    }
    ensure_dirs(config)?;
    let _lock = lock_dir(&config.public_directory)?;

    let public_records = public_records_from_set(identities);
    let private_records = private_records_from_set(identities);

    let payload = NodeDirectory {
        node: config.node,
        records: public_records,
    };
    let payload_json = serde_json::to_string(&payload).map_err(|e| KeyError::Io {
        path: None,
        detail: format!("node directory json: {e}"),
    })?;
    refuse_private_text(&payload_json)?;

    let now = unix_now()?;
    let ttl = if config.ttl_seconds == 0 {
        DIRECTORY_TTL_SECONDS
    } else {
        config.ttl_seconds
    };
    let expires_at = now.saturating_add(i64::try_from(ttl).unwrap_or(180));
    let mut envelope = SignedEnvelope {
        schema: SIGNED_ENVELOPE_SCHEMA,
        key_id: config.signing_key_id.clone(),
        node: config.node,
        sequence: config.sequence,
        epoch: config.epoch,
        issued_at: now,
        expires_at,
        payload_type: PAYLOAD_NODE_DIRECTORY.to_string(),
        payload: payload_json,
        signature: String::new(),
    };
    let signing_key = load_signing_key(config)?;
    sign_envelope(&signing_key, &mut envelope)?;
    if envelope.key_id != config.signing_key_id {
        return Err(KeyError::DirectoryVerify {
            detail: "signing_key_id does not match SHA-256 of the verifying key".to_string(),
        });
    }
    refuse_private_text(&envelope.payload)?;
    refuse_private_text(&envelope.signature)?;

    let private_payload = NodeDirectory {
        node: config.node,
        records: private_records,
    };
    write_json_atomic(
        &config.public_directory.join(NODE_ENVELOPE_NAME),
        &envelope,
        0o644,
    )?;
    write_json_atomic(
        &config.public_directory.join(PUBLIC_BUNDLE_NAME),
        &envelope,
        0o644,
    )?;
    write_json_atomic(
        &config.private_directory.join(PRIVATE_BUNDLE_NAME),
        &private_payload,
        0o600,
    )?;
    Ok(envelope)
}

/// Verify peer envelopes and the quorum certificate, then atomically write
/// the combined public bundle. Restricted records are stripped from public
/// output. Lower epochs and conflicting sequences fail closed.
pub fn merge_directory(
    config: &DirectoryConfig,
    incoming: &[SignedEnvelope],
    certificate: &QuorumCertificate,
) -> Result<OnionDirectoryBundle, KeyError> {
    ensure_dirs(config)?;
    let _lock = lock_dir(&config.public_directory)?;
    let now = unix_now()?;
    let previous = load_watermark(&config.private_directory)?;

    if certificate.epoch != config.epoch {
        return Err(KeyError::DirectoryVerify {
            detail: format!(
                "certificate epoch {} does not match config epoch {}",
                certificate.epoch.0, config.epoch.0
            ),
        });
    }
    if let Some(prev) = previous.as_ref()
        && certificate.epoch < prev.epoch
    {
        return Err(KeyError::DirectoryVerify {
            detail: format!(
                "epoch rollback: certificate {} is lower than watermark {}",
                certificate.epoch.0, prev.epoch.0
            ),
        });
    }

    verify_quorum_certificate(config, certificate, now)?;

    let mut nodes: Vec<SignedEnvelope> = Vec::with_capacity(incoming.len());
    let mut seen_nodes: BTreeSet<String> = BTreeSet::new();
    for env in incoming {
        verify_node_envelope(config, env, previous.as_ref(), now)?;
        if !seen_nodes.insert(env.node.as_str().to_string()) {
            return Err(KeyError::DirectoryVerify {
                detail: format!("conflicting sequences: duplicate node {}", env.node),
            });
        }
        let public_env = public_only_envelope(env)?;
        nodes.push(public_env);
    }

    let routing_payload = RoutingDirectory {
        active_node: certificate.writer,
        epoch: certificate.epoch,
        generation: config.sequence,
    };
    let routing_json = serde_json::to_string(&routing_payload).map_err(|e| KeyError::Io {
        path: None,
        detail: format!("routing json: {e}"),
    })?;
    let ttl = if config.ttl_seconds == 0 {
        DIRECTORY_TTL_SECONDS
    } else {
        config.ttl_seconds
    };
    let expires_at = now.saturating_add(i64::try_from(ttl).unwrap_or(180));
    let mut routing = SignedEnvelope {
        schema: SIGNED_ENVELOPE_SCHEMA,
        key_id: config.signing_key_id.clone(),
        node: config.node,
        sequence: config.sequence,
        epoch: config.epoch,
        issued_at: now,
        expires_at,
        payload_type: PAYLOAD_ROUTING_DIRECTORY.to_string(),
        payload: routing_json,
        signature: String::new(),
    };
    if config.node != certificate.writer {
        return Err(KeyError::DirectoryVerify {
            detail: "routing envelope must be signed by the writer recorded for this epoch"
                .to_string(),
        });
    }
    let signing_key = load_signing_key(config)?;
    sign_envelope(&signing_key, &mut routing)?;
    verify_envelope_signature(config, &routing, now)?;

    let bundle = OnionDirectoryBundle {
        nodes,
        routing,
        certificate: certificate.clone(),
    };
    refuse_private_text(&serde_json::to_string(&bundle).map_err(|e| KeyError::Io {
        path: None,
        detail: format!("bundle json: {e}"),
    })?)?;

    write_json_atomic(
        &config.public_directory.join(PUBLIC_BUNDLE_NAME),
        &bundle,
        0o644,
    )?;

    let mut next = previous.unwrap_or_else(|| DirectoryWatermark {
        epoch: certificate.epoch,
        sequences: BTreeMap::new(),
    });
    next.epoch = certificate.epoch;
    for env in incoming {
        next.sequences
            .insert(env.node.as_str().to_string(), env.sequence);
    }
    write_json_atomic(&config.private_directory.join(WATERMARK_NAME), &next, 0o600)?;
    Ok(bundle)
}

fn public_records_from_set(identities: &PublicIdentitySet) -> Vec<OnionRecord> {
    identities
        .identities
        .iter()
        .map(|id| id.as_onion_record())
        .filter(record_is_public)
        .collect()
}

fn private_records_from_set(identities: &PublicIdentitySet) -> Vec<OnionRecord> {
    identities
        .identities
        .iter()
        .filter(|id| !record_is_public(&id.as_onion_record()))
        .map(|id| {
            let mut rec = id.as_onion_record();
            rec.restricted = true;
            rec
        })
        .collect()
}

fn record_is_public(record: &OnionRecord) -> bool {
    !record.restricted && !service_is_restricted_by_name(&record.service)
}

fn public_only_envelope(env: &SignedEnvelope) -> Result<SignedEnvelope, KeyError> {
    let mut dir: NodeDirectory =
        serde_json::from_str(&env.payload).map_err(|e| KeyError::DirectoryVerify {
            detail: format!("node directory payload: {e}"),
        })?;
    dir.records.retain(record_is_public);
    for rec in &mut dir.records {
        rec.restricted = false;
    }
    // The signed payload must already exclude restricted services. Do not
    // rewrite bytes (that would invalidate the signature). Reject instead.
    let filtered = serde_json::to_string(&dir).map_err(|e| KeyError::Io {
        path: None,
        detail: format!("filtered node directory: {e}"),
    })?;
    if filtered != env.payload {
        return Err(KeyError::DirectoryVerify {
            detail: "signed node directory contains restricted services".to_string(),
        });
    }
    Ok(env.clone())
}

fn verify_node_envelope(
    config: &DirectoryConfig,
    env: &SignedEnvelope,
    previous: Option<&DirectoryWatermark>,
    now: i64,
) -> Result<(), KeyError> {
    if env.payload_type != PAYLOAD_NODE_DIRECTORY {
        return Err(KeyError::DirectoryVerify {
            detail: format!(
                "expected payload_type {PAYLOAD_NODE_DIRECTORY}, got {}",
                env.payload_type
            ),
        });
    }
    verify_envelope_signature(config, env, now)?;
    let dir: NodeDirectory =
        serde_json::from_str(&env.payload).map_err(|e| KeyError::DirectoryVerify {
            detail: format!("node directory payload: {e}"),
        })?;
    if dir.node != env.node {
        return Err(KeyError::DirectoryVerify {
            detail: "a node may sign only its own NodeDirectory".to_string(),
        });
    }
    if dir.records.iter().any(|r| !record_is_public(r)) {
        return Err(KeyError::DirectoryVerify {
            detail: "signed node directory contains restricted services".to_string(),
        });
    }
    if let Some(prev) = previous {
        if env.epoch < prev.epoch {
            return Err(KeyError::DirectoryVerify {
                detail: format!(
                    "epoch rollback: envelope {} is lower than watermark {}",
                    env.epoch.0, prev.epoch.0
                ),
            });
        }
        if let Some(seq) = prev.sequences.get(env.node.as_str()) {
            if env.sequence < *seq {
                return Err(KeyError::DirectoryVerify {
                    detail: format!(
                        "sequence rollback for {}: {} < {}",
                        env.node, env.sequence, seq
                    ),
                });
            }
            if env.sequence == *seq && env.epoch == prev.epoch {
                return Err(KeyError::DirectoryVerify {
                    detail: format!("conflicting sequence {} for {}", env.sequence, env.node),
                });
            }
        }
    }
    Ok(())
}

fn verify_quorum_certificate(
    config: &DirectoryConfig,
    certificate: &QuorumCertificate,
    now: i64,
) -> Result<(), KeyError> {
    if certificate.votes.len() < 2 {
        return Err(KeyError::DirectoryVerify {
            detail: "quorum certificate requires two distinct pinned voters".to_string(),
        });
    }
    let mut voters: BTreeSet<String> = BTreeSet::new();
    for vote in &certificate.votes {
        if vote.payload_type != PAYLOAD_QUORUM_VOTE {
            return Err(KeyError::DirectoryVerify {
                detail: format!("vote payload_type must be {PAYLOAD_QUORUM_VOTE}"),
            });
        }
        verify_envelope_signature(config, vote, now)?;
        let body: QuorumVotePayload =
            serde_json::from_str(&vote.payload).map_err(|e| KeyError::DirectoryVerify {
                detail: format!("quorum vote payload: {e}"),
            })?;
        if body.epoch != certificate.epoch || body.writer != certificate.writer {
            return Err(KeyError::DirectoryVerify {
                detail: "vote does not certify the certificate epoch and writer".to_string(),
            });
        }
        if !voters.insert(vote.key_id.clone()) {
            return Err(KeyError::DirectoryVerify {
                detail: "quorum voters must be distinct".to_string(),
            });
        }
    }
    if voters.len() < 2 {
        return Err(KeyError::DirectoryVerify {
            detail: "quorum certificate requires two distinct pinned voters".to_string(),
        });
    }
    Ok(())
}

fn verify_envelope_signature(
    config: &DirectoryConfig,
    env: &SignedEnvelope,
    now: i64,
) -> Result<(), KeyError> {
    if env.schema != SIGNED_ENVELOPE_SCHEMA {
        return Err(KeyError::DirectoryVerify {
            detail: format!("unsupported envelope schema {}", env.schema),
        });
    }
    if now > env.expires_at {
        return Err(KeyError::DirectoryVerify {
            detail: "envelope expired".to_string(),
        });
    }
    if env.issued_at > now.saturating_add(MAX_FUTURE_SKEW_SECS) {
        return Err(KeyError::DirectoryVerify {
            detail: "issued_at is more than 30 seconds in the future".to_string(),
        });
    }
    let pin = pin_for(config, env.node, &env.key_id)?;
    let vk_bytes = STANDARD
        .decode(pin.public_ed25519.as_bytes())
        .map_err(|e| KeyError::DirectoryVerify {
            detail: format!("pinned public key base64: {e}"),
        })?;
    let vk_arr: [u8; 32] =
        vk_bytes
            .as_slice()
            .try_into()
            .map_err(|_| KeyError::DirectoryVerify {
                detail: "pinned public key must be 32 bytes".to_string(),
            })?;
    let computed = key_id_hex(&vk_arr);
    if computed != env.key_id {
        return Err(KeyError::DirectoryVerify {
            detail: "key_id does not match SHA-256 of the pinned public key".to_string(),
        });
    }
    let verifying = VerifyingKey::from_bytes(&vk_arr).map_err(|e| KeyError::Crypto {
        detail: format!("verifying key: {e}"),
    })?;
    let sig_bytes =
        STANDARD
            .decode(env.signature.as_bytes())
            .map_err(|e| KeyError::DirectoryVerify {
                detail: format!("signature base64: {e}"),
            })?;
    let sig_arr: [u8; 64] =
        sig_bytes
            .as_slice()
            .try_into()
            .map_err(|_| KeyError::DirectoryVerify {
                detail: "signature must be 64 bytes".to_string(),
            })?;
    let signature = Signature::from_bytes(&sig_arr);
    let message = canonical_bytes(env)?;
    verifying
        .verify(&message, &signature)
        .map_err(|_| KeyError::DirectoryVerify {
            detail: "envelope signature mismatch".to_string(),
        })?;
    Ok(())
}

fn pin_for<'a>(
    config: &'a DirectoryConfig,
    node: NodeId,
    key_id: &str,
) -> Result<&'a PinnedDirectoryKey, KeyError> {
    let Some(pin) = config.trusted_keys.iter().find(|p| p.key_id == key_id) else {
        return Err(KeyError::DirectoryVerify {
            detail: "unknown directory signing key".to_string(),
        });
    };
    if pin.node != node {
        return Err(KeyError::DirectoryVerify {
            detail: "directory signing key is not pinned to the claimed node".to_string(),
        });
    }
    Ok(pin)
}

fn sign_envelope(key: &SigningKey, envelope: &mut SignedEnvelope) -> Result<(), KeyError> {
    let vk = key.verifying_key();
    let key_id = key_id_hex(vk.as_bytes());
    envelope.schema = SIGNED_ENVELOPE_SCHEMA;
    envelope.key_id = key_id;
    let message = canonical_bytes(envelope)?;
    let signature = key.sign(&message);
    envelope.signature = STANDARD.encode(signature.to_bytes());
    Ok(())
}

fn canonical_bytes(envelope: &SignedEnvelope) -> Result<Vec<u8>, KeyError> {
    let mut buf = Vec::new();
    append_field(&mut buf, SIGNED_ENVELOPE_DOMAIN.as_bytes());
    append_field(&mut buf, envelope.schema.to_string().as_bytes());
    append_field(&mut buf, envelope.key_id.as_bytes());
    append_field(&mut buf, envelope.node.as_str().as_bytes());
    append_field(&mut buf, envelope.sequence.to_string().as_bytes());
    append_field(&mut buf, envelope.epoch.0.to_string().as_bytes());
    append_field(&mut buf, envelope.issued_at.to_string().as_bytes());
    append_field(&mut buf, envelope.expires_at.to_string().as_bytes());
    append_field(&mut buf, envelope.payload_type.as_bytes());
    append_field(&mut buf, envelope.payload.as_bytes());
    Ok(buf)
}

fn append_field(buf: &mut Vec<u8>, bytes: &[u8]) {
    let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    buf.extend_from_slice(&len.to_be_bytes());
    buf.extend_from_slice(bytes);
}

fn load_signing_key(config: &DirectoryConfig) -> Result<SigningKey, KeyError> {
    let path = &config.signing_key_path;
    let meta = fs::metadata(path).map_err(|e| KeyError::ConfigMissing {
        path: Some(path.clone()),
        detail: format!("signing key: {e}"),
    })?;
    let mode = meta.permissions().mode() & 0o777;
    if mode & 0o077 != 0 {
        return Err(KeyError::WrongPermission {
            path: path.clone(),
            detail: format!("signing key mode {mode:o} must be 0600"),
        });
    }
    let bytes = fs::read(path).map_err(|e| KeyError::Io {
        path: Some(path.clone()),
        detail: format!("read signing key: {e}"),
    })?;
    let seed = signing_seed_from_bytes(&bytes, path)?;
    Ok(SigningKey::from_bytes(&seed))
}

fn signing_seed_from_bytes(bytes: &[u8], path: &Path) -> Result<[u8; 32], KeyError> {
    if bytes.len() == 32 {
        let mut seed = [0u8; 32];
        seed.copy_from_slice(bytes);
        return Ok(seed);
    }
    let text = std::str::from_utf8(bytes)
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit()) {
        let mut seed = [0u8; 32];
        for i in 0..32 {
            seed[i] = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).map_err(|_| {
                KeyError::IdentityCorrupt {
                    service: "directory-signing".to_string(),
                    detail: "invalid hex signing seed".to_string(),
                }
            })?;
        }
        return Ok(seed);
    }
    Err(KeyError::IdentityCorrupt {
        service: "directory-signing".to_string(),
        detail: format!("signing key at {} is not a 32-byte seed", path.display()),
    })
}

fn key_id_hex(public: &[u8]) -> String {
    let digest = Sha256::digest(public);
    hex_lower(&digest)
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn unix_now() -> Result<i64, KeyError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .map_err(|e| KeyError::Crypto {
            detail: format!("system clock: {e}"),
        })
}

fn ensure_dirs(config: &DirectoryConfig) -> Result<(), KeyError> {
    mkdir_mode(&config.public_directory, 0o755)?;
    mkdir_mode(&config.private_directory, 0o700)?;
    Ok(())
}

fn mkdir_mode(path: &Path, mode: u32) -> Result<(), KeyError> {
    if path.exists() {
        return Ok(());
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(mode)
        .create(path)
        .map_err(|e| KeyError::Io {
            path: Some(path.to_path_buf()),
            detail: format!("mkdir: {e}"),
        })
}

fn lock_dir(dir: &Path) -> Result<File, KeyError> {
    let path = dir.join(LOCK_NAME);
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .mode(0o600)
        .open(&path)
        .map_err(|e| KeyError::Io {
            path: Some(path.clone()),
            detail: format!("open lock: {e}"),
        })?;
    file.lock().map_err(|e| KeyError::Io {
        path: Some(path),
        detail: format!("file lock: {e}"),
    })?;
    Ok(file)
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T, mode: u32) -> Result<(), KeyError> {
    let json = serde_json::to_vec(value).map_err(|e| KeyError::Io {
        path: Some(path.to_path_buf()),
        detail: format!("json: {e}"),
    })?;
    refuse_private_text(std::str::from_utf8(&json).unwrap_or(""))?;
    atomic_write(path, &json, mode)
}

fn refuse_private_text(text: &str) -> Result<(), KeyError> {
    if looks_like_private_key_material(text) {
        return Err(KeyError::Forbidden {
            detail: "refusing to write private key material into a directory file".to_string(),
        });
    }
    Ok(())
}

fn atomic_write(path: &Path, bytes: &[u8], mode: u32) -> Result<(), KeyError> {
    let parent = path.parent().ok_or_else(|| KeyError::Io {
        path: Some(path.to_path_buf()),
        detail: "path has no parent directory".to_string(),
    })?;
    mkdir_mode(parent, if mode & 0o077 == 0 { 0o700 } else { 0o755 })?;
    let tmp = parent.join(format!(
        ".{}.tmp",
        path.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("directory")
    ));
    {
        let mut opts = OpenOptions::new();
        opts.write(true).create(true).truncate(true).mode(mode);
        opts.custom_flags(O_NOFOLLOW);
        let mut file = opts.open(&tmp).map_err(|e| KeyError::Io {
            path: Some(tmp.clone()),
            detail: format!("create temp: {e}"),
        })?;
        file.write_all(bytes).map_err(|e| KeyError::Io {
            path: Some(tmp.clone()),
            detail: format!("write: {e}"),
        })?;
        file.sync_all().map_err(|e| KeyError::Io {
            path: Some(tmp.clone()),
            detail: format!("fsync file: {e}"),
        })?;
    }
    fs::set_permissions(&tmp, fs::Permissions::from_mode(mode)).map_err(|e| KeyError::Io {
        path: Some(tmp.clone()),
        detail: format!("chmod: {e}"),
    })?;
    fs::rename(&tmp, path).map_err(|e| KeyError::Io {
        path: Some(path.to_path_buf()),
        detail: format!("rename: {e}"),
    })?;
    fsync_dir(parent)?;
    Ok(())
}

fn fsync_dir(dir: &Path) -> Result<(), KeyError> {
    let file = File::open(dir).map_err(|e| KeyError::Io {
        path: Some(dir.to_path_buf()),
        detail: format!("open dir: {e}"),
    })?;
    file.sync_all().map_err(|e| KeyError::Io {
        path: Some(dir.to_path_buf()),
        detail: format!("fsync dir: {e}"),
    })?;
    Ok(())
}

fn load_watermark(private_directory: &Path) -> Result<Option<DirectoryWatermark>, KeyError> {
    let path = private_directory.join(WATERMARK_NAME);
    match fs::read(&path) {
        Ok(bytes) => {
            let wm = serde_json::from_slice(&bytes).map_err(|e| KeyError::DirectoryVerify {
                detail: format!("watermark json: {e}"),
            })?;
            Ok(Some(wm))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(KeyError::Io {
            path: Some(path),
            detail: format!("read watermark: {e}"),
        }),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DirectoryWatermark {
    epoch: Epoch,
    sequences: BTreeMap<String, u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct QuorumVotePayload {
    epoch: Epoch,
    writer: NodeId,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{OnionEndpoint, PublicIdentity};
    use std::path::PathBuf;

    fn temp_root(label: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "onion-keys-1b2-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn fill_seed() -> [u8; 32] {
        let mut seed = [0u8; 32];
        getrandom::fill(&mut seed).expect("getrandom");
        seed
    }

    fn write_signing_key(dir: &Path, node: NodeId) -> (PathBuf, SigningKey, PinnedDirectoryKey) {
        let seed = fill_seed();
        let sk = SigningKey::from_bytes(&seed);
        let vk = sk.verifying_key();
        let path = dir.join(format!("directory-{}.ed25519", node.as_str()));
        fs::write(&path, sk.to_bytes()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let pin = PinnedDirectoryKey {
            node,
            key_id: key_id_hex(vk.as_bytes()),
            public_ed25519: STANDARD.encode(vk.as_bytes()),
        };
        (path, sk, pin)
    }

    fn sample_identity(service: &str, onion: &str, restricted: bool) -> PublicIdentity {
        PublicIdentity {
            node: NodeId::Surmount1,
            service: service.to_string(),
            nickname: service.to_string(),
            onion: onion.to_string(),
            restricted,
            key_id: "aa".into(),
            public_ed25519: "AA".into(),
            endpoints: vec![OnionEndpoint {
                virtual_port: 80,
                protocol: "http".to_string(),
            }],
            clearnet_hosts: vec![],
        }
    }

    fn dir_config(
        root: &Path,
        node: NodeId,
        key_path: PathBuf,
        pin: PinnedDirectoryKey,
        trusted: Vec<PinnedDirectoryKey>,
        sequence: u64,
        epoch: u64,
    ) -> DirectoryConfig {
        DirectoryConfig {
            node,
            public_directory: root.join("onion-public"),
            private_directory: root.join("onion-private"),
            signing_key_path: key_path,
            signing_key_id: pin.key_id,
            sequence,
            epoch: Epoch(epoch),
            ttl_seconds: 180,
            incoming_dir: None,
            certificate_path: None,
            trusted_keys: trusted,
        }
    }

    fn sign_vote(
        key: &SigningKey,
        node: NodeId,
        epoch: Epoch,
        writer: NodeId,
        sequence: u64,
    ) -> SignedEnvelope {
        let payload = serde_json::to_string(&QuorumVotePayload { epoch, writer }).unwrap();
        let now = unix_now().unwrap();
        let mut env = SignedEnvelope {
            schema: SIGNED_ENVELOPE_SCHEMA,
            key_id: String::new(),
            node,
            sequence,
            epoch,
            issued_at: now,
            expires_at: now + 180,
            payload_type: PAYLOAD_QUORUM_VOTE.to_string(),
            payload,
            signature: String::new(),
        };
        sign_envelope(key, &mut env).unwrap();
        env
    }

    #[test]
    fn onion_public_directory_excludes_restricted_services() {
        let root = temp_root("public-dir");
        let (key_path, _sk, pin) = write_signing_key(&root, NodeId::Surmount1);
        let cfg = dir_config(
            &root,
            NodeId::Surmount1,
            key_path,
            pin.clone(),
            vec![pin],
            1,
            7,
        );
        let admin_onion = "adminrestrictedaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion";
        let repl_onion = "replrestrictedaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion";
        let probes_onion = "probesrestrictedaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion";
        let dir_onion = "directorypublicaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion";
        let mail_onion = "mailpublicaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion";
        let mut set = PublicIdentitySet::new(NodeId::Surmount1);
        set.identities.extend([
            sample_identity("directory", dir_onion, false),
            sample_identity("mail-smtp", mail_onion, false),
            sample_identity("management-admin", admin_onion, true),
            sample_identity("replication", repl_onion, true),
            sample_identity("probes", probes_onion, true),
            sample_identity("probes", probes_onion, false),
        ]);
        let env = publish_node(&cfg, &set).expect("publish_node");
        let payload = &env.payload;
        assert!(
            !payload.contains("management-admin"),
            "public payload leaked management-admin: {payload}"
        );
        assert!(
            !payload.contains("replication"),
            "public payload leaked replication: {payload}"
        );
        assert!(
            !payload.contains("\"probes\""),
            "public payload leaked probes: {payload}"
        );
        assert!(
            !payload.contains(admin_onion),
            "public payload leaked admin onion: {payload}"
        );
        assert!(
            !payload.contains(repl_onion),
            "public payload leaked replication onion: {payload}"
        );
        assert!(
            !payload.contains(probes_onion),
            "public payload leaked probes onion: {payload}"
        );
        assert!(payload.contains("directory"), "{payload}");
        assert!(payload.contains(dir_onion), "{payload}");
        assert!(payload.contains("mail-smtp"), "{payload}");
        let node_dir: NodeDirectory = serde_json::from_str(payload).expect("payload json");
        assert!(
            node_dir.records.iter().all(|r| !r.restricted),
            "public records must not be marked restricted"
        );
        assert!(
            node_dir
                .records
                .iter()
                .all(|r| !service_is_restricted_by_name(&r.service)),
            "public records still name a restricted service"
        );
        let public_text =
            fs::read_to_string(cfg.public_directory.join(PUBLIC_BUNDLE_NAME)).expect("public file");
        assert!(
            !public_text.contains(admin_onion),
            "public directory.json leaked admin onion: {public_text}"
        );
        assert!(
            !public_text.contains(repl_onion),
            "public directory.json leaked replication onion: {public_text}"
        );
        assert!(
            !public_text.contains(probes_onion),
            "public directory.json leaked probes onion: {public_text}"
        );
        assert!(
            !public_text.contains("management-admin"),
            "public directory.json leaked management-admin: {public_text}"
        );
        let private_text = fs::read_to_string(cfg.private_directory.join(PRIVATE_BUNDLE_NAME))
            .expect("private file");
        assert!(
            private_text.contains(admin_onion),
            "private directory must keep admin onion"
        );
        assert!(
            private_text.contains(repl_onion),
            "private directory must keep replication onion"
        );
        assert!(
            private_text.contains(probes_onion),
            "private directory must keep probes onion"
        );
        assert!(!looks_like_private_key_material(&env.payload));
        assert!(!looks_like_private_key_material(&public_text));
        assert!(!looks_like_private_key_material(&env.signature));
    }

    #[test]
    fn onion_directory_signature_and_epoch_verified() {
        let root = temp_root("sig-epoch");
        let (key_a, sk_a, pin_a) = write_signing_key(&root, NodeId::Surmount1);
        let (key_b, sk_b, pin_b) = write_signing_key(&root, NodeId::Surmount2);
        let trusted = vec![pin_a.clone(), pin_b.clone()];
        let cfg_a = dir_config(
            &root.join("n1"),
            NodeId::Surmount1,
            key_a,
            pin_a.clone(),
            trusted.clone(),
            3,
            11,
        );
        let cfg_b_root = root.join("n2");
        fs::create_dir_all(&cfg_b_root).unwrap();
        let cfg_b = dir_config(
            &cfg_b_root,
            NodeId::Surmount2,
            key_b,
            pin_b.clone(),
            trusted.clone(),
            3,
            11,
        );

        let mut set_a = PublicIdentitySet::new(NodeId::Surmount1);
        set_a.identities.push(sample_identity(
            "directory",
            "directoryoneaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion",
            false,
        ));
        let mut set_b = PublicIdentitySet::new(NodeId::Surmount2);
        let mut id_b = sample_identity(
            "directory",
            "directorytwoaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion",
            false,
        );
        id_b.node = NodeId::Surmount2;
        set_b.identities.push(id_b);

        let env_a = publish_node(&cfg_a, &set_a).expect("publish a");
        let env_b = publish_node(&cfg_b, &set_b).expect("publish b");
        verify_envelope_signature(&cfg_a, &env_a, unix_now().unwrap()).expect("env a verifies");
        verify_envelope_signature(&cfg_b, &env_b, unix_now().unwrap()).expect("env b verifies");

        let cert = QuorumCertificate {
            epoch: Epoch(11),
            writer: NodeId::Surmount1,
            votes: vec![
                sign_vote(&sk_a, NodeId::Surmount1, Epoch(11), NodeId::Surmount1, 3),
                sign_vote(&sk_b, NodeId::Surmount2, Epoch(11), NodeId::Surmount1, 3),
            ],
        };

        let mut tampered = env_b.clone();
        tampered.payload = tampered.payload.replacen('d', "D", 1);
        let tamper_err = merge_directory(&cfg_a, &[env_a.clone(), tampered], &cert)
            .expect_err("tampered payload must fail");
        match tamper_err {
            KeyError::DirectoryVerify { detail } => {
                assert!(
                    detail.contains("signature") || detail.contains("payload"),
                    "unexpected tamper detail: {detail}"
                );
            }
            other => panic!("tamper must be DirectoryVerify, got {other}"),
        }

        let bundle = merge_directory(&cfg_a, &[env_a.clone(), env_b.clone()], &cert)
            .expect("valid bundle must pass");
        assert_eq!(bundle.nodes.len(), 2);
        assert_eq!(bundle.certificate.epoch, Epoch(11));
        verify_envelope_signature(&cfg_a, &bundle.routing, unix_now().unwrap())
            .expect("routing signature");

        let cfg_rollback = DirectoryConfig {
            sequence: 4,
            epoch: Epoch(10),
            ..cfg_a.clone()
        };
        let cert_rollback = QuorumCertificate {
            epoch: Epoch(10),
            writer: NodeId::Surmount1,
            votes: vec![
                sign_vote(&sk_a, NodeId::Surmount1, Epoch(10), NodeId::Surmount1, 4),
                sign_vote(&sk_b, NodeId::Surmount2, Epoch(10), NodeId::Surmount1, 4),
            ],
        };
        let mut env_a_old = env_a.clone();
        env_a_old.epoch = Epoch(10);
        env_a_old.sequence = 4;
        sign_envelope(&sk_a, &mut env_a_old).unwrap();
        let mut env_b_old = env_b.clone();
        env_b_old.epoch = Epoch(10);
        env_b_old.sequence = 4;
        sign_envelope(&sk_b, &mut env_b_old).unwrap();
        let rollback_err = merge_directory(&cfg_rollback, &[env_a_old, env_b_old], &cert_rollback)
            .expect_err("epoch rollback must fail");
        match rollback_err {
            KeyError::DirectoryVerify { detail } => {
                assert!(
                    detail.contains("rollback") || detail.contains("lower"),
                    "unexpected rollback detail: {detail}"
                );
            }
            other => panic!("rollback must be DirectoryVerify, got {other}"),
        }
    }
}
