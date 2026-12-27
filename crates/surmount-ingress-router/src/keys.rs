//! Per-host WireGuard and Ed25519 mTLS identity (`keys init`).
//!
//! Private keys stay on this machine. The operator exchanges public-key
//! bundles and pins them in Nix. No command copies a private key to another
//! host. Paths under `/nix/store` are refused. rustls peer certificates in
//! tests are generated in memory and are never these host private keys.

use std::collections::HashMap;
use std::fmt;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::types::{
    EX_CONFIG, Epoch, NodeId, SIGNED_ENVELOPE_DOMAIN, SIGNED_ENVELOPE_SCHEMA, SignedEnvelope,
    looks_like_private_key_material,
};

/// Linux `O_NOFOLLOW`. Spec 3.1: write with O_NOFOLLOW.
const O_NOFOLLOW: i32 = 0x20000;

/// Host-local key directory layout. Private files are 0600; the directory is 0700.
pub const ED25519_SEED_NAME: &str = "mtls-ed25519.key";
pub const WIREGUARD_SEED_NAME: &str = "wireguard.key";
pub const PUBLIC_BUNDLE_NAME: &str = "public-bundle.json";
pub const KEYS_LOCK_NAME: &str = "keys.lock";

/// Public half of a host identity. Never contains private key bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicKeyBundle {
    pub node: NodeId,
    pub key_id: String,
    pub ed25519_public: String,
    pub wireguard_public: String,
}

impl PublicKeyBundle {
    pub fn to_json(&self) -> Result<String, KeyError> {
        serde_json::to_string(self).map_err(|e| KeyError::Io {
            path: None,
            detail: e.to_string(),
        })
    }
}

/// Local signing material. Drop this type instead of serializing it.
pub struct HostSigningKeys {
    pub node: NodeId,
    pub key_id: String,
    signing: SigningKey,
    wireguard_seed: [u8; 32],
}

impl fmt::Debug for HostSigningKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostSigningKeys")
            .field("node", &self.node)
            .field("key_id", &self.key_id)
            .finish_non_exhaustive()
    }
}

impl HostSigningKeys {
    pub fn signing_key(&self) -> &SigningKey {
        &self.signing
    }

    pub fn verifying_key(&self) -> VerifyingKey {
        self.signing.verifying_key()
    }

    pub fn public_bundle(&self) -> PublicKeyBundle {
        PublicKeyBundle {
            node: self.node,
            key_id: self.key_id.clone(),
            ed25519_public: hex_encode(self.verifying_key().as_bytes()),
            wireguard_public: wireguard_public_hex(&self.wireguard_seed),
        }
    }

    /// In-memory identity for tests and local signing. Never writes a private key.
    pub fn generate(node: NodeId) -> Result<Self, KeyError> {
        let ed_seed = random_seed()?;
        let wg_seed = random_seed()?;
        let signing = SigningKey::from_bytes(&ed_seed);
        Ok(Self {
            node,
            key_id: key_id_hex(signing.verifying_key().as_bytes()),
            signing,
            wireguard_seed: wg_seed,
        })
    }

    pub fn verifying_key_bytes(&self) -> [u8; 32] {
        *self.verifying_key().as_bytes()
    }
}

/// Errors from `keys init`. Display never includes private key bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyError {
    Entropy,
    KeyInNixStore {
        path: PathBuf,
    },
    PrivateKeyInPath {
        path: PathBuf,
    },
    Io {
        path: Option<PathBuf>,
        detail: String,
    },
    Corrupt {
        path: PathBuf,
        detail: String,
    },
    BadSignature,
    UnknownKey {
        node: NodeId,
    },
    StaleEpoch {
        current: u64,
        attempted: u64,
    },
    Expired,
    FutureIssued,
    CopyForbidden,
}

