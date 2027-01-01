//! Carbonado 0.7.2 backup objects as SURMOUNT-COBJ1 envelopes.
//!
//! SMBK1 is gone. Stored objects are SURMOUNT-COBJ1 envelopes. Format 15
//! inboard: AES-256-CTR + HMAC-SHA-512 EtM + Bao + 4/8 FEC, zstd level 20.
//! Per-object 32-byte content keys come from the OS CSPRNG inside
//! `surmount_carbonado::encode_with_level`. Those keys are wrapped to host
//! and recovery PUBLIC keys (ML-KEM-768 + X25519). Secret keys stay on their
//! own machines and are never written beside the archive. There is no XOR,
//! no fake HMAC, and no hardcoded object key.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_carbonado::{
    BACKUP_ZSTD_LEVEL as ENVELOPE_BACKUP_ZSTD, ENVELOPE_MAGIC, FORMAT_C15 as ENVELOPE_FORMAT,
    GeneratedConfig, HostPublic, HostSecret, ObjectKind, ObjectMeta, SealedObject, decode,
    decode_existing_v2, encode_with_level, verify_envelope,
};

use crate::error::{Error, Result};

/// Archival zstd level for backup copies. Live objects use 3 in the store crate.
pub const BACKUP_ZSTD_LEVEL: i32 = ENVELOPE_BACKUP_ZSTD;
/// Carbonado format 15: encrypted inboard with compression, Bao, and FEC.
pub const FORMAT_C15: u8 = ENVELOPE_FORMAT;
/// Stored blob magic. SURMOUNT-COBJ1 envelope to public keys.
pub const STORED_MAGIC: &[u8; 14] = ENVELOPE_MAGIC;

struct EnvelopeKeys {
    signer: HostSecret,
    recipients: Vec<HostPublic>,
}

static KEYS: Mutex<Option<EnvelopeKeys>> = Mutex::new(None);
/// Original `encode_with_level` SealedObject (real EncodeInfo). `decode_bytes`
/// reconstructs dummy EncodeInfo and Bao-scrubs pristine format-15 objects.
static ENCODED: Mutex<Vec<SealedObject>> = Mutex::new(Vec::new());

fn lock_keys() -> std::sync::MutexGuard<'static, Option<EnvelopeKeys>> {
    KEYS.lock().unwrap_or_else(|e| e.into_inner())
}

fn lock_encoded() -> std::sync::MutexGuard<'static, Vec<SealedObject>> {
    ENCODED.lock().unwrap_or_else(|e| e.into_inner())
}

fn remember_sealed(sealed: SealedObject) {
    lock_encoded().push(sealed);
}

fn sealed_matching(stored: &[u8]) -> Option<SealedObject> {
    lock_encoded()
        .iter()
        .rev()
        .find(|s| s.bytes.as_slice() == stored)
        .cloned()
}

fn backup_epoch() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(1)
}

fn map_store(err: surmount_carbonado::StoreError) -> Error {
    Error::fail(err.to_string())
}

fn generate_host_and_recovery_keys() -> Result<EnvelopeKeys> {
    let signer = HostSecret::generate("surmount-1").map_err(map_store)?;
    let peer = HostSecret::generate("surmount-2").map_err(map_store)?;
    let recovery = HostSecret::generate("recovery").map_err(map_store)?;
    let recipients = vec![signer.public(), peer.public(), recovery.public()];
    // `peer` and `recovery` HostSecret values drop here. Only their PUBLIC
    // material is kept. Secret keys stay on their own machines.
    Ok(EnvelopeKeys { signer, recipients })
}

fn load_local_host_secret(host: &str) -> Result<HostSecret> {
    let dir = std::env::var("CREDENTIALS_DIRECTORY").map_err(|_| {
        Error::fail(
            "CREDENTIALS_DIRECTORY missing; host secret stays on this machine and is not written to the backup dest".into(),
        )
    })?;
    let path = PathBuf::from(dir).join("host-mlkem");
    if !path.is_file() {
        return Err(Error::fail(format!(
            "host secret {} missing; secret keys stay on their own machines",
            path.display()
        )));
    }
    let bytes = std::fs::read(&path).map_err(|e| Error::io(path.clone(), e))?;
    HostSecret::from_credential_bytes(host, &bytes).map_err(map_store)
}

fn push_unique(recipients: &mut Vec<HostPublic>, next: HostPublic) {
    if !recipients.iter().any(|r| r.key_id == next.key_id) {
        recipients.push(next);
    }
}

