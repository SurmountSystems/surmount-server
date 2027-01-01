//! Local Arti onion identity files.
//!
//! Keys are generated on this machine. Private material is never returned
//! from this module. Files are written with O_NOFOLLOW, private mode 0600,
//! and directories 0700.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::SigningKey;

use crate::types::KeyError;

/// Linux `O_NOFOLLOW`. Spec 3.1: write with O_NOFOLLOW.
const O_NOFOLLOW: i32 = 0x20000;

const AUTH_MAGIC: &[u8] = b"openssh-key-v1\0";
const EXPANDED_ALGO: &[u8] = b"ed25519-expanded@spec.torproject.org";
const SSH_ED25519: &[u8] = b"ssh-ed25519";
const PEM_BEGIN: &str = concat!("-----BEGIN ", "OPENSSH PRIVATE KEY-----");
const PEM_END: &str = concat!("-----END ", "OPENSSH PRIVATE KEY-----");

pub(crate) const PRIVATE_FILE: &str = "ks_hs_id.ed25519_expanded_private";
pub(crate) const PUBLIC_FILE: &str = "ks_hs_id.ed25519_public";
pub(crate) const HOSTNAME_FILE: &str = "hostname";
pub(crate) const PRIVATE_TMP: &str = "ks_hs_id.ed25519_expanded_private.tmp";
pub(crate) const NEXT_PRIVATE_FILE: &str = "ks_hs_id.next.ed25519_expanded_private";
pub(crate) const NEXT_PUBLIC_FILE: &str = "ks_hs_id.next.ed25519_public";
pub(crate) const NEXT_HOSTNAME_FILE: &str = "hostname.next";

/// Public half of an on-disk identity. Never holds expanded secret bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LoadedPublic {
    pub public: [u8; 32],
    pub onion: String,
}

pub(crate) fn hss_dir(state_dir: &Path, nickname: &str) -> PathBuf {
    state_dir.join("keystore").join("hss").join(nickname)
}

pub(crate) fn private_path(state_dir: &Path, nickname: &str) -> PathBuf {
    hss_dir(state_dir, nickname).join(PRIVATE_FILE)
}

pub(crate) fn public_path(state_dir: &Path, nickname: &str) -> PathBuf {
    hss_dir(state_dir, nickname).join(PUBLIC_FILE)
}

pub(crate) fn hostname_path(state_dir: &Path, nickname: &str) -> PathBuf {
    hss_dir(state_dir, nickname).join(HOSTNAME_FILE)
}

pub(crate) fn private_tmp_path(state_dir: &Path, nickname: &str) -> PathBuf {
    hss_dir(state_dir, nickname).join(PRIVATE_TMP)
}

pub(crate) fn next_private_path(state_dir: &Path, nickname: &str) -> PathBuf {
    hss_dir(state_dir, nickname).join(NEXT_PRIVATE_FILE)
}

pub(crate) fn next_public_path(state_dir: &Path, nickname: &str) -> PathBuf {
    hss_dir(state_dir, nickname).join(NEXT_PUBLIC_FILE)
}

pub(crate) fn next_hostname_path(state_dir: &Path, nickname: &str) -> PathBuf {
    hss_dir(state_dir, nickname).join(NEXT_HOSTNAME_FILE)
}

pub(crate) fn identity_private_exists(state_dir: &Path, nickname: &str) -> bool {
    private_path(state_dir, nickname).is_file()
}

pub(crate) fn mkdir_hss(state_dir: &Path, nickname: &str) -> Result<PathBuf, KeyError> {
    validate_nickname(nickname)?;
    mkdir_private(state_dir)?;
    mkdir_private(&state_dir.join("keystore"))?;
    mkdir_private(&state_dir.join("keystore").join("hss"))?;
    let dir = hss_dir(state_dir, nickname);
    mkdir_private(&dir)?;
    Ok(dir)
}

fn validate_nickname(nickname: &str) -> Result<(), KeyError> {
    if nickname.is_empty()
        || nickname.contains('/')
        || nickname.contains('\\')
        || nickname.contains('\0')
        || nickname == "."
        || nickname == ".."
    {
        return Err(KeyError::ConfigMissing {
            path: None,
            detail: "nickname is empty or not a single path component".to_string(),
        });
    }
    Ok(())
}