impl KeyError {
    pub fn exit_code(&self) -> i32 {
        EX_CONFIG
    }
}

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Entropy => f.write_str("getrandom entropy is unavailable"),
            Self::KeyInNixStore { path } => {
                write!(
                    f,
                    "private key path must not be under /nix/store: {}",
                    path.display()
                )
            }
            Self::PrivateKeyInPath { path } => {
                write!(
                    f,
                    "refusing path that looks like private key material: {}",
                    path.display()
                )
            }
            Self::Io { path, detail } => match path {
                Some(p) => write!(f, "keys {}: {detail}", p.display()),
                None => write!(f, "keys: {detail}"),
            },
            Self::Corrupt { path, detail } => {
                write!(f, "corrupt key file {}: {detail}", path.display())
            }
            Self::BadSignature => f.write_str("envelope signature is missing or invalid"),
            Self::UnknownKey { node } => {
                write!(f, "no pinned public key for {node}")
            }
            Self::StaleEpoch { current, attempted } => {
                write!(f, "stale envelope epoch {attempted} (have {current})")
            }
            Self::Expired => f.write_str("envelope is expired"),
            Self::FutureIssued => {
                f.write_str("envelope issued_at is more than 30 seconds in the future")
            }
            Self::CopyForbidden => f.write_str("per-host keys are never copied to another machine"),
        }
    }
}

impl std::error::Error for KeyError {}

impl From<io::Error> for KeyError {
    fn from(err: io::Error) -> Self {
        Self::Io {
            path: None,
            detail: err.to_string(),
        }
    }
}

/// Generate or reuse this host's keys. Second init preserves existing files.
pub fn keys_init(node: NodeId, secrets_dir: &Path) -> Result<PublicKeyBundle, KeyError> {
    let keys = load_or_create_keys(node, secrets_dir)?;
    let bundle = keys.public_bundle();
    let json = bundle.to_json()?;
    if looks_like_private_key_material(&json) {
        return Err(KeyError::Io {
            path: Some(secrets_dir.join(PUBLIC_BUNDLE_NAME)),
            detail: "public bundle looks like private key material".to_string(),
        });
    }
    atomic_write(secrets_dir.join(PUBLIC_BUNDLE_NAME), json.as_bytes(), 0o644)?;
    Ok(bundle)
}

/// Load signing keys from a directory created by `keys_init`. Never copies them.
pub fn load_host_keys(node: NodeId, secrets_dir: &Path) -> Result<HostSigningKeys, KeyError> {
    refuse_nix_store(secrets_dir)?;
    let ed_path = secrets_dir.join(ED25519_SEED_NAME);
    let wg_path = secrets_dir.join(WIREGUARD_SEED_NAME);
    let ed_seed = read_seed(&ed_path)?;
    let wg_seed = read_seed(&wg_path)?;
    let signing = SigningKey::from_bytes(&ed_seed);
    let key_id = key_id_hex(signing.verifying_key().as_bytes());
    Ok(HostSigningKeys {
        node,
        key_id,
        signing,
        wireguard_seed: wg_seed,
    })
}

fn load_or_create_keys(node: NodeId, secrets_dir: &Path) -> Result<HostSigningKeys, KeyError> {
    refuse_nix_store(secrets_dir)?;
    ensure_private_dir(secrets_dir)?;
    let _lock = exclusive_lock(secrets_dir)?;
    let ed_path = secrets_dir.join(ED25519_SEED_NAME);
    let wg_path = secrets_dir.join(WIREGUARD_SEED_NAME);
    if ed_path.exists() || wg_path.exists() {
        return load_host_keys(node, secrets_dir);
    }
    let ed_seed = random_seed()?;
    let wg_seed = random_seed()?;
    atomic_write(&ed_path, &ed_seed, 0o600)?;
    atomic_write(&wg_path, &wg_seed, 0o600)?;
    let signing = SigningKey::from_bytes(&ed_seed);
    let key_id = key_id_hex(signing.verifying_key().as_bytes());
    Ok(HostSigningKeys {
        node,
        key_id,
        signing,
        wireguard_seed: wg_seed,
    })
}

fn refuse_nix_store(path: &Path) -> Result<(), KeyError> {
    let text = path.to_string_lossy();
    if text.contains("/nix/store/") || text.starts_with("/nix/store") {
        return Err(KeyError::KeyInNixStore {
            path: path.to_path_buf(),
        });
    }
    if looks_like_private_key_material(&text) {
        return Err(KeyError::PrivateKeyInPath {
            path: path.to_path_buf(),
        });
    }
    Ok(())
}