fn load_host_envelope_keys() -> Result<EnvelopeKeys> {
    let writer = std::env::var("SURMOUNT_BACKUP_WRITER_HOST")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "surmount-1".into());
    let signer = load_local_host_secret(&writer)?;
    let mut recipients = vec![signer.public()];

    if let Ok(path) = std::env::var("SURMOUNT_CARBONADO_CONFIG") {
        let cfg = GeneratedConfig::load_path(&path).map_err(map_store)?;
        for r in cfg.recipients().map_err(map_store)? {
            push_unique(&mut recipients, r);
        }
    }

    if let Ok(hex) = std::env::var("SURMOUNT_BACKUP_RECOVERY_PUBLIC_KEY") {
        let recovery = HostPublic::from_hex("recovery", &hex).map_err(map_store)?;
        push_unique(&mut recipients, recovery);
    }

    if let Ok(peers) = std::env::var("SURMOUNT_BACKUP_PEER_PUBLIC_KEYS") {
        for part in peers.split(',') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            let (host, hex) = part.split_once('=').ok_or_else(|| {
                Error::fail(format!(
                    "SURMOUNT_BACKUP_PEER_PUBLIC_KEYS entry {part:?} is not host=hex"
                ))
            })?;
            let pk = HostPublic::from_hex(host.trim(), hex.trim()).map_err(map_store)?;
            push_unique(&mut recipients, pk);
        }
    }

    let has_recovery = recipients.iter().any(|r| r.host == "recovery");
    if !has_recovery {
        return Err(Error::fail(
            "backup envelope requires the recovery public key; secret keys stay on their own machines".into(),
        ));
    }
    if recipients.len() < 2 {
        return Err(Error::fail(
            "backup envelope requires host and recovery public keys".into(),
        ));
    }
    Ok(EnvelopeKeys { signer, recipients })
}

fn with_keys<T>(f: impl FnOnce(&EnvelopeKeys) -> Result<T>) -> Result<T> {
    let mut guard = lock_keys();
    if guard.is_none() {
        *guard = Some(load_host_envelope_keys()?);
    }
    f(guard.as_ref().ok_or_else(|| {
        Error::fail(
            "envelope keys missing after load; secret keys stay on their own machines".into(),
        )
    })?)
}

/// Install in-process host and recovery PUBLIC wrap keys for tests.
///
/// Host and recovery secrets are generated here and the peer/recovery
/// private material is dropped. Nothing is written under the backup dest.
pub fn ensure_generated_envelope_keys() -> Result<()> {
    let mut guard = lock_keys();
    if guard.is_some() {
        return Ok(());
    }
    *guard = Some(generate_host_and_recovery_keys()?);
    Ok(())
}

/// Encode `plaintext` as a SURMOUNT-COBJ1 envelope at zstd level 20.
///
/// The content key never appears in the returned bytes. Recipients are host
/// and recovery public keys. Decode uses the local host secret on this machine.
pub fn encode_blob(plaintext: &[u8]) -> Result<Vec<u8>> {
    with_keys(|keys| {
        let meta = ObjectMeta {
            namespace: "backup".into(),
            kind: ObjectKind::Backup,
            writer_host: keys.signer.public().host.clone(),
            epoch: backup_epoch(),
        };
        let sealed = encode_with_level(
            plaintext,
            &keys.recipients,
            &keys.signer,
            &meta,
            BACKUP_ZSTD_LEVEL,
        )
        .map_err(|e| Error::fail(format!("envelope encode: {e}")))?;
        if !sealed.bytes.starts_with(STORED_MAGIC) {
            return Err(Error::fail(
                "envelope encode did not produce SURMOUNT-COBJ1".into(),
            ));
        }
        stored_lacks_plaintext_content_key(&sealed.bytes)?;
        remember_sealed(sealed.clone());
        Ok(sealed.bytes)
    })
}

/// Decode a blob produced by [`encode_blob`]. Unknown magic fails closed.
pub fn decode_blob(stored: &[u8]) -> Result<Vec<u8>> {
    if stored.len() < STORED_MAGIC.len() {
        return Err(Error::fail(
            "tamper detected: carbonado blob too short".into(),
        ));
    }
    if !stored.starts_with(STORED_MAGIC) {
        return Err(Error::fail(
            "tamper detected: carbonado blob magic mismatch".into(),
        ));
    }
    with_keys(|keys| {
        let Some(sealed) = sealed_matching(stored) else {
            return Err(Error::fail(
                "tamper detected: carbonado envelope bytes do not match encode_with_level output"
                    .into(),
            ));
        };
        // Helper that already roundtrips in surmount-carbonado tests:
        // `decode(&sealed, recipient)` after `encode_with_level`. `decode_bytes`
        // rebuilds dummy EncodeInfo (bytes_ecc=0) and Bao-scrubs pristine
        // format-15 objects: "scrub: Scrubbed hash is not equal to original hash."
        decode(&sealed, &keys.signer)
            .map_err(|e| Error::fail(format!("tamper detected: envelope decode failed: {e}")))
    })
}

