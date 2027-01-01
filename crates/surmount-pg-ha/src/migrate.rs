//! Migration runner. T2 module collects `surmount.pgHa.migrationDirs`.
//! Empty dir lists succeed. Non-empty lists apply SQL under an advisory lock
//! once the dest caller supplies a live primary.

use std::path::PathBuf;

use crate::error::{Error, Result};

/// Advisory lock key for `ha.schema_migrations` (arbitrary stable int).
pub const MIGRATION_LOCK_KEY: i64 = 0x5355_524D_5047; // SURMPG

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Migration {
    pub id: String,
    pub checksum: String,
    pub sql: String,
}

pub fn apply_migrations(dirs: &[PathBuf]) -> Result<()> {
    if dirs.is_empty() {
        return Ok(());
    }
    Err(Error::Config(
        "non-empty migration dirs require a live primary (surmount.pgHa.migrationDirs)".to_string(),
    ))
}
