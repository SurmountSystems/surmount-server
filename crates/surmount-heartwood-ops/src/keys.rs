//! Per-host Radicle identity key. Never copied between machines.

use std::fs::{self, File, OpenOptions, Permissions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use ed25519_dalek::{SigningKey, VerifyingKey};

use crate::error::OpsError;
use crate::hexutil;

/// Default secret path on each seed host. Tests must pass a tempfile instead.
pub const DEFAULT_RADICLE_KEY_PATH: &str = "/var/lib/surmount-heartwood/keys/radicle";

pub const KEY_FILE_MODE: u32 = 0o600;
pub const KEYS_DIR_MODE: u32 = 0o700;
pub const PUBLIC_FILE_MODE: u32 = 0o644;

const SEED_LEN: usize = 32;
const COMMENT: &str = "surmount-heartwood";

/// Public description of a key that was generated on this host.
#[derive(Clone, Eq, PartialEq)]
pub struct InitKeyResult {
    pub path: PathBuf,
    pub public_path: PathBuf,
    pub public_hex: String,
    pub public_ssh: String,
}

impl std::fmt::Debug for InitKeyResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InitKeyResult")
            .field("path", &self.path)
            .field("public_path", &self.public_path)
            .field("public_hex", &self.public_hex)
            .finish_non_exhaustive()
    }
}

/// Copying a per-host Radicle key is forbidden. Always fails closed.
pub fn copy_key_between_hosts(_from: &Path, _to: &Path) -> Result<(), OpsError> {
    Err(OpsError::NeverCopyPerHostKeys)
}

/// Public description of a secret that passed `check-key-file`.
#[derive(Clone, Eq, PartialEq)]
pub struct CheckKeyFileResult {
    pub path: PathBuf,
    pub public_hex: String,
}

impl std::fmt::Debug for CheckKeyFileResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CheckKeyFileResult")
            .field("path", &self.path)
            .field("public_hex", &self.public_hex)
            .finish()
    }
}

/// ExecStartPre gate: the path exists, is readable, and parses as the
/// OpenSSH Ed25519 node secret this crate writes with `init-key`.
///
/// Display never includes private key bytes. Missing, unreadable, or
/// unparsable files fail closed.
pub fn check_key_file(path: &Path) -> Result<CheckKeyFileResult, OpsError> {
    if path.as_os_str().is_empty() {
        return Err(OpsError::KeyPath("key path is empty".to_string()));
    }
    if path.starts_with("/nix/store") {
        return Err(OpsError::KeyPath(
            "refusing to read a Radicle key under /nix/store".to_string(),
        ));
    }
    if !path.exists() {
        return Err(OpsError::KeyPath(format!(
            "{} does not exist; place it with init-key on this host",
            path.display()
        )));
    }
    let meta = fs::metadata(path)?;
    if !meta.is_file() {
        return Err(OpsError::KeyPath(format!(
            "{} is not a regular file",
            path.display()
        )));
    }
    let pem = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) => {
            return Err(OpsError::KeyPath(format!(
                "{} is not readable: {err}",
                path.display()
            )));
        }
    };
    let public = parse_openssh_ed25519_secret(&pem)?;
    Ok(CheckKeyFileResult {
        path: path.to_path_buf(),
        public_hex: hexutil::to_hex(&public),
    })
}

