//! Per-host Ed25519 signing for bus-relay webhook delivery.
//!
//! Each host generates its own key at
//! `/var/lib/surmount/secrets/surmount-bus-relay.ed25519`. Private keys never
//! move between hosts. Receivers register public keys only.
//!
//! Headers: `X-Surmount-Signature-Ed25519`, `X-Surmount-Key-Id`, and
//! `X-Surmount-Timestamp`. The signed message is `"<unix_seconds>.<body>"`,
//! the same concatenation HMAC uses.
//!
//! HMAC-SHA256 in `X-Grok-Oss-Signature` stays for unupgraded receivers and
//! is produced from this host's locally generated HMAC key. This module has
//! no API that copies HMAC or Ed25519 material onto another host.

use std::fmt;
use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use zeroize::Zeroize;

use crate::keyfile::{
    check_installed, check_key_path_shape, ensure_key_parent_dirs, path_exists_nofollow,
};
use crate::signature::to_lower_hex;

pub use crate::keyfile::KEY_FILE_MODE;

/// Host-local Ed25519 secret path. Never copy this file between machines.
pub const DEFAULT_ED25519_PATH: &str = "/var/lib/surmount/secrets/surmount-bus-relay.ed25519";

pub const SIGNATURE_ED25519_HEADER: &str = "X-Surmount-Signature-Ed25519";
pub const KEY_ID_HEADER: &str = "X-Surmount-Key-Id";
pub const TIMESTAMP_HEADER: &str = "X-Surmount-Timestamp";

const SECRET_LEN: usize = 32;
const SIG_LEN: usize = 64;

/// Per-host signing key. Debug redacts the secret. Not cloned onto a wire.
pub struct HostSigningKey {
    signing: SigningKey,
    key_id: String,
}

impl fmt::Debug for HostSigningKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HostSigningKey")
            .field("key_id", &self.key_id)
            .finish()
    }
}

impl HostSigningKey {
    /// Generate in process. The secret never leaves this value unless
    /// `write_to` is called for the local host path.
    pub fn generate() -> io::Result<Self> {
        let mut secret = [0_u8; SECRET_LEN];
        getrandom::fill(&mut secret).map_err(io::Error::other)?;
        let key = Self::from_secret_bytes(&secret);
        secret.zeroize();
        Ok(key)
    }

    fn from_secret_bytes(secret: &[u8; SECRET_LEN]) -> Self {
        let signing = SigningKey::from_bytes(secret);
        let key_id = to_lower_hex(signing.verifying_key().as_bytes());
        Self { signing, key_id }
    }

    pub fn from_secret_slice(bytes: &[u8]) -> io::Result<Self> {
        if bytes.len() != SECRET_LEN {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "Ed25519 secret must be {SECRET_LEN} bytes, got {}",
                    bytes.len()
                ),
            ));
        }
        let mut secret = [0_u8; SECRET_LEN];
        secret.copy_from_slice(bytes);
        let key = Self::from_secret_bytes(&secret);
        secret.zeroize();
        Ok(key)
    }

    /// Load a host-local file. Missing file is NotFound. Wrong length is
    /// InvalidData. This never reads another host's path by default.
    pub fn load(path: &Path) -> io::Result<Self> {
        let bytes = fs::read(path)?;
        Self::from_secret_slice(&bytes)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))
    }

    /// LoadCredential `ed25519-key`. Name must be one path component.
    pub fn load_credential(credentials_dir: &Path, name: &str) -> io::Result<Self> {
        if name.is_empty() || name.contains('/') || name == "." || name == ".." {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "credential name must be one path component",
            ));
        }
        let bytes = fs::read(credentials_dir.join(name))?;
        Self::from_secret_slice(&bytes)
    }

    /// Generate only when the local path is missing. Never copies a secret
    /// from another host.
    pub fn load_or_generate(path: &Path) -> io::Result<Self> {
        match Self::load(path) {
            Ok(key) => Ok(key),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let key = Self::generate()?;
                key.write_to(path)?;
                Ok(key)
            }
            Err(e) => Err(e),
        }
    }

    /// Per-host generate. Never copies a secret from another host. Writes
    /// root-gate mode 0400 so `check-key-file` accepts the file.
    pub fn init_at(path: &Path, force: bool, owner: Option<(u32, u32)>) -> io::Result<Self> {
        check_key_path_shape(path).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        ensure_key_parent_dirs(path)?;
        if !force && path_exists_nofollow(path)? {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!(
                    "{} already exists (pass --force to overwrite)",
                    path.display()
                ),
            ));
        }
        let key = Self::generate()?;
        key.install_atomic(path, owner)?;
        check_installed(path, owner)?;
        Ok(key)
    }

    /// Write the 32-byte seed as mode 0400. Parent directories are the
    /// caller's job. Never writes onto another host.
    pub fn write_to(&self, path: &Path) -> io::Result<()> {
        let mut secret = self.signing.to_bytes();
        let result = (|| {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(KEY_FILE_MODE)
                .open(path)?;
            file.set_permissions(Permissions::from_mode(KEY_FILE_MODE))?;
            file.write_all(&secret)?;
            file.sync_all()
        })();
        secret.zeroize();
        result
    }

    fn install_atomic(&self, path: &Path, owner: Option<(u32, u32)>) -> io::Result<()> {
        let parent = path
            .parent()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "key path has no parent"))?;
        let name = path.file_name().and_then(|n| n.to_str()).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "key path has no file name")
        })?;
        let tmp = parent.join(format!(".{name}.new-{}", std::process::id()));
        let mut secret = self.signing.to_bytes();
        let result = (|| {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(KEY_FILE_MODE)
                .open(&tmp)?;
            file.set_permissions(Permissions::from_mode(KEY_FILE_MODE))?;
            if let Some((uid, gid)) = owner {
                std::os::unix::fs::fchown(&file, Some(uid), Some(gid))?;
            }
            file.write_all(&secret)?;
            file.sync_all()?;
            fs::rename(&tmp, path)?;
            File::open(parent)?.sync_all()
        })();
        secret.zeroize();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result
    }

    pub fn key_id(&self) -> &str {
        &self.key_id
    }

    /// 32-byte verifying key. Safe to register with receivers.
    pub fn verifying_key_bytes(&self) -> [u8; 32] {
        *self.signing.verifying_key().as_bytes()
    }

    pub fn sign(&self, unix_seconds: u64, body: &[u8]) -> Ed25519Headers {
        let mut message = unix_seconds.to_string().into_bytes();
        message.push(b'.');
        message.extend_from_slice(body);
        let signature = self.signing.sign(&message);
        Ed25519Headers {
            signature_hex: to_lower_hex(&signature.to_bytes()),
            key_id: self.key_id.clone(),
            timestamp: unix_seconds.to_string(),
        }
    }
}

