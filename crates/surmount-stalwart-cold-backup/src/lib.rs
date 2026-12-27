//! Cold backup of `/var/lib/stalwart-mail` onto
//! `/mnt/hdd/backups/stalwart-mail/live-store`.
//!
//! Production order: preflight the dest, then `systemctl stop stalwart-mail`,
//! rsync the live store onto the scoped warm copy at
//! `/mnt/hdd/backups/stalwart-mail/live-store/` (`rsync -a --delete`,
//! incremental onto that directory, not a dated snapshot), write `SHA256SUMS`,
//! `systemctl start stalwart-mail`.
//!
//! Preflight runs before `systemctl stop` and before `rsync --delete`. It
//! refuses dest `/mnt/hdd/backups/stalwart-mail` (with or without a trailing
//! slash) and dest directories whose entries are dated snapshots (`YYYY-MM-DD`
//! or `YYYYMMDDTHHMMSSZ`). Dest missing, dest empty, dest created by this
//! tool, and a scoped dest with only live-store contents are allowed.
//!
//! This tool does not switch or delete NixOS generations (including generation
//! 85). It does not delete the live `/var/lib/stalwart-mail/db` tree as a
//! migrate. The live store is copied onto the backup dest; it is not wiped.

use std::fmt;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

pub const USAGE: &str = "\
Usage: surmount-stalwart-cold-backup [options]

  Preflight dest, stop stalwart-mail, rsync /var/lib/stalwart-mail onto the
  scoped warm copy at /mnt/hdd/backups/stalwart-mail/live-store/, write
  SHA256SUMS, start stalwart-mail.

  Refuses dest /mnt/hdd/backups/stalwart-mail (historical backups parent,
  with or without a trailing slash) and dest directories whose entries look
  like dated snapshots (YYYY-MM-DD or YYYYMMDDTHHMMSSZ). Guard runs before
  systemctl stop and before rsync --delete. Dest missing, dest empty, dest
  created by this tool, and a scoped dest with only live-store contents are
  allowed.

  --unit NAME          systemd unit (default: stalwart-mail)
  --store PATH         live store (default: /var/lib/stalwart-mail)
  --backup-dest PATH   scoped warm copy dest (default:
                       /mnt/hdd/backups/stalwart-mail/live-store)
  --systemctl PATH     systemctl binary (default: systemctl on PATH)
  --rsync PATH         rsync binary (default: rsync on PATH)
  -h, --help           print this help

  Env (flags override): SURMOUNT_COLD_BACKUP_UNIT, SURMOUNT_COLD_BACKUP_STORE,
  SURMOUNT_COLD_BACKUP_DEST, SURMOUNT_COLD_BACKUP_SYSTEMCTL,
  SURMOUNT_COLD_BACKUP_RSYNC.
";

pub const DEFAULT_UNIT: &str = "stalwart-mail";
pub const DEFAULT_STORE: &str = "/var/lib/stalwart-mail";
/// Scoped extra-disk copy. rsync -a --delete builds on this directory.
pub const DEFAULT_BACKUP_DEST: &str = "/mnt/hdd/backups/stalwart-mail/live-store";
/// Historical dated-snapshot parent. Refused as dest (trailing slash ignored).
const REFUSED_HISTORICAL_PARENT: &str = "/mnt/hdd/backups/stalwart-mail";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolError {
    pub message: String,
    pub exit_code: i32,
}

impl ToolError {
    pub fn fail(message: String) -> Self {
        Self {
            message,
            exit_code: 1,
        }
    }

    pub fn usage(message: String) -> Self {
        Self {
            message,
            exit_code: 2,
        }
    }
}

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ToolError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub unit: String,
    pub store: PathBuf,
    pub backup_dest: PathBuf,
    pub systemctl: PathBuf,
    pub rsync: PathBuf,
}

pub fn run<I, S>(args: I) -> Result<(), ToolError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    match parse_args(args)? {
        None => Ok(()),
        Some(cfg) => run_config(&cfg),
    }
}

