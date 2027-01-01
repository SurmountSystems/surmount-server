//! `surmount-stalwart-ops pg-migrate sanitize` and fixture export/import.
//!
//! Never runs a live migrate against generation 85. Never points a second
//! engine at `/var/lib/stalwart-mail/db`. Unset CONFIG_PATH before export.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::error::{Result, ToolError};
use crate::live_store::{
    LIVE_DB, REPOSITORY_ENGINE, refuse_engine_on_legacy_db, refuse_live_stalwart_store,
};

/// Export families required by Heartwood spec 7.2.
pub const EXPORT_FAMILIES: &[&str] = &[
    "data",
    "registry",
    "blob",
    "changelog",
    "queue",
    "report",
    "telemetry",
    "tasks",
];

/// Result of replacing inline private keys with File references.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SanitizeReport {
    pub replaced: usize,
    pub dest: PathBuf,
}

/// Result of a fixture export/import. Live stores are never used.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LogicalDump {
    pub mailboxes: Value,
    pub queue: Value,
    pub attachments: Value,
    pub families: Vec<String>,
}

/// True when text still contains PEM private-key material.
pub fn dump_contains_private_key_material(text: &str) -> bool {
    text.contains("BEGIN PRIVATE KEY")
        || text.contains("BEGIN RSA PRIVATE KEY")
        || text.contains("BEGIN EC PRIVATE KEY")
        || text.contains("BEGIN OPENSSH PRIVATE KEY")
        || text.contains("BEGIN ENCRYPTED PRIVATE KEY")
}

/// Fail if CONFIG_PATH would override `--config`.
pub fn refuse_config_path_override() -> Result<()> {
    if env::var_os("CONFIG_PATH").is_some() {
        return Err(ToolError::blocked(
            "CONFIG_PATH is set; unset it so command-line --config is not overridden",
        ));
    }
    Ok(())
}

/// Replace inline private keys with local File references. Fail if any remain.
/// The unsanitized dump never leaves the source tree.
pub fn sanitize_export_dump(src: &Path, dest: &Path) -> Result<SanitizeReport> {
    refuse_live_stalwart_store(src)?;
    refuse_live_stalwart_store(dest)?;
    refuse_engine_on_legacy_db(REPOSITORY_ENGINE, src)?;
    if !src.is_dir() {
        return Err(ToolError::fail(format!(
            "sanitize source is not a directory: {}",
            src.display()
        )));
    }
    fs::create_dir_all(dest)?;
    let mut replaced = 0usize;
    copy_sanitize(src, dest, &mut replaced)?;
    if dest_still_has_keys(dest)? {
        return Err(ToolError::fail(
            "sanitized dump still contains private key material",
        ));
    }
    Ok(SanitizeReport {
        replaced,
        dest: dest.to_path_buf(),
    })
}

/// Load fixture mailbox, queue, and attachments from a dump directory.
pub fn load_logical_dump(dir: &Path) -> Result<LogicalDump> {
    refuse_live_stalwart_store(dir)?;
    let mailboxes = read_json_file(&dir.join("data").join("mailboxes.json"))?;
    let queue = read_json_file(&dir.join("queue").join("queue.json"))?;
    let attachments = read_json_file(&dir.join("blob").join("attachments.json"))?;
    let mut families = Vec::new();
    for family in EXPORT_FAMILIES {
        if dir.join(family).exists() {
            families.push((*family).to_string());
        }
    }
    Ok(LogicalDump {
        mailboxes,
        queue,
        attachments,
        families,
    })
}

/// Import a sanitized dump into an empty destination. Refuses a nonempty dest
/// and refuses live store paths.
pub fn import_logical_dump(src: &Path, dest: &Path) -> Result<LogicalDump> {
    refuse_live_stalwart_store(src)?;
    refuse_live_stalwart_store(dest)?;
    if dest.exists() {
        let nonempty = fs::read_dir(dest)?.next().is_some();
        if nonempty {
            return Err(ToolError::fail(format!(
                "import dest is nonempty (rejected): {}",
                dest.display()
            )));
        }
    }
    fs::create_dir_all(dest)?;
    copy_tree(src, dest)?;
    load_logical_dump(dest)
}