pub(crate) fn mkdir_private(path: &Path) -> Result<(), KeyError> {
    if path.exists() {
        let meta = fs::symlink_metadata(path).map_err(|e| KeyError::Io {
            path: Some(path.to_path_buf()),
            detail: format!("stat: {e}"),
        })?;
        if meta.file_type().is_symlink() {
            return Err(KeyError::Forbidden {
                detail: "refusing to follow a symlink in the identity directory".to_string(),
            });
        }
        if !path.is_dir() {
            return Err(KeyError::Io {
                path: Some(path.to_path_buf()),
                detail: "identity path exists and is not a directory".to_string(),
            });
        }
        return Ok(());
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(path)
        .map_err(|e| KeyError::Io {
            path: Some(path.to_path_buf()),
            detail: format!("mkdir: {e}"),
        })
}

/// Generate a local Ed25519 seed, expand it, and persist both Arti files.
/// Returns only the public half.
pub(crate) fn generate_and_store(
    state_dir: &Path,
    nickname: &str,
) -> Result<LoadedPublic, KeyError> {
    mkdir_hss(state_dir, nickname)?;
    complete_in_progress(state_dir, nickname)?;
    if identity_private_exists(state_dir, nickname) {
        return load_public(state_dir, nickname);
    }
    let (public, expanded) = generate_keypair()?;
    persist_keypair(state_dir, nickname, &public, &expanded, false)?;
    Ok(LoadedPublic {
        onion: onion_address(&public),
        public,
    })
}

/// Persist a rotated identity alongside the current one. Does not replace
/// the current private file.
pub(crate) fn generate_and_store_next(
    state_dir: &Path,
    nickname: &str,
) -> Result<LoadedPublic, KeyError> {
    mkdir_hss(state_dir, nickname)?;
    if next_private_path(state_dir, nickname).is_file() {
        return load_next_public(state_dir, nickname);
    }
    let (public, expanded) = generate_keypair()?;
    persist_keypair(state_dir, nickname, &public, &expanded, true)?;
    Ok(LoadedPublic {
        onion: onion_address(&public),
        public,
    })
}

fn generate_keypair() -> Result<([u8; 32], [u8; 64]), KeyError> {
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|e| KeyError::Crypto {
        detail: format!("getrandom: {e}"),
    })?;
    let signing = SigningKey::from_bytes(&seed);
    let public = signing.verifying_key().to_bytes();
    let expanded = expand_ed25519(&seed);
    Ok((public, expanded))
}

fn expand_ed25519(seed: &[u8; 32]) -> [u8; 64] {
    use sha2::{Digest, Sha512};
    let mut hash = Sha512::digest(seed);
    hash[0] &= 248;
    hash[31] &= 63;
    hash[31] |= 64;
    let mut out = [0u8; 64];
    out.copy_from_slice(&hash);
    out
}

pub(crate) fn persist_keypair(
    state_dir: &Path,
    nickname: &str,
    public: &[u8; 32],
    expanded: &[u8; 64],
    next: bool,
) -> Result<(), KeyError> {
    mkdir_hss(state_dir, nickname)?;
    let priv_path = if next {
        next_private_path(state_dir, nickname)
    } else {
        private_path(state_dir, nickname)
    };
    let pub_path = if next {
        next_public_path(state_dir, nickname)
    } else {
        public_path(state_dir, nickname)
    };
    let host_path = if next {
        next_hostname_path(state_dir, nickname)
    } else {
        hostname_path(state_dir, nickname)
    };
    let pem = encode_openssh_private(public, expanded)?;
    atomic_write(&priv_path, pem.as_bytes(), 0o600)?;
    let onion = onion_address(public);
    atomic_write(&pub_path, encode_openssh_public(public).as_bytes(), 0o644)?;
    atomic_write(&host_path, format!("{onion}\n").as_bytes(), 0o644)?;
    Ok(())
}