/// Generate a new Ed25519 Radicle key at `path` (OpenSSH private key, mode 0600).
///
/// This host only. There is no import-from-other-host path. `--force` overwrites
/// a file already on this host with a newly generated key; it still does not copy.
pub fn init_key(path: &Path, force: bool) -> Result<InitKeyResult, OpsError> {
    if path.as_os_str().is_empty() {
        return Err(OpsError::KeyPath("key path is empty".to_string()));
    }
    if path.starts_with("/nix/store") {
        return Err(OpsError::KeyPath(
            "refusing to write a Radicle key under /nix/store".to_string(),
        ));
    }

    let public_path = public_path_for(path);
    if !force {
        if path.exists() {
            return Err(OpsError::KeyPath(format!(
                "{} already exists; per-host keys are never copied",
                path.display()
            )));
        }
        if public_path.exists() {
            return Err(OpsError::KeyPath(format!(
                "{} already exists; per-host keys are never copied",
                public_path.display()
            )));
        }
    }

    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(KEYS_DIR_MODE)
            .create(parent)?;
        let _ = fs::set_permissions(parent, Permissions::from_mode(KEYS_DIR_MODE));
    }

    let mut seed = [0u8; SEED_LEN];
    getrandom::getrandom(&mut seed)
        .map_err(|err| OpsError::KeyPath(format!("CSPRNG failed: {err}")))?;
    let signing = SigningKey::from_bytes(&seed);
    let verifying: VerifyingKey = signing.verifying_key();
    let public = verifying.to_bytes();
    let pem = openssh_private_key(&seed, &public, COMMENT);
    let pub_line = openssh_public_line(&public, COMMENT);

    seed.fill(0);

    if force {
        let _ = fs::remove_file(path);
        let _ = fs::remove_file(&public_path);
    }

    write_mode(path, pem.as_bytes(), KEY_FILE_MODE)?;
    write_mode(&public_path, pub_line.as_bytes(), PUBLIC_FILE_MODE)?;

    Ok(InitKeyResult {
        path: path.to_path_buf(),
        public_path,
        public_hex: hexutil::to_hex(&public),
        public_ssh: pub_line.trim_end().to_string(),
    })
}

fn public_path_for(secret: &Path) -> PathBuf {
    let mut name = secret
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_else(|| "radicle".into());
    name.push(".pub");
    match secret.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(name),
        _ => PathBuf::from(name),
    }
}

fn write_mode(path: &Path, bytes: &[u8], mode: u32) -> Result<(), OpsError> {
    let mut file: File = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(mode)
        .open(path)?;
    file.write_all(bytes)?;
    file.flush()?;
    fs::set_permissions(path, Permissions::from_mode(mode))?;
    Ok(())
}

fn ssh_string(buf: &mut Vec<u8>, data: &[u8]) {
    buf.extend_from_slice(&(data.len() as u32).to_be_bytes());
    buf.extend_from_slice(data);
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut i = 0;
    while i < input.len() {
        let remaining = input.len() - i;
        let b0 = input[i];
        let b1 = if remaining > 1 { input[i + 1] } else { 0 };
        let b2 = if remaining > 2 { input[i + 2] } else { 0 };
        let triple = (u32::from(b0) << 16) | (u32::from(b1) << 8) | u32::from(b2);
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if remaining > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if remaining > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

fn public_blob(public: &[u8; 32]) -> Vec<u8> {
    let mut blob = Vec::new();
    ssh_string(&mut blob, b"ssh-ed25519");
    ssh_string(&mut blob, public);
    blob
}

fn openssh_public_line(public: &[u8; 32], comment: &str) -> String {
    format!(
        "ssh-ed25519 {} {}\n",
        base64_encode(&public_blob(public)),
        comment
    )
}

fn base64_decode(input: &str) -> Result<Vec<u8>, OpsError> {
    fn val(c: u8) -> Result<u8, OpsError> {
        match c {
            b'A'..=b'Z' => Ok(c - b'A'),
            b'a'..=b'z' => Ok(c - b'a' + 26),
            b'0'..=b'9' => Ok(c - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(OpsError::Identity(
                "file is not an OpenSSH Ed25519 node secret".to_string(),
            )),
        }
    }
    let filtered: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if filtered.is_empty() || !filtered.len().is_multiple_of(4) {
        return Err(OpsError::Identity(
            "file is not an OpenSSH Ed25519 node secret".to_string(),
        ));
    }
    let mut out = Vec::with_capacity(filtered.len() / 4 * 3);
    for chunk in filtered.chunks_exact(4) {
        let pad = usize::from(chunk[2] == b'=') + usize::from(chunk[3] == b'=');
        let c0 = val(chunk[0])?;
        let c1 = val(chunk[1])?;
        let c2 = if chunk[2] == b'=' { 0 } else { val(chunk[2])? };
        let c3 = if chunk[3] == b'=' { 0 } else { val(chunk[3])? };
        let n =
            (u32::from(c0) << 18) | (u32::from(c1) << 12) | (u32::from(c2) << 6) | u32::from(c3);
        out.push((n >> 16) as u8);
        if pad < 2 {
            out.push((n >> 8) as u8);
        }
        if pad < 1 {
            out.push(n as u8);
        }
    }
    Ok(out)
}

fn read_exact<'a>(buf: &'a [u8], pos: &mut usize, n: usize) -> Result<&'a [u8], OpsError> {
    let end = pos.checked_add(n).ok_or_else(|| {
        OpsError::Identity("file is not an OpenSSH Ed25519 node secret".to_string())
    })?;
    if end > buf.len() {
        return Err(OpsError::Identity(
            "file is not an OpenSSH Ed25519 node secret".to_string(),
        ));
    }
    let slice = &buf[*pos..end];
    *pos = end;
    Ok(slice)
}

fn read_u32be(buf: &[u8], pos: &mut usize) -> Result<u32, OpsError> {
    let bytes = read_exact(buf, pos, 4)?;
    Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn read_ssh_string<'a>(buf: &'a [u8], pos: &mut usize) -> Result<&'a [u8], OpsError> {
    let len = read_u32be(buf, pos)? as usize;
    read_exact(buf, pos, len)
}