/// `Ok(None)` is `--help` (already printed).
pub fn parse_args<I, S>(args: I) -> Result<Option<Config>, ToolError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let argv: Vec<String> = args.into_iter().map(|s| s.as_ref().to_string()).collect();
    let mut unit = env_or("SURMOUNT_COLD_BACKUP_UNIT", DEFAULT_UNIT);
    let mut store = env_or("SURMOUNT_COLD_BACKUP_STORE", DEFAULT_STORE);
    let mut backup_dest = env_or("SURMOUNT_COLD_BACKUP_DEST", DEFAULT_BACKUP_DEST);
    let mut systemctl_spec = env_or("SURMOUNT_COLD_BACKUP_SYSTEMCTL", "systemctl");
    let mut rsync_spec = env_or("SURMOUNT_COLD_BACKUP_RSYNC", "rsync");
    let mut i = 1;
    while i < argv.len() {
        let a = argv[i].as_str();
        match a {
            "-h" | "--help" => {
                print!("{USAGE}");
                return Ok(None);
            }
            "--unit" => {
                i += 1;
                unit = need(&argv, i, "--unit")?;
            }
            "--store" => {
                i += 1;
                store = need(&argv, i, "--store")?;
            }
            "--backup-dest" => {
                i += 1;
                backup_dest = need(&argv, i, "--backup-dest")?;
            }
            "--systemctl" => {
                i += 1;
                systemctl_spec = need(&argv, i, "--systemctl")?;
            }
            "--rsync" => {
                i += 1;
                rsync_spec = need(&argv, i, "--rsync")?;
            }
            other => {
                return Err(ToolError::usage(format!("unknown argument: {other}")));
            }
        }
        i += 1;
    }
    refuse_option_shaped("--unit", &unit)?;
    refuse_option_shaped("--store", &store)?;
    refuse_option_shaped("--backup-dest", &backup_dest)?;
    refuse_option_shaped("--systemctl", &systemctl_spec)?;
    refuse_option_shaped("--rsync", &rsync_spec)?;
    Ok(Some(Config {
        unit,
        store: PathBuf::from(store),
        backup_dest: PathBuf::from(backup_dest),
        systemctl: resolve_program(&systemctl_spec, "systemctl")?,
        rsync: resolve_program(&rsync_spec, "rsync")?,
    }))
}

pub fn run_config(cfg: &Config) -> Result<(), ToolError> {
    let store_meta = fs::symlink_metadata(&cfg.store).map_err(|e| {
        ToolError::fail(format!(
            "live store {} is not readable: {e}",
            cfg.store.display()
        ))
    })?;
    if !store_meta.is_dir() {
        return Err(ToolError::fail(format!(
            "live store {} is not a directory",
            cfg.store.display()
        )));
    }
    if trim_slash(&cfg.store) == trim_slash(&cfg.backup_dest) {
        return Err(ToolError::fail(
            "backup dest must not be the live store".into(),
        ));
    }
    refuse_backup_dest(&cfg.backup_dest)?;
    run_systemctl(cfg, "stop")?;
    let backup_err = copy_then_checksum(cfg).err();
    let start_err = run_systemctl(cfg, "start").err();
    match (backup_err, start_err) {
        (None, None) => Ok(()),
        (Some(e), None) => Err(e),
        (None, Some(e)) => Err(e),
        (Some(e), Some(start)) => Err(ToolError::fail(format!("{e}; then start failed: {start}"))),
    }
}

fn copy_then_checksum(cfg: &Config) -> Result<(), ToolError> {
    fs::create_dir_all(&cfg.backup_dest).map_err(|e| {
        ToolError::fail(format!(
            "create backup dest {}: {e}",
            cfg.backup_dest.display()
        ))
    })?;
    let store_slash = trailing_slash(&cfg.store);
    let dest_slash = trailing_slash(&cfg.backup_dest);
    run_cmd(
        &cfg.rsync,
        &["-a", "--delete", "--", &store_slash, &dest_slash],
        "rsync",
    )?;
    write_sha256sums(&cfg.backup_dest)
}

fn run_systemctl(cfg: &Config, action: &str) -> Result<(), ToolError> {
    run_cmd(
        &cfg.systemctl,
        &[action, &cfg.unit],
        &format!("systemctl {action}"),
    )
}

fn run_cmd(bin: &Path, args: &[&str], label: &str) -> Result<(), ToolError> {
    let status = Command::new(bin)
        .args(args)
        .status()
        .map_err(|e| ToolError::fail(format!("{label} ({}): {e}", bin.display())))?;
    if !status.success() {
        return Err(ToolError::fail(format!(
            "{label} exited {}",
            status.code().unwrap_or(-1)
        )));
    }
    Ok(())
}

pub fn write_sha256sums(dest: &Path) -> Result<(), ToolError> {
    let files = collect_regular_files(dest)?;
    let tmp = dest.join("SHA256SUMS.tmp");
    let final_path = dest.join("SHA256SUMS");
    let mut out = File::create(&tmp)
        .map_err(|e| ToolError::fail(format!("create {}: {e}", tmp.display())))?;
    for path in &files {
        let hash = sha256_hex_file(path)?;
        let rel = path.strip_prefix(dest).unwrap_or(path);
        let rel = rel.to_string_lossy();
        writeln!(out, "{hash}  {rel}")
            .map_err(|e| ToolError::fail(format!("write {}: {e}", tmp.display())))?;
    }
    out.flush()
        .map_err(|e| ToolError::fail(format!("flush {}: {e}", tmp.display())))?;
    drop(out);
    fs::rename(&tmp, &final_path).map_err(|e| {
        ToolError::fail(format!(
            "rename {} -> {}: {e}",
            tmp.display(),
            final_path.display()
        ))
    })?;
    Ok(())
}

pub fn sha256_hex_file(path: &Path) -> Result<String, ToolError> {
    let mut file =
        File::open(path).map_err(|e| ToolError::fail(format!("open {}: {e}", path.display())))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| ToolError::fail(format!("read {}: {e}", path.display())))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(to_lower_hex(hasher.finalize().as_slice()))
}