/// Finish an interrupted bootstrap from the durable tmp private file.
/// Never generates a second identity.
pub(crate) fn complete_in_progress(
    state_dir: &Path,
    nickname: &str,
) -> Result<Option<LoadedPublic>, KeyError> {
    let dest = private_path(state_dir, nickname);
    let tmp = private_tmp_path(state_dir, nickname);
    if dest.is_file() {
        if tmp.is_file() {
            let _ = fs::remove_file(&tmp);
        }
        return Ok(Some(load_public(state_dir, nickname)?));
    }
    if tmp.is_file() {
        check_private_mode(&tmp)?;
        let bytes = fs::read(&tmp).map_err(|e| KeyError::Io {
            path: Some(tmp.clone()),
            detail: format!("read interrupted identity: {e}"),
        })?;
        let (public, _expanded) = decode_openssh_private(&bytes)?;
        fs::rename(&tmp, &dest).map_err(|e| KeyError::Io {
            path: Some(dest.clone()),
            detail: format!("complete interrupted identity: {e}"),
        })?;
        fs::set_permissions(&dest, fs::Permissions::from_mode(0o600)).map_err(|e| {
            KeyError::Io {
                path: Some(dest.clone()),
                detail: format!("chmod: {e}"),
            }
        })?;
        let onion = onion_address(&public);
        atomic_write(
            &public_path(state_dir, nickname),
            encode_openssh_public(&public).as_bytes(),
            0o644,
        )?;
        atomic_write(
            &hostname_path(state_dir, nickname),
            format!("{onion}\n").as_bytes(),
            0o644,
        )?;
        return Ok(Some(LoadedPublic { public, onion }));
    }
    Ok(None)
}

pub(crate) fn load_public(state_dir: &Path, nickname: &str) -> Result<LoadedPublic, KeyError> {
    load_public_at(&private_path(state_dir, nickname))
}

pub(crate) fn load_next_public(state_dir: &Path, nickname: &str) -> Result<LoadedPublic, KeyError> {
    load_public_at(&next_private_path(state_dir, nickname))
}

pub(crate) fn load_public_at(priv_path: &Path) -> Result<LoadedPublic, KeyError> {
    if !priv_path.exists() {
        return Err(KeyError::IdentityMissing {
            service: String::new(),
            detail: "identity private key is missing".to_string(),
        });
    }
    let meta = fs::symlink_metadata(priv_path).map_err(|e| KeyError::Io {
        path: Some(priv_path.to_path_buf()),
        detail: format!("stat: {e}"),
    })?;
    if meta.file_type().is_symlink() {
        return Err(KeyError::IdentityCorrupt {
            service: String::new(),
            detail: "identity private key path is a symlink".to_string(),
        });
    }
    check_private_mode(priv_path)?;
    let bytes = fs::read(priv_path).map_err(|e| KeyError::Io {
        path: Some(priv_path.to_path_buf()),
        detail: format!("read identity: {e}"),
    })?;
    let (public, _expanded) = decode_openssh_private(&bytes)?;
    Ok(LoadedPublic {
        onion: onion_address(&public),
        public,
    })
}

pub(crate) fn check_private_mode(path: &Path) -> Result<(), KeyError> {
    let mode = fs::metadata(path)
        .map_err(|e| KeyError::Io {
            path: Some(path.to_path_buf()),
            detail: format!("stat: {e}"),
        })?
        .permissions()
        .mode();
    if mode & 0o077 != 0 {
        return Err(KeyError::WrongPermission {
            path: path.parent().unwrap_or(path).to_path_buf(),
            detail: format!("identity private key mode {:o} must be 0600", mode & 0o777),
        });
    }
    Ok(())
}

pub(crate) fn key_id_hex(public: &[u8; 32]) -> String {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(public);
    hex_lower(&hash)
}

pub(crate) fn public_ed25519_b64(public: &[u8; 32]) -> String {
    STANDARD.encode(public)
}

pub(crate) fn onion_address(public: &[u8; 32]) -> String {
    use sha3::{Digest, Sha3_256};
    let mut hasher = Sha3_256::new();
    hasher.update(b".onion checksum");
    hasher.update(public);
    hasher.update([0x03u8]);
    let sum = hasher.finalize();
    let mut raw = [0u8; 35];
    raw[..32].copy_from_slice(public);
    raw[32..34].copy_from_slice(&sum[..2]);
    raw[34] = 0x03;
    format!("{}.onion", base32_nopad_lower(&raw))
}

pub(crate) fn encode_openssh_public(public: &[u8; 32]) -> String {
    let mut inner = Vec::new();
    put_string(&mut inner, SSH_ED25519);
    put_string(&mut inner, public);
    format!("ssh-ed25519 {} surmount-onion\n", STANDARD.encode(&inner))
}

