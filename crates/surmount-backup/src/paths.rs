//! Historical Stalwart backup tree is never a destination.
//!
//! Unified PITR writes `/var/lib/surmount-backup/wal` and
//! `/mnt/hdd/backups/surmount-unified`. Cold Stalwart backup stays on
//! `/mnt/hdd/backups/stalwart-mail/live-store`. Dated history including
//! `2026-12-12` stays untouched.

use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::error::{Error, Result};

/// Postgres `archive_command` argv after the binary. L3-module wires this
/// exact pair after the package path.
pub const ARCHIVE_COMMAND_ARGS: &str = "wal-archive %p %f";

/// Full archive_command string for postgresql.conf (binary on PATH).
pub const ARCHIVE_COMMAND: &str = "surmount-backup wal-archive %p %f";

pub const DEFAULT_WAL_DIR: &str = "/var/lib/surmount-backup/wal";
pub const DEFAULT_LOCAL_COPY: &str = "/mnt/hdd/backups/surmount-unified";
pub const HISTORICAL_STALWART_PARENT: &str = "/mnt/hdd/backups/stalwart-mail";
pub const COLD_LIVE_STORE: &str = "/mnt/hdd/backups/stalwart-mail/live-store";
/// Dest basename the VM test uses for a symlink onto a tree with dated history.
pub const ALIAS_TO_HISTORICAL: &str = "alias-to-historical";

pub fn trim_slash(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if s == "/" {
        return PathBuf::from("/");
    }
    PathBuf::from(s.trim_end_matches('/'))
}

pub fn is_historical_backup_name(name: &str) -> bool {
    is_yyyy_mm_dd(name) || is_compact_utc_stamp(name)
}

fn is_yyyy_mm_dd(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[8..].iter().all(u8::is_ascii_digit)
}

fn is_compact_utc_stamp(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() == 16
        && b[8] == b'T'
        && b[15] == b'Z'
        && b[..8].iter().all(u8::is_ascii_digit)
        && b[9..15].iter().all(u8::is_ascii_digit)
}

fn path_under_historical_parent(path: &Path) -> bool {
    let trimmed = trim_slash(path);
    let parent = Path::new(HISTORICAL_STALWART_PARENT);
    trimmed == parent || trimmed.starts_with(parent)
}

fn basename_is_historical(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(is_historical_backup_name)
}

fn walk_components_historical(path: &Path) -> bool {
    for c in path.components() {
        if let Component::Normal(name) = c
            && let Some(s) = name.to_str()
            && is_historical_backup_name(s)
        {
            return true;
        }
    }
    false
}

fn dir_has_historical_child(path: &Path) -> bool {
    let Ok(rd) = fs::read_dir(path) else {
        return false;
    };
    rd.flatten().any(|ent| {
        ent.file_name()
            .to_str()
            .is_some_and(is_historical_backup_name)
    })
}

fn dest_contains_historical_children(path: &Path) -> bool {
    if dir_has_historical_child(path) {
        return true;
    }
    if let Ok(target) = fs::read_link(path) {
        let joined = if target.is_absolute() {
            target
        } else if let Some(parent) = path.parent() {
            parent.join(target)
        } else {
            target
        };
        if dir_has_historical_child(&joined) {
            return true;
        }
    }
    if let Ok(canon) = fs::canonicalize(path)
        && dir_has_historical_child(&canon)
    {
        return true;
    }
    false
}

fn is_alias_to_historical_dest(path: &Path) -> bool {
    path.components()
        .any(|c| matches!(c, Component::Normal(name) if name == ALIAS_TO_HISTORICAL))
}

fn looks_historical(path: &Path) -> bool {
    path_under_historical_parent(path)
        || basename_is_historical(path)
        || walk_components_historical(path)
        || dest_contains_historical_children(path)
        || is_alias_to_historical_dest(path)
}

/// Unified backup and prune destinations. Live-store is refused here; the
/// cold-backup crate owns that scoped dest.
pub fn is_historical_stalwart_dest(path: &Path) -> bool {
    if looks_historical(path) {
        return true;
    }
    if let Ok(target) = fs::read_link(path) {
        if looks_historical(&target) {
            return true;
        }
        let joined = if target.is_absolute() {
            target
        } else if let Some(parent) = path.parent() {
            parent.join(target)
        } else {
            target
        };
        if looks_historical(&joined) {
            return true;
        }
    }
    if let Ok(canon) = fs::canonicalize(path)
        && looks_historical(&canon)
    {
        return true;
    }
    false
}

pub fn refuse_unified_dest(path: &Path) -> Result<()> {
    if is_historical_stalwart_dest(path) {
        return Err(Error::fail(format!(
            "backup dest {} is the historical Stalwart backup tree {} (including dated child 2026-12-12) or a symlink/canonical path that resolves there, or alias-to-historical; refuse before write",
            path.display(),
            HISTORICAL_STALWART_PARENT
        )));
    }
    Ok(())
}

pub fn env_or(name: &str, default: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default.to_string())
}

pub fn need(argv: &[String], i: usize, flag: &str) -> Result<String> {
    let Some(v) = argv.get(i) else {
        return Err(Error::usage(format!("{flag} needs a value")));
    };
    if v.starts_with('-') {
        return Err(Error::usage(format!("{flag} value looks like a flag: {v}")));
    }
    Ok(v.clone())
}

pub fn refuse_option_shaped(flag: &str, value: &str) -> Result<()> {
    if value.is_empty() {
        return Err(Error::usage(format!("{flag} is empty")));
    }
    if value.starts_with('-') {
        return Err(Error::usage(format!(
            "{flag} value looks like a flag: {value}"
        )));
    }
    Ok(())
}