/// Parse the OpenSSH Ed25519 PEM this crate writes. Returns the 32-byte public key.
fn parse_openssh_ed25519_secret(pem: &str) -> Result<[u8; 32], OpsError> {
    const BEGIN: &str = concat!("-----BEGIN ", "OPENSSH PRIVATE KEY-----");
    const END: &str = "-----END OPENSSH PRIVATE KEY-----";
    let trimmed = pem.trim();
    let Some(rest) = trimmed.strip_prefix(BEGIN) else {
        return Err(OpsError::Identity(
            "file is not an OpenSSH Ed25519 node secret".to_string(),
        ));
    };
    let Some(b64) = rest.strip_suffix(END) else {
        return Err(OpsError::Identity(
            "file is not an OpenSSH Ed25519 node secret".to_string(),
        ));
    };
    let body = base64_decode(b64)?;
    let mut pos = 0usize;
    let magic = read_exact(&body, &mut pos, 15)?;
    if magic != b"openssh-key-v1\0" {
        return Err(OpsError::Identity(
            "file is not an OpenSSH Ed25519 node secret".to_string(),
        ));
    }
    let cipher = read_ssh_string(&body, &mut pos)?;
    let kdf = read_ssh_string(&body, &mut pos)?;
    let _kdf_opts = read_ssh_string(&body, &mut pos)?;
    if cipher != b"none" || kdf != b"none" {
        return Err(OpsError::Identity(
            "encrypted OpenSSH node secrets are not accepted".to_string(),
        ));
    }
    let nkeys = read_u32be(&body, &mut pos)?;
    if nkeys != 1 {
        return Err(OpsError::Identity(
            "file is not a single OpenSSH Ed25519 node secret".to_string(),
        ));
    }
    let _pub_blob = read_ssh_string(&body, &mut pos)?;
    let priv_inner = read_ssh_string(&body, &mut pos)?;
    let mut ipos = 0usize;
    let check_a = read_exact(priv_inner, &mut ipos, 4)?;
    let check_b = read_exact(priv_inner, &mut ipos, 4)?;
    if check_a != check_b {
        return Err(OpsError::Identity(
            "file is not an OpenSSH Ed25519 node secret".to_string(),
        ));
    }
    let key_type = read_ssh_string(priv_inner, &mut ipos)?;
    if key_type != b"ssh-ed25519" {
        return Err(OpsError::Identity(
            "file is not an OpenSSH Ed25519 node secret".to_string(),
        ));
    }
    let public_listed = read_ssh_string(priv_inner, &mut ipos)?;
    let keypair = read_ssh_string(priv_inner, &mut ipos)?;
    if public_listed.len() != 32 || keypair.len() != 64 {
        return Err(OpsError::Identity(
            "file is not an OpenSSH Ed25519 node secret".to_string(),
        ));
    }
    let mut seed = [0u8; SEED_LEN];
    seed.copy_from_slice(&keypair[..32]);
    let mut listed = [0u8; 32];
    listed.copy_from_slice(public_listed);
    if keypair[32..] != listed {
        seed.fill(0);
        return Err(OpsError::Identity(
            "file is not an OpenSSH Ed25519 node secret".to_string(),
        ));
    }
    let signing = SigningKey::from_bytes(&seed);
    seed.fill(0);
    let derived = signing.verifying_key().to_bytes();
    if derived != listed {
        return Err(OpsError::Identity(
            "file is not an OpenSSH Ed25519 node secret".to_string(),
        ));
    }
    Ok(derived)
}

