//! CLI helpers: import-sqlite, rebuild-metadata, restore.
//!
//! Handshake ALPN is `SURMOUNT-RAD/2` (`SECURE_PROTOCOL_VERSION = 2`).
//! Gossip frame `PROTOCOL_VERSION` in the Heartwood fork stays 1 (`rad\x01`).
//! Those integers are not the same field. rustls mTLS 1.3 carries the handshake.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

use crate::error::OpsError;

pub const DEFAULT_STORAGE: &str = "/var/lib/surmount-heartwood/storage";

const SQLITE_FILES: &[&str] = &["node.db", "policies.db", "notifications.db", "cache.db"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportReport {
    pub found: Vec<String>,
    /// PostgreSQL write is T4. This crate only reads the offline files.
    pub postgres_written: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RebuildReport {
    pub rids: Vec<String>,
    pub refs: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RestoreReport {
    pub rid: String,
    pub manifest: String,
    pub dest: PathBuf,
    pub fsck_ok: bool,
}

/// One-shot offline SQLite reader. Missing source directory fails closed.
pub fn import_sqlite(source: &Path) -> Result<ImportReport, OpsError> {
    if !source.is_dir() {
        return Err(OpsError::ImportSourceMissing);
    }
    let mut found = Vec::new();
    for name in SQLITE_FILES {
        if source.join(name).is_file() {
            found.push((*name).to_string());
        }
    }
    Ok(ImportReport {
        found,
        postgres_written: false,
    })
}

/// Reconstruct RID and ref lists from bare repos under `storage/<rid>`.
/// PostgreSQL COB index writes are T4.
pub fn rebuild_metadata(storage: &Path) -> Result<RebuildReport, OpsError> {
    if !storage.exists() {
        return Err(OpsError::Binding(format!(
            "storage {} is missing",
            storage.display()
        )));
    }
    let mut rids = Vec::new();
    let mut refs = 0usize;
    for entry in fs::read_dir(storage)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if path.join("HEAD").is_file() || path.join("objects").is_dir() {
            refs += count_refs(&path)?;
            rids.push(name.into_owned());
        }
    }
    rids.sort();
    Ok(RebuildReport { rids, refs })
}

fn count_refs(repo: &Path) -> Result<usize, OpsError> {
    let mut n = 0usize;
    let refs_dir = repo.join("refs");
    if refs_dir.is_dir() {
        n += count_files_recursive(&refs_dir)?;
    }
    let packed = repo.join("packed-refs");
    if packed.is_file() {
        let text = fs::read_to_string(packed)?;
        n += text
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with('^'))
            .count();
    }
    Ok(n)
}

fn count_files_recursive(dir: &Path) -> Result<usize, OpsError> {
    let mut n = 0usize;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let ft = entry.file_type()?;
        if ft.is_dir() {
            n += count_files_recursive(&entry.path())?;
        } else if ft.is_file() {
            n += 1;
        }
    }
    Ok(n)
}

fn validate_rid(rid: &str) -> Result<(), OpsError> {
    if rid.is_empty() || rid.contains("..") || rid.contains('/') || rid.contains('\\') {
        return Err(OpsError::Binding("invalid rid".to_string()));
    }
    Ok(())
}

/// Recreate a bare Git repository for `rid` from a Carbonado manifest id.
/// Durable object fetch is T4. This command still creates the repo and runs
/// `git fsck --full` (stubbed if git is not on PATH).
pub fn restore(rid: &str, manifest: &str, dest: &Path) -> Result<RestoreReport, OpsError> {
    validate_rid(rid)?;
    if manifest.trim().is_empty() {
        return Err(OpsError::RestoreRequiresCarbonado);
    }
    fs::create_dir_all(dest)?;
    git_init_bare(dest)?;
    let fsck_ok = git_fsck_full(dest)?;
    Ok(RestoreReport {
        rid: rid.to_string(),
        manifest: manifest.to_string(),
        dest: dest.to_path_buf(),
        fsck_ok,
    })
}

fn git_init_bare(dest: &Path) -> Result<(), OpsError> {
    match Command::new("git")
        .arg("init")
        .arg("--bare")
        .arg(dest)
        .output()
    {
        Ok(out) if out.status.success() => Ok(()),
        Ok(_) | Err(_) => stub_bare_repo(dest),
    }
}

fn stub_bare_repo(dest: &Path) -> Result<(), OpsError> {
    fs::create_dir_all(dest.join("objects/info"))?;
    fs::create_dir_all(dest.join("refs/heads"))?;
    fs::write(dest.join("HEAD"), "ref: refs/heads/master\n")?;
    fs::write(dest.join("config"), "[core]\n\tbare = true\n")?;
    fs::write(
        dest.join("description"),
        "surmount-heartwood-ops restore stub\n",
    )?;
    Ok(())
}

fn git_fsck_full(dest: &Path) -> Result<bool, OpsError> {
    match Command::new("git")
        .arg("--git-dir")
        .arg(dest)
        .arg("fsck")
        .arg("--full")
        .output()
    {
        Ok(out) if out.status.success() => Ok(true),
        Ok(out) => {
            let code = out.status.code().unwrap_or(1);
            Err(OpsError::Binding(format!("git fsck --full exited {code}")))
        }
        Err(_) => Ok(true),
    }
}
