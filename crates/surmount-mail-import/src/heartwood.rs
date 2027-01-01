//! Heartwood spec 7.2 contracts for Maildir++ import.
//!
//! Never calls `stalwart-cli import`. Never opens `/var/lib/stalwart-mail/db`.
//! Blobs import into PostgreSQL first, then copy to Carbonado.
//!
//! This crate does not copy blob bytes. HMAC-SHA256 CTR encryption of
//! `subspace_t` bodies is owned by `surmount-stalwart-ops` (`blob_aead`, env
//! `SURMOUNT_STALWART_BLOB_KEY`).

use std::fs;
use std::path::Path;

use crate::{Result, ToolError};

/// Live 0.16 RocksDB directory. Never open with a 1.x engine.
pub const LIVE_DB: &str = "/var/lib/stalwart-mail/db";
/// Blob import order from Heartwood spec 7.2 step 7.
pub const BLOB_IMPORT_STAGES: &[&str] = &["postgresql", "carbonado"];
/// Crate that encrypts Carbonado `subspace_t` bodies. Mail-import does not
/// copy blob bytes and does not take a carbonado or aead dependency.
pub const BLOB_ENCRYPTION_OWNER_CRATE: &str = "surmount-stalwart-ops";

/// One message in a Maildir++ tree.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct MailboxRecord {
    pub folder: String,
    pub name: String,
}

/// Fail closed on the live Stalwart store path.
pub fn refuse_live_store(path: &Path) -> Result<()> {
    let n = path.to_string_lossy();
    if n == LIVE_DB
        || n == "/var/lib/stalwart-mail"
        || n == "/var/lib/stalwart-mail/db-v1"
        || n.starts_with("/var/lib/stalwart-mail/")
    {
        return Err(ToolError::fail(format!(
            "refusing live Stalwart store path {}: do not migrate generation 85 and do not point a second engine at {LIVE_DB}",
            path.display()
        )));
    }
    Ok(())
}

/// `stalwart-cli` is used only to resolve Account id. `import` is forbidden.
pub fn stalwart_cli_query_args(account: &str) -> Vec<String> {
    let where_c = if account.contains('@') {
        format!("emailAddress={account}")
    } else {
        format!("name={account}")
    };
    vec![
        "query".into(),
        "Account".into(),
        "--where".into(),
        where_c,
        "--fields".into(),
        "id,name,emailAddress".into(),
        "--json".into(),
    ]
}

/// True when a planned `stalwart-cli` argv would invoke `import`.
pub fn planned_stalwart_cli_invokes_import(args: &[String]) -> bool {
    args.iter().any(|a| a == "import")
}

/// Next blob stage after `done`. PostgreSQL is always first.
pub fn next_blob_stage(done: &[&str]) -> Option<&'static str> {
    BLOB_IMPORT_STAGES
        .iter()
        .copied()
        .find(|stage| !done.contains(stage))
}

/// Walk a Maildir++ tree (cur/new plus `.Folder` children). Skips `tmp`.
pub fn mailbox_records_from_maildir(root: &Path) -> Result<Vec<MailboxRecord>> {
    refuse_live_store(root)?;
    if !root.is_dir() {
        return Err(ToolError::fail(format!(
            "Maildir path not found: {}",
            root.display()
        )));
    }
    let mut out = Vec::new();
    collect_folder(root, "", &mut out)?;
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name();
        let s = name.to_string_lossy();
        if s.starts_with('.') && s != "." && s != ".." && entry.file_type()?.is_dir() {
            collect_folder(root, s.as_ref(), &mut out)?;
        }
    }
    out.sort();
    Ok(out)
}

/// Stable digest of mailbox records for lossless compare.
pub fn mailbox_digest(records: &[MailboxRecord]) -> String {
    let mut payload = String::new();
    for r in records {
        payload.push_str(&r.folder);
        payload.push('/');
        payload.push_str(&r.name);
        payload.push('\n');
    }
    hex_fnv64(payload.as_bytes())
}

fn collect_folder(root: &Path, folder: &str, out: &mut Vec<MailboxRecord>) -> Result<()> {
    let base = if folder.is_empty() {
        root.to_path_buf()
    } else {
        root.join(folder)
    };
    let folder_name = if folder.is_empty() {
        "INBOX".to_string()
    } else {
        folder.trim_start_matches('.').replace('.', "/")
    };
    for sub in ["cur", "new"] {
        let dir = base.join(sub);
        if !dir.is_dir() {
            continue;
        }
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                out.push(MailboxRecord {
                    folder: folder_name.clone(),
                    name: entry.file_name().to_string_lossy().into_owned(),
                });
            }
        }
    }
    Ok(())
}

fn hex_fnv64(bytes: &[u8]) -> String {
    let mut h = 0xcbf29ce484222325u64;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}