fn openssh_private_key(seed: &[u8; 32], public: &[u8; 32], comment: &str) -> String {
    let mut check = [0u8; 4];
    let _ = getrandom::getrandom(&mut check);
    let mut priv_inner = Vec::new();
    priv_inner.extend_from_slice(&check);
    priv_inner.extend_from_slice(&check);
    ssh_string(&mut priv_inner, b"ssh-ed25519");
    ssh_string(&mut priv_inner, public);
    let mut keypair = [0u8; 64];
    keypair[..32].copy_from_slice(seed);
    keypair[32..].copy_from_slice(public);
    ssh_string(&mut priv_inner, &keypair);
    ssh_string(&mut priv_inner, comment.as_bytes());
    let mut pad = 1u8;
    while !priv_inner.len().is_multiple_of(8) {
        priv_inner.push(pad);
        pad = pad.saturating_add(1);
    }
    keypair.fill(0);

    let pub_blob = public_blob(public);
    let mut body = Vec::new();
    body.extend_from_slice(b"openssh-key-v1\0");
    ssh_string(&mut body, b"none");
    ssh_string(&mut body, b"none");
    ssh_string(&mut body, b"");
    body.extend_from_slice(&1u32.to_be_bytes());
    ssh_string(&mut body, &pub_blob);
    ssh_string(&mut body, &priv_inner);

    let b64 = base64_encode(&body);
    let mut pem = String::from(concat!("-----BEGIN ", "OPENSSH PRIVATE KEY-----\n"));
    for chunk in b64.as_bytes().chunks(70) {
        pem.push_str(std::str::from_utf8(chunk).unwrap_or(""));
        pem.push('\n');
    }
    pem.push_str("-----END OPENSSH PRIVATE KEY-----\n");
    pem
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    #[test]
    fn copy_key_between_hosts_always_refuses() {
        let err = copy_key_between_hosts(Path::new("/tmp/a"), Path::new("/tmp/b")).unwrap_err();
        assert!(matches!(err, OpsError::NeverCopyPerHostKeys));
    }

    #[test]
    fn init_key_refuses_nix_store() {
        let err = init_key(Path::new("/nix/store/radicle"), false).unwrap_err();
        assert!(matches!(err, OpsError::KeyPath(_)));
    }

    #[test]
    fn openssh_pem_round_shape() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("radicle");
        let result = init_key(&path, false).unwrap();
        let secret = fs::read_to_string(&path).unwrap();
        assert!(secret.starts_with(concat!("-----BEGIN ", "OPENSSH PRIVATE KEY-----")));
        assert!(!result.public_hex.is_empty());
        let mode = fs::metadata(&path).unwrap().mode() & 0o777;
        assert_eq!(mode, 0o600, "secret mode {mode:04o}");
        let checked = check_key_file(&path).unwrap();
        assert_eq!(checked.public_hex, result.public_hex);
    }

    #[test]
    fn check_key_file_refuses_missing_and_garbage() {
        let missing = check_key_file(Path::new("/no/such/radicle-secret")).unwrap_err();
        assert!(matches!(missing, OpsError::KeyPath(_)));
        let dir = tempfile::tempdir().unwrap();
        let garbage = dir.path().join("radicle");
        fs::write(&garbage, b"not-a-secret\n").unwrap();
        let err = check_key_file(&garbage).unwrap_err();
        assert!(matches!(err, OpsError::Identity(_)));
        let nix_store = check_key_file(Path::new("/nix/store/radicle")).unwrap_err();
        assert!(matches!(nix_store, OpsError::KeyPath(_)));
    }
}
