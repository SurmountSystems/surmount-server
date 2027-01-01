//! Copy Stalwart blobs from a PostgreSQL dump into Carbonado namespace
//! `stalwart`. Preserve `subspace_k` links and encrypt `subspace_t` bodies.
//! Never open `/var/lib/stalwart-mail/db`.
//!
//! `subspace_t` uses HMAC-SHA256 CTR from [`crate::blob_aead`]. The key comes
//! from `SURMOUNT_STALWART_BLOB_KEY`. Unset or empty fails closed. Stored body
//! bytes must not equal plaintext. Restore decrypts.

use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use crate::blob_aead::{blob_key_from_env, decrypt, encrypt};
use crate::error::{Result, ToolError};
use crate::live_store::refuse_live_stalwart_store;
use crate::pg_migrate::hex_fnv64;

/// Stalwart blob-link subspace (upstream `subspace_k`).
pub const SUBSPACE_K: &str = "subspace_k";
/// Stalwart blob-body subspace (upstream `subspace_t`).
pub const SUBSPACE_T: &str = "subspace_t";
/// Carbonado namespace for mail blobs.
pub const CARBONADO_NAMESPACE: &str = "stalwart";

/// Result of a fixture blob-copy. Live stores are never used.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BlobCopyReport {
    pub copied: usize,
    pub verified: usize,
    pub dest: PathBuf,
}

/// Copy `blob/subspace_k` (plaintext links) and `blob/subspace_t` (encrypted
/// bodies) into Carbonado namespace dirs.
pub fn blob_copy(src: &Path, dest: &Path) -> Result<BlobCopyReport> {
    refuse_live_stalwart_store(src)?;
    refuse_live_stalwart_store(dest)?;
    require_blob_key()?;
    let mut copied = 0usize;
    for subspace in [SUBSPACE_K, SUBSPACE_T] {
        let from = src.join("blob").join(subspace);
        if !from.is_dir() {
            return Err(ToolError::fail(format!(
                "blob-copy missing {subspace} under {}",
                src.display()
            )));
        }
        let to = dest.join(CARBONADO_NAMESPACE).join(subspace);
        fs::create_dir_all(&to)?;
        copied += copy_files(&from, &to, subspace == SUBSPACE_T)?;
    }
    let verified = verify_carbonado_blobs(src, dest)?;
    Ok(BlobCopyReport {
        copied,
        verified,
        dest: dest.to_path_buf(),
    })
}

/// Verify Carbonado copies. `subspace_k` is a byte match. `subspace_t` stored
/// bodies must differ from plaintext and decrypt back to the source.
pub fn verify_carbonado_blobs(src: &Path, dest: &Path) -> Result<usize> {
    refuse_live_stalwart_store(src)?;
    refuse_live_stalwart_store(dest)?;
    let mut verified = 0usize;
    for subspace in [SUBSPACE_K, SUBSPACE_T] {
        let from = src.join("blob").join(subspace);
        let to = dest.join(CARBONADO_NAMESPACE).join(subspace);
        for entry in fs::read_dir(&from)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let name = entry.file_name();
            let src_bytes = fs::read(entry.path())?;
            let dest_path = to.join(&name);
            let dest_bytes = fs::read(&dest_path).map_err(|e| {
                ToolError::fail(format!(
                    "carbonado blob missing {}: {e}",
                    dest_path.display()
                ))
            })?;
            if subspace == SUBSPACE_T {
                if dest_bytes == src_bytes {
                    return Err(ToolError::fail(format!(
                        "carbonado subspace_t stored body equals plaintext at {}",
                        dest_path.display()
                    )));
                }
                let plain = decrypt_blob_body(&name, &dest_bytes)?;
                if plain != src_bytes {
                    return Err(ToolError::fail(format!(
                        "carbonado blob decrypt mismatch {} digest {} vs {}",
                        dest_path.display(),
                        hex_fnv64(&src_bytes),
                        hex_fnv64(&plain)
                    )));
                }
            } else if src_bytes != dest_bytes {
                return Err(ToolError::fail(format!(
                    "carbonado blob mismatch {} digest {} vs {}",
                    dest_path.display(),
                    hex_fnv64(&src_bytes),
                    hex_fnv64(&dest_bytes)
                )));
            }
            verified += 1;
        }
    }
    Ok(verified)
}