/// The three Ed25519 delivery headers. HMAC stays in `signature`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ed25519Headers {
    pub signature_hex: String,
    pub key_id: String,
    pub timestamp: String,
}

impl Ed25519Headers {
    pub fn as_pairs(&self) -> [(&'static str, &str); 3] {
        [
            (SIGNATURE_ED25519_HEADER, self.signature_hex.as_str()),
            (KEY_ID_HEADER, self.key_id.as_str()),
            (TIMESTAMP_HEADER, self.timestamp.as_str()),
        ]
    }
}

/// Registered receiver public keys. Private keys are not stored here.
#[derive(Debug, Clone, Default)]
pub struct PublicKeyRegistry {
    keys: Vec<(String, VerifyingKey)>,
}

impl PublicKeyRegistry {
    pub fn new() -> Self {
        Self { keys: Vec::new() }
    }

    /// Register a public key by its key id. The 32-byte seed is refused.
    pub fn register(
        &mut self,
        key_id: &str,
        verifying_bytes: &[u8; 32],
    ) -> Result<(), VerifyError> {
        let verifying =
            VerifyingKey::from_bytes(verifying_bytes).map_err(|_| VerifyError::MalformedPublic)?;
        let expected = to_lower_hex(verifying.as_bytes());
        if expected != key_id {
            return Err(VerifyError::KeyIdMismatch);
        }
        self.keys.retain(|(id, _)| id != key_id);
        self.keys.push((key_id.to_string(), verifying));
        Ok(())
    }

    pub fn get(&self, key_id: &str) -> Option<&VerifyingKey> {
        self.keys
            .iter()
            .find(|(id, _)| id == key_id)
            .map(|(_, key)| key)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyError {
    UnknownKey,
    SwappedOrWrongKey,
    BadTimestamp,
    BadSignature,
    MalformedPublic,
    MalformedSignature,
    KeyIdMismatch,
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            VerifyError::UnknownKey => "unknown Ed25519 key id",
            VerifyError::SwappedOrWrongKey => "Ed25519 signature does not match registered key",
            VerifyError::BadTimestamp => "Ed25519 timestamp outside tolerance",
            VerifyError::BadSignature => "Ed25519 signature rejected",
            VerifyError::MalformedPublic => "Ed25519 public key is malformed",
            VerifyError::MalformedSignature => "Ed25519 signature encoding is malformed",
            VerifyError::KeyIdMismatch => "key id is not the hex of this public key",
        };
        f.write_str(text)
    }
}

impl std::error::Error for VerifyError {}

/// Verify headers against registered public keys. Unknown and swapped keys
/// fail closed.
pub fn verify(
    registry: &PublicKeyRegistry,
    headers: &Ed25519Headers,
    body: &[u8],
    now_unix: u64,
    tolerance_secs: u64,
) -> Result<(), VerifyError> {
    let timestamp: u64 = headers
        .timestamp
        .parse()
        .map_err(|_| VerifyError::BadTimestamp)?;
    if timestamp.abs_diff(now_unix) > tolerance_secs {
        return Err(VerifyError::BadTimestamp);
    }
    let Some(verifying) = registry.get(&headers.key_id) else {
        return Err(VerifyError::UnknownKey);
    };
    let sig_bytes =
        decode_lower_hex(&headers.signature_hex).ok_or(VerifyError::MalformedSignature)?;
    if sig_bytes.len() != SIG_LEN {
        return Err(VerifyError::MalformedSignature);
    }
    let mut sig_arr = [0_u8; SIG_LEN];
    sig_arr.copy_from_slice(&sig_bytes);
    let signature = Signature::from_bytes(&sig_arr);
    let mut message = timestamp.to_string().into_bytes();
    message.push(b'.');
    message.extend_from_slice(body);
    verifying
        .verify(&message, &signature)
        .map_err(|_| VerifyError::SwappedOrWrongKey)
}

fn lower_hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

fn decode_lower_hex(text: &str) -> Option<Vec<u8>> {
    if text.is_empty() || !text.len().is_multiple_of(2) {
        return None;
    }
    let (pairs, _) = text.as_bytes().as_chunks::<2>();
    pairs
        .iter()
        .map(|&[hi, lo]| Some((lower_hex_value(hi)? << 4) | lower_hex_value(lo)?))
        .collect()
}
