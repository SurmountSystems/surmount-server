//! Webhook signing key file: owner/group/mode gate, credential read, and
//! rotation. Nothing here prints or logs key bytes.

use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;

use crate::signature::SigningKey;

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