/// Restore Carbonado blobs back to a PostgreSQL-shaped dump directory.
/// `subspace_t` bodies are decrypted.
pub fn restore_blobs_from_carbonado(carbonado: &Path, dest: &Path) -> Result<usize> {
    refuse_live_stalwart_store(carbonado)?;
    refuse_live_stalwart_store(dest)?;
    require_blob_key()?;
    let mut copied = 0usize;
    for subspace in [SUBSPACE_K, SUBSPACE_T] {
        let from = carbonado.join(CARBONADO_NAMESPACE).join(subspace);
        let to = dest.join("blob").join(subspace);
        fs::create_dir_all(&to)?;
        copied += restore_files(&from, &to, subspace == SUBSPACE_T)?;
    }
    Ok(copied)
}

/// CLI: `blob-copy --from DIR --to DIR`.
pub fn run_blob_copy<I, S>(args: I) -> Result<()>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let argv: Vec<String> = args.into_iter().map(|s| s.as_ref().to_string()).collect();
    let mut from = String::new();
    let mut to = String::new();
    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "--from" => {
                i += 1;
                from = argv
                    .get(i)
                    .cloned()
                    .ok_or_else(|| ToolError::blocked("--from needs a value"))?;
            }
            "--to" => {
                i += 1;
                to = argv
                    .get(i)
                    .cloned()
                    .ok_or_else(|| ToolError::blocked("--to needs a value"))?;
            }
            "-h" | "--help" => {
                print!("Usage:\n  surmount-stalwart-ops blob-copy --from DIR --to DIR\n");
                return Ok(());
            }
            other => {
                return Err(ToolError::blocked(format!(
                    "unknown blob-copy flag {other}"
                )));
            }
        }
        i += 1;
    }
    if from.is_empty() || to.is_empty() {
        return Err(ToolError::blocked("blob-copy needs --from DIR --to DIR"));
    }
    let report = blob_copy(Path::new(&from), Path::new(&to))?;
    eprintln!(
        "blob-copy: copied {} verified {} into {}",
        report.copied,
        report.verified,
        report.dest.display()
    );
    Ok(())
}

fn require_blob_key() -> Result<Vec<u8>> {
    blob_key_from_env().map_err(|e| ToolError::fail(e.to_string()))
}

fn blob_nonce(name: &OsStr) -> Result<&[u8]> {
    let bytes = name.as_bytes();
    if bytes.is_empty() {
        return Err(ToolError::fail(
            "blob name must not be empty (used as AEAD nonce)",
        ));
    }
    Ok(bytes)
}

fn encrypt_blob_body(name: &OsStr, plaintext: &[u8]) -> Result<Vec<u8>> {
    let key = require_blob_key()?;
    encrypt(&key, blob_nonce(name)?, plaintext).map_err(|e| ToolError::fail(e.to_string()))
}

fn decrypt_blob_body(name: &OsStr, sealed: &[u8]) -> Result<Vec<u8>> {
    let key = require_blob_key()?;
    decrypt(&key, blob_nonce(name)?, sealed).map_err(|e| ToolError::fail(e.to_string()))
}

fn copy_files(from: &Path, to: &Path, encrypt_bodies: bool) -> Result<usize> {
    let mut n = 0usize;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name();
        let src_bytes = fs::read(entry.path())?;
        let dest_bytes = if encrypt_bodies {
            encrypt_blob_body(&name, &src_bytes)?
        } else {
            src_bytes
        };
        fs::write(to.join(&name), dest_bytes)?;
        n += 1;
    }
    Ok(n)
}

fn restore_files(from: &Path, to: &Path, decrypt_bodies: bool) -> Result<usize> {
    let mut n = 0usize;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name();
        let src_bytes = fs::read(entry.path())?;
        let dest_bytes = if decrypt_bodies {
            decrypt_blob_body(&name, &src_bytes)?
        } else {
            src_bytes
        };
        fs::write(to.join(&name), dest_bytes)?;
        n += 1;
    }
    Ok(n)
}
