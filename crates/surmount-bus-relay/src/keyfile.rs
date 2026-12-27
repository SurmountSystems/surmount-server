//! Webhook signing key file: owner/group/mode gate, credential read,
//! init-key, and rotation. Nothing here prints or logs key bytes.

use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

use zeroize::Zeroizing;

use crate::signature::{SigningKey, to_lower_hex};

/// Raw CSPRNG length for `init-key` (64 lowercase hex chars on disk).
const INIT_KEY_RAW_BYTES: usize = 32;
/// Durable lib parent (`.../surmount`) created at this mode when missing.
const LIB_DIR_MODE: u32 = 0o755;
/// Secrets parent (`.../surmount/secrets`) created at this mode when missing.
const SECRETS_DIR_MODE: u32 = 0o700;

/// Required key file mode (root:root 0400 on the host).
pub const KEY_FILE_MODE: u32 = 0o400;
/// Shortest key `rotate-key` installs (trailing whitespace trimmed).
pub const MIN_ROTATED_KEY_BYTES: usize = 32;
/// Largest key file accepted anywhere.
pub const MAX_KEY_FILE_BYTES: u64 = 4_096;

/// Refuse a relative path or a /nix/store path before touching the disk.
pub fn check_key_path_shape(path: &Path) -> Result<(), String> {
    let text = path
        .to_str()
        .ok_or_else(|| "key path is not UTF-8".to_string())?;
    if !text.starts_with('/') {
        return Err(format!("{text}: key path must be absolute"));
    }
    if text.starts_with("/nix/store/") {
        return Err(format!(
            "{text}: the signing key must never live in /nix/store"
        ));
    }
    Ok(())
}

/// Host gate: regular file (no symlink), root:root, mode 0400, non-empty.
pub fn check_key_file(path: &Path) -> Result<(), String> {
    check_key_file_owned(path, 0, 0)
}

/// Same gate for an explicit owner (tests run unprivileged).
pub fn check_key_file_owned(path: &Path, uid: u32, gid: u32) -> Result<(), String> {
    check_key_path_shape(path)?;
    let shown = path.display();
    let meta = fs::symlink_metadata(path).map_err(|e| format!("{shown}: {e}"))?;
    if !meta.file_type().is_file() {
        return Err(format!(
            "{shown}: not a regular file (symlinks are refused)"
        ));
    }
    if meta.uid() != uid || meta.gid() != gid {
        return Err(format!(
            "{shown}: owner {}:{}, want {uid}:{gid}",
            meta.uid(),
            meta.gid()
        ));
    }
    let mode = meta.mode() & 0o7777;
    if mode != KEY_FILE_MODE {
        return Err(format!(
            "{shown}: mode {mode:04o}, want {KEY_FILE_MODE:04o}"
        ));
    }
    if meta.len() == 0 {
        return Err(format!("{shown}: empty"));
    }
    if meta.len() > MAX_KEY_FILE_BYTES {
        return Err(format!("{shown}: larger than {MAX_KEY_FILE_BYTES} bytes"));
    }
    Ok(())
}

/// Read the key from the systemd credential directory (LoadCredential).
pub fn read_credential(credentials_dir: &Path, name: &str) -> io::Result<SigningKey> {
    if name.is_empty() || name.contains('/') || name == "." || name == ".." {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "credential name must be one path component",
        ));
    }
    let raw = fs::read(credentials_dir.join(name))?;
    SigningKey::from_file_contents(&raw).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Write a new key atomically: temp file 0400 (optionally chowned), fsync,
/// rename over `path`, fsync the directory. Trailing whitespace is trimmed.
pub fn install_key(path: &Path, key: &[u8], owner: Option<(u32, u32)>) -> io::Result<()> {
    check_key_path_shape(path).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let key = key.trim_ascii_end();
    if key.len() < MIN_ROTATED_KEY_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "new key is {} bytes after trimming; need at least {MIN_ROTATED_KEY_BYTES}",
                key.len()
            ),
        ));
    }
    if u64::try_from(key.len()).unwrap_or(u64::MAX) > MAX_KEY_FILE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("new key is larger than {MAX_KEY_FILE_BYTES} bytes"),
        ));
    }
    if key.iter().any(u8::is_ascii_control) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "new key contains control bytes",
        ));
    }
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "key path has no parent"))?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "key path has no file name"))?;
    let tmp = parent.join(format!(".{name}.new-{}", std::process::id()));
    if let Err(e) = write_key_tmp(&tmp, key, owner).and_then(|()| fs::rename(&tmp, path)) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    File::open(parent)?.sync_all()
}

fn write_key_tmp(tmp: &Path, key: &[u8], owner: Option<(u32, u32)>) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(KEY_FILE_MODE)
        .open(tmp)?;
    file.set_permissions(Permissions::from_mode(KEY_FILE_MODE))?;
    if let Some((uid, gid)) = owner {
        std::os::unix::fs::fchown(&file, Some(uid), Some(gid))?;
    }
    file.write_all(key)?;
    file.sync_all()
}

/// Generate 32 kernel CSPRNG bytes as 64 lowercase hex chars and install at
/// `path`. Creates a missing durable lib parent (0755) and secrets parent
/// (0700). Fails closed if secrets already exists more open than 0700, or if
/// `path` exists and `force` is false. Raw and hex buffers are zeroized after
/// the write.
pub fn init_key(path: &Path, force: bool, owner: Option<(u32, u32)>) -> io::Result<()> {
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

    let mut raw = Zeroizing::new([0u8; INIT_KEY_RAW_BYTES]);
    getrandom::fill(&mut *raw).map_err(|e| io::Error::other(format!("getrandom: {e}")))?;
    let hex = Zeroizing::new(to_lower_hex(&*raw));
    install_key(path, hex.as_bytes(), owner)?;
    check_installed(path, owner)
}

pub(crate) fn path_exists_nofollow(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

pub(crate) fn ensure_key_parent_dirs(path: &Path) -> io::Result<()> {
    let secrets = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "key path has no parent"))?;
    let lib = secrets.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "key path has no durable lib parent",
        )
    })?;

    match fs::symlink_metadata(lib) {
        Ok(meta) => {
            if !meta.file_type().is_dir() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("{}: durable lib parent is not a directory", lib.display()),
                ));
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            fs::create_dir(lib)?;
            fs::set_permissions(lib, Permissions::from_mode(LIB_DIR_MODE))?;
        }
        Err(e) => return Err(e),
    }

    match fs::symlink_metadata(secrets) {
        Ok(meta) => {
            if !meta.file_type().is_dir() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "{}: secrets directory is not a directory",
                        secrets.display()
                    ),
                ));
            }
            let mode = meta.mode() & 0o777;
            if mode & !SECRETS_DIR_MODE != 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "{}: secrets directory mode {mode:04o} is more open than 0700",
                        secrets.display()
                    ),
                ));
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            fs::create_dir(secrets)?;
            fs::set_permissions(secrets, Permissions::from_mode(SECRETS_DIR_MODE))?;
        }
        Err(e) => return Err(e),
    }
    Ok(())
}

pub(crate) fn check_installed(path: &Path, owner: Option<(u32, u32)>) -> io::Result<()> {
    let (uid, gid) = match owner {
        Some(pair) => pair,
        None => {
            let meta = fs::symlink_metadata(path)?;
            (meta.uid(), meta.gid())
        }
    };
    check_key_file_owned(path, uid, gid).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}