fn ensure_private_dir(path: &Path) -> Result<(), KeyError> {
    if path.exists() {
        let meta = fs::metadata(path).map_err(|e| KeyError::Io {
            path: Some(path.to_path_buf()),
            detail: e.to_string(),
        })?;
        if !meta.is_dir() {
            return Err(KeyError::Io {
                path: Some(path.to_path_buf()),
                detail: "secrets path is not a directory".to_string(),
            });
        }
        let mut perms = meta.permissions();
        perms.set_mode(0o700);
        fs::set_permissions(path, perms).map_err(|e| KeyError::Io {
            path: Some(path.to_path_buf()),
            detail: e.to_string(),
        })?;
        return Ok(());
    }
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(path)
        .map_err(|e| KeyError::Io {
            path: Some(path.to_path_buf()),
            detail: e.to_string(),
        })
}

fn exclusive_lock(dir: &Path) -> Result<fs::File, KeyError> {
    let path = dir.join(KEYS_LOCK_NAME);
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(O_NOFOLLOW)
        .open(&path)
        .map_err(|e| KeyError::Io {
            path: Some(path.clone()),
            detail: e.to_string(),
        })?;
    rustix::fs::flock(&file, rustix::fs::FlockOperation::LockExclusive).map_err(|e| {
        KeyError::Io {
            path: Some(path),
            detail: e.to_string(),
        }
    })?;
    Ok(file)
}

fn random_seed() -> Result<[u8; 32], KeyError> {
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|_| KeyError::Entropy)?;
    Ok(seed)
}

fn read_seed(path: &Path) -> Result<[u8; 32], KeyError> {
    let meta = fs::metadata(path).map_err(|e| KeyError::Io {
        path: Some(path.to_path_buf()),
        detail: e.to_string(),
    })?;
    let mode = meta.permissions().mode() & 0o777;
    if mode & 0o077 != 0 {
        return Err(KeyError::Corrupt {
            path: path.to_path_buf(),
            detail: format!("mode {mode:o} must be 0600"),
        });
    }
    let bytes = fs::read(path).map_err(|e| KeyError::Io {
        path: Some(path.to_path_buf()),
        detail: e.to_string(),
    })?;
    if bytes.len() != 32 {
        return Err(KeyError::Corrupt {
            path: path.to_path_buf(),
            detail: format!("expected 32 bytes, got {}", bytes.len()),
        });
    }
    let mut seed = [0u8; 32];
    seed.copy_from_slice(&bytes);
    Ok(seed)
}

fn atomic_write(path: impl AsRef<Path>, bytes: &[u8], mode: u32) -> Result<(), KeyError> {
    let path = path.as_ref();
    let parent = path.parent().ok_or_else(|| KeyError::Io {
        path: Some(path.to_path_buf()),
        detail: "path has no parent directory".to_string(),
    })?;
    let tmp = parent.join(format!(
        ".{}.tmp",
        path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "key".to_string())
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(mode)
        .custom_flags(O_NOFOLLOW)
        .open(&tmp)
        .map_err(|e| KeyError::Io {
            path: Some(tmp.clone()),
            detail: e.to_string(),
        })?;
    file.write_all(bytes).map_err(|e| KeyError::Io {
        path: Some(tmp.clone()),
        detail: e.to_string(),
    })?;
    file.sync_all().map_err(|e| KeyError::Io {
        path: Some(tmp.clone()),
        detail: e.to_string(),
    })?;
    drop(file);
    fs::rename(&tmp, path).map_err(|e| KeyError::Io {
        path: Some(path.to_path_buf()),
        detail: e.to_string(),
    })?;
    if let Ok(dir) = fs::File::open(parent) {
        let _ = dir.sync_all();
    }
    Ok(())
}

pub fn key_id_hex(public: &[u8]) -> String {
    hex_encode(&Sha256::digest(public))
}

pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

/// WireGuard public identifier derived from the local seed without exporting it.
/// The value is SHA-256 of the seed with a public-label prefix, never the seed.
fn wireguard_public_hex(seed: &[u8; 32]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"surmount-wg-public-v1");
    hasher.update(seed);
    hex_encode(&hasher.finalize())
}

