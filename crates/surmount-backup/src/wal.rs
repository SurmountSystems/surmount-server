//! Postgres archive_command target: copy WAL bytes, fsync, upload.
//!
//! Identical existing dest is success. Dest mismatch fails closed.
//! Replication is not consulted.

use std::path::Path;

use crate::error::{Error, Result};
use crate::io;
use crate::paths;

fn refuse_wal_filename(filename: &str) -> Result<()> {
    if filename.is_empty()
        || filename.contains('/')
        || filename.contains('\\')
        || filename.contains('\0')
        || filename == "."
        || filename == ".."
    {
        return Err(Error::fail(format!(
            "WAL filename {filename:?} is not a single path component"
        )));
    }
    Ok(())
}

pub fn wal_archive(src: &Path, filename: &str, wal_dir: &Path, local_copy: &Path) -> Result<()> {
    refuse_wal_filename(filename)?;
    paths::refuse_unified_dest(wal_dir)?;
    paths::refuse_unified_dest(local_copy)?;
    let archive_dest = wal_dir.join(filename);
    let repo_dest = local_copy.join("wal").join(filename);
    paths::refuse_unified_dest(&archive_dest)?;
    paths::refuse_unified_dest(&repo_dest)?;
    if !src.is_file() {
        return Err(Error::fail(format!(
            "WAL source {} is not a file",
            src.display()
        )));
    }
    if src.file_name().is_some_and(|n| n != filename) {
        return Err(Error::fail(format!(
            "WAL %p file name {} does not match %f {filename}",
            src.display()
        )));
    }
    io::durable_copy(src, &archive_dest)?;
    io::durable_copy(src, &repo_dest)?;
    Ok(())
}

pub fn wal_restore(filename: &str, dest: &Path, wal_dir: &Path) -> Result<()> {
    refuse_wal_filename(filename)?;
    paths::refuse_unified_dest(wal_dir)?;
    paths::refuse_unified_dest(dest)?;
    let src = wal_dir.join(filename);
    if !src.is_file() {
        return Err(Error::fail(format!(
            "WAL {} is not in the archive",
            src.display()
        )));
    }
    io::durable_copy(&src, dest)?;
    Ok(())
}

/// Archive_command does not skip when replication is off.
pub fn requires_replica() -> bool {
    false
}