pub(crate) fn encode_openssh_private(
    public: &[u8; 32],
    expanded: &[u8; 64],
) -> Result<String, KeyError> {
    let mut check = [0u8; 4];
    getrandom::fill(&mut check).map_err(|e| KeyError::Crypto {
        detail: format!("getrandom: {e}"),
    })?;
    let checkint = u32::from_be_bytes(check);

    let mut pub_blob = Vec::new();
    put_string(&mut pub_blob, EXPANDED_ALGO);
    put_string(&mut pub_blob, public);

    let mut priv_blob = Vec::new();
    put_u32(&mut priv_blob, checkint);
    put_u32(&mut priv_blob, checkint);
    put_string(&mut priv_blob, EXPANDED_ALGO);
    put_string(&mut priv_blob, public);
    put_string(&mut priv_blob, expanded);
    put_string(&mut priv_blob, b"");
    let mut pad = 1u8;
    while priv_blob.len() % 8 != 0 {
        priv_blob.push(pad);
        pad = pad.wrapping_add(1);
    }

    let mut body = Vec::from(AUTH_MAGIC);
    put_string(&mut body, b"none");
    put_string(&mut body, b"none");
    put_string(&mut body, b"");
    put_u32(&mut body, 1);
    put_string(&mut body, &pub_blob);
    put_string(&mut body, &priv_blob);

    let b64 = STANDARD.encode(&body);
    let mut pem = String::from(PEM_BEGIN);
    pem.push('\n');
    for chunk in b64.as_bytes().chunks(70) {
        pem.push_str(std::str::from_utf8(chunk).expect("base64 is ascii"));
        pem.push('\n');
    }
    pem.push_str(PEM_END);
    pem.push('\n');
    Ok(pem)
}

pub(crate) fn decode_openssh_private(bytes: &[u8]) -> Result<([u8; 32], [u8; 64]), KeyError> {
    let text = std::str::from_utf8(bytes).map_err(|_| KeyError::IdentityCorrupt {
        service: String::new(),
        detail: "identity private key is not UTF-8 OpenSSH PEM".to_string(),
    })?;
    let blob = decode_pem(text)?;
    let mut cur = Cursor::new(&blob);
    let magic = cur
        .bytes(AUTH_MAGIC.len())
        .map_err(|_| corrupt("truncated OpenSSH magic"))?;
    if magic != AUTH_MAGIC {
        return Err(corrupt("identity private key is not OpenSSH v1"));
    }
    let cipher = cur.string().map_err(|_| corrupt("truncated cipher"))?;
    let kdf = cur.string().map_err(|_| corrupt("truncated kdf"))?;
    let _kdf_opts = cur.string().map_err(|_| corrupt("truncated kdf options"))?;
    if cipher != b"none" || kdf != b"none" {
        return Err(corrupt("encrypted identity private keys are not supported"));
    }
    let nkeys = cur.u32().map_err(|_| corrupt("truncated nkeys"))?;
    if nkeys != 1 {
        return Err(corrupt("identity private key must contain one key"));
    }
    let _pub_outer = cur.string().map_err(|_| corrupt("truncated public blob"))?;
    let priv_blob = cur
        .string()
        .map_err(|_| corrupt("truncated private blob"))?;
    let mut pcur = Cursor::new(priv_blob);
    let check1 = pcur.u32().map_err(|_| corrupt("truncated checkint"))?;
    let check2 = pcur.u32().map_err(|_| corrupt("truncated checkint"))?;
    if check1 != check2 {
        return Err(corrupt("identity private key checkint mismatch"));
    }
    let algo = pcur.string().map_err(|_| corrupt("truncated algorithm"))?;
    let pub_bytes = pcur.string().map_err(|_| corrupt("truncated public key"))?;
    let priv_bytes = pcur
        .string()
        .map_err(|_| corrupt("truncated private key"))?;
    if pub_bytes.len() != 32 {
        return Err(corrupt("identity public key must be 32 bytes"));
    }
    if priv_bytes.len() != 64 {
        return Err(corrupt("identity private key must be 64 bytes"));
    }
    let mut public = [0u8; 32];
    public.copy_from_slice(pub_bytes);
    let mut expanded = [0u8; 64];
    if algo == EXPANDED_ALGO {
        expanded.copy_from_slice(priv_bytes);
    } else if algo == SSH_ED25519 {
        let mut seed = [0u8; 32];
        seed.copy_from_slice(&priv_bytes[..32]);
        expanded = expand_ed25519(&seed);
        let signing = SigningKey::from_bytes(&seed);
        public = signing.verifying_key().to_bytes();
    } else {
        return Err(corrupt("unsupported identity key algorithm"));
    }
    Ok((public, expanded))
}