/// RFC 4648 standard base64. Ingress has no `base64` crate until L2-REG.
pub fn b64_encode(data: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut i = 0;
    while i < data.len() {
        let b0 = data[i];
        let b1 = if i + 1 < data.len() { data[i + 1] } else { 0 };
        let b2 = if i + 2 < data.len() { data[i + 2] } else { 0 };
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if i + 1 < data.len() {
            out.push(TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < data.len() {
            out.push(TABLE[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

pub fn b64_decode(text: &str) -> Result<Vec<u8>, KeyError> {
    fn val(c: u8) -> Result<u8, KeyError> {
        match c {
            b'A'..=b'Z' => Ok(c - b'A'),
            b'a'..=b'z' => Ok(c - b'a' + 26),
            b'0'..=b'9' => Ok(c - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(KeyError::Corrupt {
                path: PathBuf::from("<base64>"),
                detail: "invalid base64".to_string(),
            }),
        }
    }
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return Err(KeyError::Corrupt {
            path: PathBuf::from("<base64>"),
            detail: "invalid base64 length".to_string(),
        });
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let pad1 = bytes[i + 2] == b'=';
        let pad2 = bytes[i + 3] == b'=';
        let c0 = val(bytes[i])?;
        let c1 = val(bytes[i + 1])?;
        let c2 = if pad1 { 0 } else { val(bytes[i + 2])? };
        let c3 = if pad2 { 0 } else { val(bytes[i + 3])? };
        out.push((c0 << 2) | (c1 >> 4));
        if !pad1 {
            out.push((c1 << 4) | (c2 >> 2));
        }
        if !pad2 {
            out.push((c2 << 6) | c3);
        }
        i += 4;
    }
    Ok(out)
}

pub fn hex_decode(text: &str) -> Result<Vec<u8>, KeyError> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return Err(KeyError::Corrupt {
            path: PathBuf::from("<hex>"),
            detail: "invalid hex length".to_string(),
        });
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut i = 0;
    while i < bytes.len() {
        let hi = hex_nibble(bytes[i])?;
        let lo = hex_nibble(bytes[i + 1])?;
        out.push((hi << 4) | lo);
        i += 2;
    }
    Ok(out)
}

fn hex_nibble(c: u8) -> Result<u8, KeyError> {
    match c {
        b'0'..=b'9' => Ok(c - b'0'),
        b'a'..=b'f' => Ok(c - b'a' + 10),
        b'A'..=b'F' => Ok(c - b'A' + 10),
        _ => Err(KeyError::Corrupt {
            path: PathBuf::from("<hex>"),
            detail: "invalid hex".to_string(),
        }),
    }
}

/// Length-prefixed canonical bytes for `SignedEnvelope` (spec section 3).
pub fn envelope_canonical_bytes(envelope: &SignedEnvelope) -> Vec<u8> {
    let schema = envelope.schema.to_string();
    let sequence = envelope.sequence.to_string();
    let epoch = envelope.epoch.0.to_string();
    let issued = envelope.issued_at.to_string();
    let expires = envelope.expires_at.to_string();
    let node = envelope.node.as_str();
    let fields: [&[u8]; 10] = [
        SIGNED_ENVELOPE_DOMAIN.as_bytes(),
        schema.as_bytes(),
        envelope.key_id.as_bytes(),
        node.as_bytes(),
        sequence.as_bytes(),
        epoch.as_bytes(),
        issued.as_bytes(),
        expires.as_bytes(),
        envelope.payload_type.as_bytes(),
        envelope.payload.as_bytes(),
    ];
    let mut out = Vec::new();
    for field in fields {
        let len = u32::try_from(field.len()).unwrap_or(u32::MAX);
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(field);
    }
    out
}

/// Sign `envelope` with a host-local Ed25519 key. The private key never leaves this process.
pub fn sign_envelope(key: &SigningKey, envelope: &mut SignedEnvelope) -> Result<(), KeyError> {
    envelope.schema = SIGNED_ENVELOPE_SCHEMA;
    envelope.key_id = key_id_hex(key.verifying_key().as_bytes());
    let bytes = envelope_canonical_bytes(envelope);
    let sig = key.sign(&bytes);
    envelope.signature = b64_encode(&sig.to_bytes());
    Ok(())
}

/// Verify a signed envelope against pinned public keys. Private keys are never accepted.
pub fn verify_envelope(
    pinned: &HashMap<NodeId, [u8; 32]>,
    envelope: &SignedEnvelope,
    now: i64,
    min_epoch: Epoch,
) -> Result<(), KeyError> {
    if envelope.schema != SIGNED_ENVELOPE_SCHEMA {
        return Err(KeyError::Corrupt {
            path: PathBuf::from("<envelope>"),
            detail: "unsupported envelope schema".to_string(),
        });
    }
    if envelope.signature.is_empty() {
        return Err(KeyError::BadSignature);
    }
    let public = pinned.get(&envelope.node).ok_or(KeyError::UnknownKey {
        node: envelope.node,
    })?;
    if envelope.key_id != key_id_hex(public) {
        return Err(KeyError::UnknownKey {
            node: envelope.node,
        });
    }
    if envelope.epoch < min_epoch {
        return Err(KeyError::StaleEpoch {
            current: min_epoch.0,
            attempted: envelope.epoch.0,
        });
    }
    if now > envelope.expires_at {
        return Err(KeyError::Expired);
    }
    if envelope.issued_at > now.saturating_add(30) {
        return Err(KeyError::FutureIssued);
    }
    let sig_bytes = b64_decode(&envelope.signature)?;
    if sig_bytes.len() != 64 {
        return Err(KeyError::BadSignature);
    }
    let mut sig_arr = [0u8; 64];
    sig_arr.copy_from_slice(&sig_bytes);
    let sig = Signature::from_bytes(&sig_arr);
    let verifying = VerifyingKey::from_bytes(public).map_err(|_| KeyError::BadSignature)?;
    verifying
        .verify(&envelope_canonical_bytes(envelope), &sig)
        .map_err(|_| KeyError::BadSignature)?;
    Ok(())
}

/// Per-host keys stay on this machine. There is no copy command.
/// Host private keys never move, including onto dest or a peer.
pub fn copy_private_key_to_peer(_src: &Path, _peer: NodeId) -> Result<(), KeyError> {
    Err(KeyError::CopyForbidden)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_dir() -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("surmount-ingress-keys-{nanos}"));
        fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(&path)
            .expect("tmp");
        path
    }

    #[test]
    fn keys_init_never_exports_private_and_preserves_second_init() {
        let dir = tmp_dir();
        let first = keys_init(NodeId::Surmount2, &dir).expect("init");
        let json = first.to_json().expect("json");
        assert!(!looks_like_private_key_material(&json));
        assert!(!json.to_ascii_lowercase().contains("private"));
        assert_eq!(first.ed25519_public.len(), 64);
        assert_eq!(first.key_id.len(), 64);

        let ed_path = dir.join(ED25519_SEED_NAME);
        let mode = fs::metadata(&ed_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        let second = keys_init(NodeId::Surmount2, &dir).expect("second init");
        assert_eq!(first, second);

        let loaded = load_host_keys(NodeId::Surmount2, &dir).expect("load");
        assert_eq!(loaded.public_bundle(), first);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn keys_init_rejects_nix_store_path() {
        let err = keys_init(NodeId::Surmount1, Path::new("/nix/store/fake-secrets"))
            .expect_err("nix store");
        assert!(matches!(err, KeyError::KeyInNixStore { .. }));
    }

    #[test]
    fn per_host_keys_are_never_copied() {
        let err =
            copy_private_key_to_peer(Path::new("/var/lib/surmount/secrets/ha"), NodeId::Surmount2)
                .expect_err("copy forbidden");
        assert_eq!(err, KeyError::CopyForbidden);
        assert!(!looks_like_private_key_material(&err.to_string()));
    }
}
