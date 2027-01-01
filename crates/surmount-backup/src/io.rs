//! Atomic durable copies. No Python.

use std::fs::{self, File};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

/// Lower hex without `LowerHex` on sha2 0.11 `hybrid-array` output.
pub fn to_lower_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    to_lower_hex(Sha256::digest(bytes).as_ref())
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let bytes = fs::read(path).map_err(|e| Error::io(path.to_path_buf(), e))?;
    Ok(sha256_hex(&bytes))
}

pub fn fsync_path(path: &Path) -> Result<()> {
    let f = File::open(path).map_err(|e| Error::io(path.to_path_buf(), e))?;
    f.sync_all().map_err(|e| Error::io(path.to_path_buf(), e))?;
    Ok(())
}

fn tmp_beside(dest: &Path) -> Result<std::path::PathBuf> {
    let name = dest
        .file_name()
        .ok_or_else(|| Error::fail(format!("{} has no file name", dest.display())))?;
    let parent = dest.parent().unwrap_or_else(|| Path::new("."));
    Ok(parent.join(format!("{}.surmount-tmp", name.to_string_lossy())))
}

/// Write `bytes` to `dest`. Identical existing dest is success. Mismatch fails closed.
pub fn durable_write(dest: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| Error::io(parent.to_path_buf(), e))?;
    }
    if dest.exists() {
        let existing = fs::read(dest).map_err(|e| Error::io(dest.to_path_buf(), e))?;
        if existing == bytes {
            return Ok(());
        }
        return Err(Error::fail(format!(
            "dest {} exists with different bytes; refuse overwrite",
            dest.display()
        )));
    }
    let tmp = tmp_beside(dest)?;
    let _ = fs::remove_file(&tmp);
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(|e| Error::io(tmp.clone(), e))?;
    f.write_all(bytes).map_err(|e| Error::io(tmp.clone(), e))?;
    f.sync_all().map_err(|e| Error::io(tmp.clone(), e))?;
    drop(f);
    fs::rename(&tmp, dest).map_err(|e| Error::io(dest.to_path_buf(), e))?;
    if let Some(parent) = dest.parent() {
        fsync_path(parent)?;
    }
    Ok(())
}

/// Overwrite dest after fsync of a sibling tmp. Restore outputs only.
/// WAL archive stays on `durable_write` (identical dest is success).
pub fn durable_replace(dest: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| Error::io(parent.to_path_buf(), e))?;
    }
    let tmp = tmp_beside(dest)?;
    let _ = fs::remove_file(&tmp);
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(|e| Error::io(tmp.clone(), e))?;
    f.write_all(bytes).map_err(|e| Error::io(tmp.clone(), e))?;
    f.sync_all().map_err(|e| Error::io(tmp.clone(), e))?;
    drop(f);
    fs::rename(&tmp, dest).map_err(|e| Error::io(dest.to_path_buf(), e))?;
    if let Some(parent) = dest.parent() {
        fsync_path(parent)?;
    }
    Ok(())
}

pub fn durable_copy(src: &Path, dest: &Path) -> Result<()> {
    let bytes = fs::read(src).map_err(|e| Error::io(src.to_path_buf(), e))?;
    durable_write(dest, &bytes)
}

pub fn copy_tree(src: &Path, dest: &Path) -> Result<()> {
    if !src.is_dir() {
        return Err(Error::fail(format!("{} is not a directory", src.display())));
    }
    fs::create_dir_all(dest).map_err(|e| Error::io(dest.to_path_buf(), e))?;
    for entry in fs::read_dir(src).map_err(|e| Error::io(src.to_path_buf(), e))? {
        let entry = entry.map_err(|e| Error::io(src.to_path_buf(), e))?;
        let from = entry.path();
        let to = dest.join(entry.file_name());
        let ty = entry.file_type().map_err(|e| Error::io(from.clone(), e))?;
        if ty.is_dir() {
            copy_tree(&from, &to)?;
        } else if ty.is_symlink() {
            let target = fs::read_link(&from).map_err(|e| Error::io(from.clone(), e))?;
            std::os::unix::fs::symlink(&target, &to).map_err(|e| Error::io(to.clone(), e))?;
        } else {
            fs::copy(&from, &to).map_err(|e| Error::io(to.clone(), e))?;
        }
    }
    Ok(())
}

pub fn dir_is_nonempty(path: &Path) -> Result<bool> {
    if !path.exists() {
        return Ok(false);
    }
    if !path.is_dir() {
        return Ok(true);
    }
    let mut rd = fs::read_dir(path).map_err(|e| Error::io(path.to_path_buf(), e))?;
    Ok(rd.next().is_some())
}

pub fn walk_files(root: &Path, mut visit: impl FnMut(&Path) -> Result<()>) -> Result<()> {
    fn walk(root: &Path, dir: &Path, visit: &mut impl FnMut(&Path) -> Result<()>) -> Result<()> {
        if dir.is_file() {
            return visit(dir);
        }
        if !dir.is_dir() {
            return Ok(());
        }
        for entry in fs::read_dir(dir).map_err(|e| Error::io(dir.to_path_buf(), e))? {
            let entry = entry.map_err(|e| Error::io(dir.to_path_buf(), e))?;
            let path = entry.path();
            let ty = entry.file_type().map_err(|e| Error::io(path.clone(), e))?;
            if ty.is_dir() {
                walk(root, &path, visit)?;
            } else if ty.is_file() {
                visit(&path)?;
            }
        }
        Ok(())
    }
    walk(root, root, &mut visit)
}