/// Write a fixture dump. Refuses live store paths.
pub fn write_logical_dump(dir: &Path, dump: &LogicalDump) -> Result<()> {
    refuse_live_stalwart_store(dir)?;
    for family in EXPORT_FAMILIES {
        fs::create_dir_all(dir.join(family))?;
    }
    write_json(&dir.join("data").join("mailboxes.json"), &dump.mailboxes)?;
    write_json(&dir.join("queue").join("queue.json"), &dump.queue)?;
    write_json(
        &dir.join("blob").join("attachments.json"),
        &dump.attachments,
    )?;
    Ok(())
}

fn write_json(path: &Path, v: &Value) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = serde_json::to_vec_pretty(v).map_err(|e| ToolError::fail(e.to_string()))?;
    fs::write(path, bytes)?;
    Ok(())
}

/// Stable digest of mailbox, queue, and attachment JSON plus family names.
pub fn logical_dump_digest(dump: &LogicalDump) -> Result<String> {
    let payload = json!({
        "mailboxes": dump.mailboxes,
        "queue": dump.queue,
        "attachments": dump.attachments,
        "families": dump.families,
    });
    let bytes = serde_json::to_vec(&payload).map_err(|e| ToolError::fail(e.to_string()))?;
    Ok(hex_fnv64(&bytes))
}