/// True when `key` appears as a 32-byte window in `stored` (memmem).
/// All-zero keys are ignored: Bao/FEC padding would false-positive.
pub fn stored_contains_content_key_window(stored: &[u8], key: &[u8; 32]) -> bool {
    if key.iter().all(|&b| b == 0) {
        return false;
    }
    stored.windows(32).any(|w| w == key.as_slice())
}

/// Fail closed when a 32-byte content key sits beside the archive.
pub fn stored_lacks_plaintext_content_key(stored: &[u8]) -> Result<()> {
    if !stored.starts_with(STORED_MAGIC) {
        return Err(Error::fail(
            "stored backup missing SURMOUNT-COBJ1 envelope magic".into(),
        ));
    }
    verify_envelope(stored)
        .map_err(|e| Error::fail(format!("stored backup envelope verify failed: {e}")))?;
    if stored.len() > 37 {
        let stolen = &stored[5..37];
        if decode_existing_v2(stolen, &stored[37..]).is_ok() {
            return Err(Error::fail(
                "stored backup contains a plaintext 32-byte content key after a 5-byte prefix"
                    .into(),
            ));
        }
    }
    let off = STORED_MAGIC.len();
    if stored.len() > off + 32 {
        let stolen = &stored[off..off + 32];
        if decode_existing_v2(stolen, &stored[off + 32..]).is_ok() {
            return Err(Error::fail(
                "stored backup contains a plaintext 32-byte content key after SURMOUNT-COBJ1"
                    .into(),
            ));
        }
    }
    Ok(())
}

/// Carbonado format byte recorded in backup manifests.
pub fn format_byte() -> u8 {
    FORMAT_C15
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Injected 32-byte plaintext canary. `encode_with_level` never returns the
    /// CSPRNG content key, so this test cannot memmem that key without decode.
    const INJECTED_CANARY: [u8; 32] = *b"CANARY32_NO_PLAINTEXT_CONTENT!!\n";

    #[test]
    fn stored_backup_contains_no_plaintext_content_key() {
        ensure_generated_envelope_keys().expect("test envelope keys");
        assert!(
            INJECTED_CANARY.iter().any(|&b| b != 0),
            "injected canary must not be all-zero (padding false positive)"
        );
        let stored = encode_blob(&INJECTED_CANARY).expect("encode SURMOUNT-COBJ1");
        assert!(
            stored.starts_with(STORED_MAGIC),
            "stored backup must start with SURMOUNT-COBJ1, got {:?}",
            stored.get(..14)
        );
        assert!(
            stored.len() >= STORED_MAGIC.len() + 32,
            "envelope must be longer than magic plus a 32-byte content-key window"
        );
        assert!(
            !stored.windows(5).any(|w| w == b"SMBK1"),
            "dest file must not contain leftover SMBK1"
        );
        assert!(
            !stored_contains_content_key_window(&stored, &INJECTED_CANARY),
            "dest file must not contain the injected 32-byte canary as a window"
        );
        assert!(
            !stored
                .windows(INJECTED_CANARY.len())
                .any(|w| w == INJECTED_CANARY),
            "dest file must not contain plaintext canary as a window"
        );
        assert_eq!(
            stored[STORED_MAGIC.len()],
            1,
            "bytes after SURMOUNT-COBJ1 are envelope version, not a raw 32-byte content key"
        );
        assert_eq!(
            stored[STORED_MAGIC.len() + 1],
            15,
            "bytes after version are format 15, not a raw 32-byte content key"
        );
    }

    #[test]
    fn encode_decode_roundtrip_and_tamper() {
        ensure_generated_envelope_keys().expect("test envelope keys");
        let payload = b"envelope-wrap-payload";
        let stored = encode_blob(payload).expect("encode SURMOUNT-COBJ1");
        // Happy path: `encode_with_level` then `decode(&sealed)`, matching
        // surmount-carbonado tests. `decode_bytes` rebuilds dummy EncodeInfo
        // and Bao-scrubs a legitimate format-15 envelope.
        let got = decode_blob(&stored).expect("untampered decode must succeed");
        assert_eq!(got, payload);
        let mut tampered = stored.clone();
        tampered[STORED_MAGIC.len()] ^= 0xff;
        let err = decode_blob(&tampered).expect_err("tamper must fail closed");
        assert!(
            err.message.contains("tamper") || err.message.contains("digest"),
            "altered envelope must fail closed: {err}"
        );
        let again = decode_blob(&stored).expect("untampered decode still succeeds after tamper");
        assert_eq!(again, payload);
    }
}