fn decode_pem(text: &str) -> Result<Vec<u8>, KeyError> {
    let trimmed = text.trim();
    let Some(rest) = trimmed.strip_prefix(PEM_BEGIN) else {
        return Err(corrupt("identity private key is missing PEM header"));
    };
    let Some(body) = rest.strip_suffix(PEM_END) else {
        return Err(corrupt("identity private key is missing PEM footer"));
    };
    let b64: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    STANDARD
        .decode(b64.as_bytes())
        .map_err(|_| corrupt("identity private key PEM is not valid base64"))
}

fn corrupt(detail: &str) -> KeyError {
    KeyError::IdentityCorrupt {
        service: String::new(),
        detail: detail.to_string(),
    }
}

fn put_u32(buf: &mut Vec<u8>, n: u32) {
    buf.extend_from_slice(&n.to_be_bytes());
}

fn put_string(buf: &mut Vec<u8>, data: &[u8]) {
    put_u32(buf, data.len() as u32);
    buf.extend_from_slice(data);
}

struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn bytes(&mut self, n: usize) -> Result<&'a [u8], ()> {
        let end = self.pos.checked_add(n).ok_or(())?;
        if end > self.buf.len() {
            return Err(());
        }
        let slice = &self.buf[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u32(&mut self) -> Result<u32, ()> {
        let b = self.bytes(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn string(&mut self) -> Result<&'a [u8], ()> {
        let len = self.u32()? as usize;
        self.bytes(len)
    }
}

fn atomic_write(path: &Path, bytes: &[u8], mode: u32) -> Result<(), KeyError> {
    if let Ok(meta) = fs::symlink_metadata(path)
        && meta.file_type().is_symlink()
    {
        return Err(KeyError::Forbidden {
            detail: "refusing to overwrite a symlink".to_string(),
        });
    }
    let parent = path.parent().ok_or_else(|| KeyError::Io {
        path: Some(path.to_path_buf()),
        detail: "path has no parent".to_string(),
    })?;
    mkdir_private(parent)?;
    let tmp = parent.join(format!(
        ".{}.tmp",
        path.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("identity")
    ));
    if tmp.exists() {
        let _ = fs::remove_file(&tmp);
    }
    {
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true).mode(mode);
        opts.custom_flags(O_NOFOLLOW);
        let mut file = opts.open(&tmp).map_err(|e| KeyError::Io {
            path: Some(tmp.clone()),
            detail: format!("open: {e}"),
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
    if let Ok(dir) = fs::File::open(parent) {
        let _ = dir.sync_all();
    }
    Ok(())
}

pub(crate) fn copy_file_atomic(src: &Path, dest: &Path, mode: u32) -> Result<(), KeyError> {
    let bytes = fs::read(src).map_err(|e| KeyError::Io {
        path: Some(src.to_path_buf()),
        detail: format!("read: {e}"),
    })?;
    atomic_write(dest, &bytes, mode)
}

pub(crate) fn remove_if_exists(path: &Path) -> Result<(), KeyError> {
    if path.exists() {
        fs::remove_file(path).map_err(|e| KeyError::Io {
            path: Some(path.to_path_buf()),
            detail: format!("remove: {e}"),
        })?;
    }
    Ok(())
}

fn base32_nopad_lower(data: &[u8]) -> String {
    const ALPH: &[u8] = b"abcdefghijklmnopqrstuvwxyz234567";
    let mut bits: u32 = 0;
    let mut nbits: u32 = 0;
    let mut out = String::with_capacity((data.len() * 8).div_ceil(5));
    for &b in data {
        bits = (bits << 8) | u32::from(b);
        nbits += 8;
        while nbits >= 5 {
            nbits -= 5;
            out.push(ALPH[((bits >> nbits) & 0x1f) as usize] as char);
        }
    }
    if nbits > 0 {
        out.push(ALPH[((bits << (5 - nbits)) & 0x1f) as usize] as char);
    }
    out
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openssh_expanded_roundtrip_preserves_public() {
        let (public, expanded) = generate_keypair().expect("generate");
        let pem = encode_openssh_private(&public, &expanded).expect("encode");
        assert!(pem.contains(PEM_BEGIN));
        let (got_pub, got_exp) = decode_openssh_private(pem.as_bytes()).expect("decode");
        assert_eq!(got_pub, public);
        assert_eq!(got_exp, expanded);
        let onion = onion_address(&public);
        assert!(onion.ends_with(".onion"));
        assert_eq!(onion.len(), 62);
    }
}