/// FNV-1a 64-bit hex digest. Same process, same bytes, same digest.
pub fn hex_fnv64(bytes: &[u8]) -> String {
    let mut h = 0xcbf29ce484222325u64;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// Resume an interrupted fixture import. Copies missing files only.
pub fn import_logical_dump_after_interrupt(src: &Path, dest: &Path) -> Result<LogicalDump> {
    refuse_live_stalwart_store(src)?;
    refuse_live_stalwart_store(dest)?;
    fs::create_dir_all(dest)?;
    copy_missing(src, dest)?;
    load_logical_dump(dest)
}

fn copy_missing(src: &Path, dest: &Path) -> Result<()> {
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dest.join(entry.file_name());
        if entry.metadata()?.is_dir() {
            fs::create_dir_all(&to)?;
            copy_missing(&from, &to)?;
        } else if !to.exists() {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// Remove a fixture dest after a failed import. Refuses live store paths.
pub fn rollback_import(dest: &Path) -> Result<()> {
    refuse_live_stalwart_store(dest)?;
    if dest.exists() {
        fs::remove_dir_all(dest)?;
    }
    Ok(())
}

/// CLI: `pg-migrate sanitize --from DIR --to DIR`.
pub fn run_pg_migrate<I, S>(args: I) -> Result<()>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    refuse_config_path_override()?;
    let argv: Vec<String> = args.into_iter().map(|s| s.as_ref().to_string()).collect();
    if argv.is_empty() || argv.iter().any(|a| a == "-h" || a == "--help") {
        print_usage();
        return Ok(());
    }
    match argv[0].as_str() {
        "sanitize" => {
            let mut from = String::new();
            let mut to = String::new();
            let mut i = 1;
            while i < argv.len() {
                match argv[i].as_str() {
                    "--from" => {
                        i += 1;
                        from = need(&argv, i, "--from")?;
                    }
                    "--to" => {
                        i += 1;
                        to = need(&argv, i, "--to")?;
                    }
                    other => {
                        return Err(ToolError::blocked(format!("unknown sanitize flag {other}")));
                    }
                }
                i += 1;
            }
            if from.is_empty() || to.is_empty() {
                return Err(ToolError::blocked(
                    "pg-migrate sanitize needs --from DIR --to DIR",
                ));
            }
            if from == LIVE_DB || to == LIVE_DB {
                return Err(ToolError::fail(format!(
                    "refusing live path {LIVE_DB}; do not point a second engine at the live db"
                )));
            }
            let report = sanitize_export_dump(Path::new(&from), Path::new(&to))?;
            eprintln!(
                "pg-migrate sanitize: replaced {} private-key values into {}",
                report.replaced,
                report.dest.display()
            );
            Ok(())
        }
        other => Err(ToolError::blocked(format!(
            "unknown pg-migrate subcommand {other}"
        ))),
    }
}

fn print_usage() {
    print!(
        "\
Usage:
  surmount-stalwart-ops pg-migrate sanitize --from DIR --to DIR
  surmount-stalwart-ops blob-copy --from DIR --to DIR

Prepare PostgreSQL plus Keep operations. Never migrate live Stalwart 1.2.4.
Never point a second engine at /var/lib/stalwart-mail/db.
Unset CONFIG_PATH before export or import.
"
    );
}

fn need(argv: &[String], i: usize, flag: &str) -> Result<String> {
    argv.get(i)
        .cloned()
        .ok_or_else(|| ToolError::blocked(format!("{flag} needs a value")))
}

fn copy_sanitize(src: &Path, dest: &Path, replaced: &mut usize) -> Result<()> {
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        let from = entry.path();
        let to = dest.join(&name);
        let meta = entry.metadata()?;
        if meta.is_dir() {
            fs::create_dir_all(&to)?;
            copy_sanitize(&from, &to, replaced)?;
        } else {
            sanitize_file(&from, &to, replaced)?;
        }
    }
    Ok(())
}

fn sanitize_file(from: &Path, to: &Path, replaced: &mut usize) -> Result<()> {
    let bytes = fs::read(from)?;
    let text = String::from_utf8_lossy(&bytes);
    if let Ok(mut v) = serde_json::from_str::<Value>(&text) {
        sanitize_value(&mut v, replaced);
        let out = serde_json::to_vec_pretty(&v).map_err(|e| ToolError::fail(e.to_string()))?;
        fs::write(to, out)?;
        return Ok(());
    }
    // NDJSON: one JSON value per line.
    let mut lines_out = Vec::new();
    let mut any_json = false;
    for line in text.lines() {
        if line.trim().is_empty() {
            lines_out.push(String::new());
            continue;
        }
        if let Ok(mut v) = serde_json::from_str::<Value>(line) {
            any_json = true;
            sanitize_value(&mut v, replaced);
            lines_out.push(v.to_string());
        } else {
            lines_out.push(strip_pem_blocks(line, replaced));
        }
    }
    if any_json || dump_contains_private_key_material(&text) {
        fs::write(to, lines_out.join("\n"))?;
    } else {
        fs::write(to, bytes)?;
    }
    Ok(())
}

fn sanitize_value(v: &mut Value, replaced: &mut usize) {
    match v {
        Value::String(s) if dump_contains_private_key_material(s) => {
            *v = file_ref_for_key();
            *replaced += 1;
        }
        Value::Object(map) => {
            let keys: Vec<String> = map.keys().cloned().collect();
            for k in keys {
                if is_private_key_field(&k) {
                    let looks = match map.get(&k) {
                        Some(Value::String(s)) => dump_contains_private_key_material(s),
                        _ => false,
                    };
                    if looks {
                        map.insert(k, file_ref_for_key());
                        *replaced += 1;
                        continue;
                    }
                }
                if let Some(child) = map.get_mut(&k) {
                    sanitize_value(child, replaced);
                }
            }
        }
        Value::Array(a) => {
            for child in a.iter_mut() {
                sanitize_value(child, replaced);
            }
        }
        _ => {}
    }
}

fn is_private_key_field(k: &str) -> bool {
    let l = k.to_ascii_lowercase();
    l == "privatekey" || l == "private_key" || l == "secretkey" || l == "tlskey"
}

fn file_ref_for_key() -> Value {
    json!({
        "@type": "File",
        "filePath": "/var/lib/surmount/secrets/mail/dkim/local.pem"
    })
}

fn strip_pem_blocks(line: &str, replaced: &mut usize) -> String {
    if dump_contains_private_key_material(line) {
        *replaced += 1;
        "{\"@type\":\"File\",\"filePath\":\"/var/lib/surmount/secrets/mail/dkim/local.pem\"}"
            .to_string()
    } else {
        line.to_string()
    }
}

fn dest_still_has_keys(dest: &Path) -> Result<bool> {
    scan_keys(dest)
}

fn scan_keys(dir: &Path) -> Result<bool> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let p = entry.path();
        if entry.metadata()?.is_dir() {
            if scan_keys(&p)? {
                return Ok(true);
            }
        } else {
            let text = fs::read_to_string(&p).unwrap_or_default();
            if dump_contains_private_key_material(&text) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn copy_tree(src: &Path, dest: &Path) -> Result<()> {
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dest.join(entry.file_name());
        if entry.metadata()?.is_dir() {
            fs::create_dir_all(&to)?;
            copy_tree(&from, &to)?;
        } else {
            fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

fn read_json_file(path: &Path) -> Result<Value> {
    let text = fs::read_to_string(path)
        .map_err(|e| ToolError::fail(format!("missing dump file {}: {e}", path.display())))?;
    serde_json::from_str(&text).map_err(|e| ToolError::fail(e.to_string()))
}
