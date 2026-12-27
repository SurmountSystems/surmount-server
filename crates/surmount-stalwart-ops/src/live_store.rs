//! Refuse live Stalwart store paths. Tools prepare PostgreSQL plus Keep
//! operations. They do not migrate generation 85 and they do not point a
//! second engine at `/var/lib/stalwart-mail/db`.

use std::path::{Component, Path};

use crate::error::{Result, ToolError};

/// Live 0.16 RocksDB directory. Never open with a 1.x engine.
pub const LIVE_DB: &str = "/var/lib/stalwart-mail/db";
/// Live 1.x store directory on surmount-1. Not disposable.
pub const LIVE_DB_V1: &str = "/var/lib/stalwart-mail/db-v1";
/// Live Stalwart state root.
pub const LIVE_STORE: &str = "/var/lib/stalwart-mail";
/// Repository Stalwart pin. Live host remains 1.2.4 until the operator switches.
pub const REPOSITORY_ENGINE: &str = "1.3.2";

/// True when `path` is the live store, live db, or live db-v1.
pub fn is_live_stalwart_store(path: &Path) -> bool {
    let n = normalize_path(path);
    n == LIVE_DB || n == LIVE_DB_V1 || n == LIVE_STORE || n.starts_with("/var/lib/stalwart-mail/")
}

/// Fail closed on live store paths. Fixture temp dirs are allowed.
pub fn refuse_live_stalwart_store(path: &Path) -> Result<()> {
    if is_live_stalwart_store(path) {
        return Err(ToolError::fail(format!(
            "refusing live Stalwart store path {}: do not migrate generation 85 and do not point a second engine at {LIVE_DB}",
            path.display()
        )));
    }
    Ok(())
}

/// Never open the old 0.16 `db` directory with a 1.x engine.
pub fn refuse_engine_on_legacy_db(engine: &str, store: &Path) -> Result<()> {
    refuse_live_stalwart_store(store)?;
    let n = normalize_path(store);
    let is_legacy_db = n == LIVE_DB || n.ends_with("/db") && !n.ends_with("/db-v1");
    if engine.starts_with("1.") && is_legacy_db {
        return Err(ToolError::fail(format!(
            "never open the old 0.16 db directory {} with engine {engine}",
            store.display()
        )));
    }
    Ok(())
}

fn normalize_path(path: &Path) -> String {
    let mut out = String::new();
    for c in path.components() {
        match c {
            Component::RootDir => out.push('/'),
            Component::Normal(s) => {
                if !out.ends_with('/') {
                    out.push('/');
                }
                out.push_str(&s.to_string_lossy());
            }
            Component::CurDir | Component::Prefix(_) => {}
            Component::ParentDir => {
                if let Some(i) = out.rfind('/') {
                    out.truncate(i);
                    if out.is_empty() {
                        out.push('/');
                    }
                }
            }
        }
    }
    if out.is_empty() {
        path.to_string_lossy().trim_end_matches('/').to_string()
    } else if out.len() > 1 {
        out.trim_end_matches('/').to_string()
    } else {
        out
    }
}