fn collect_regular_files(root: &Path) -> Result<Vec<PathBuf>, ToolError> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let rd = fs::read_dir(&dir)
            .map_err(|e| ToolError::fail(format!("read dir {}: {e}", dir.display())))?;
        for ent in rd {
            let ent =
                ent.map_err(|e| ToolError::fail(format!("read dir {}: {e}", dir.display())))?;
            let path = ent.path();
            let meta = fs::symlink_metadata(&path)
                .map_err(|e| ToolError::fail(format!("stat {}: {e}", path.display())))?;
            let ft = meta.file_type();
            if ft.is_dir() {
                stack.push(path);
            } else if ft.is_file() {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if name == "SHA256SUMS" || name == "SHA256SUMS.tmp" {
                    continue;
                }
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

fn to_lower_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn env_or(name: &str, default: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default.to_string())
}

fn need(argv: &[String], i: usize, flag: &str) -> Result<String, ToolError> {
    let Some(v) = argv.get(i) else {
        return Err(ToolError::usage(format!("{flag} needs a value")));
    };
    if v.starts_with('-') {
        return Err(ToolError::usage(format!(
            "{flag} value looks like a flag: {v}"
        )));
    }
    Ok(v.clone())
}

fn refuse_option_shaped(flag: &str, value: &str) -> Result<(), ToolError> {
    if value.is_empty() {
        return Err(ToolError::usage(format!("{flag} is empty")));
    }
    if value.starts_with('-') {
        return Err(ToolError::usage(format!(
            "{flag} value looks like a flag: {value}"
        )));
    }
    Ok(())
}

fn resolve_program(spec: &str, what: &str) -> Result<PathBuf, ToolError> {
    let path = Path::new(spec);
    if spec.contains('/') {
        if path.is_file() {
            return Ok(path.to_path_buf());
        }
        return Err(ToolError::fail(format!("{what} not found: {spec}")));
    }
    let search = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&search) {
        let candidate = dir.join(spec);
        if candidate.is_file() {
            return Ok(candidate);
        }
    }
    Err(ToolError::fail(format!("{what} not found on PATH: {spec}")))
}

fn refuse_if_historical_path(dest: &Path, label: &str) -> Result<(), ToolError> {
    let trimmed = trim_slash(dest);
    if trimmed == PathBuf::from(REFUSED_HISTORICAL_PARENT) {
        return Err(ToolError::fail(format!(
            "backup dest {label} is the historical backups parent {}; refuse before systemctl stop and rsync --delete",
            REFUSED_HISTORICAL_PARENT
        )));
    }
    if let Some(name) = trimmed.file_name().and_then(|n| n.to_str())
        && is_historical_backup_name(name)
    {
        return Err(ToolError::fail(format!(
            "backup dest {label} is historical snapshot {name}; refuse before systemctl stop and rsync --delete"
        )));
    }
    Ok(())
}

fn refuse_backup_dest(dest: &Path) -> Result<(), ToolError> {
    refuse_if_historical_path(dest, &dest.display().to_string())?;
    if let Ok(target) = fs::read_link(dest) {
        let joined = if target.is_absolute() {
            target
        } else {
            dest.parent().unwrap_or_else(|| Path::new(".")).join(target)
        };
        refuse_if_historical_path(&joined, &dest.display().to_string())?;
    }
    if let Ok(canon) = fs::canonicalize(dest) {
        refuse_if_historical_path(&canon, &dest.display().to_string())?;
    }
    match fs::read_dir(dest) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(ToolError::fail(format!(
            "read backup dest {}: {e}",
            dest.display()
        ))),
        Ok(rd) => {
            for ent in rd {
                let ent = ent.map_err(|e| {
                    ToolError::fail(format!("read backup dest {}: {e}", dest.display()))
                })?;
                let name = ent.file_name();
                let name = name.to_string_lossy();
                if is_historical_backup_name(name.as_ref()) {
                    return Err(ToolError::fail(format!(
                        "backup dest {} contains historical snapshot {name}; refuse before systemctl stop and rsync --delete",
                        dest.display()
                    )));
                }
            }
            Ok(())
        }
    }
}

fn is_historical_backup_name(name: &str) -> bool {
    is_yyyy_mm_dd(name) || is_compact_utc_stamp(name)
}

fn is_yyyy_mm_dd(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b[..4].iter().all(|c| c.is_ascii_digit())
        && b[5..7].iter().all(|c| c.is_ascii_digit())
        && b[8..].iter().all(|c| c.is_ascii_digit())
}

fn is_compact_utc_stamp(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() == 16
        && b[8] == b'T'
        && b[15] == b'Z'
        && b[..8].iter().all(|c| c.is_ascii_digit())
        && b[9..15].iter().all(|c| c.is_ascii_digit())
}

fn trim_slash(p: &Path) -> PathBuf {
    PathBuf::from(p.to_string_lossy().trim_end_matches('/'))
}

fn trailing_slash(p: &Path) -> String {
    let s = p.to_string_lossy();
    if s.ends_with('/') {
        s.into_owned()
    } else {
        format!("{s}/")
    }
}
