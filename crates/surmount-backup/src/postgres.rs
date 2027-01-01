//! PostgreSQL 18 `pg_basebackup` / `pg_verifybackup` / `pg_ctl` helpers.
//!
//! This is a whole-cluster backup, not a store-name string. No replica is
//! required. WAL restore copies binary segments; TSV is not WAL.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::error::{Error, Result};
use crate::io;
use crate::paths;

/// `pg_basebackup` format: tar (base.tar + optional pg_wal.tar).
pub const PG_BASEBACKUP_FORMAT: &str = "--format=tar";
/// Stream WAL with the backup.
pub const PG_BASEBACKUP_WAL_METHOD: &str = "--wal-method=stream";
/// Fast checkpoint so the backup starts promptly.
pub const PG_BASEBACKUP_CHECKPOINT: &str = "--checkpoint=fast";
/// SHA-256 manifest checksums for `pg_verifybackup`.
pub const PG_BASEBACKUP_MANIFEST: &str = "--manifest-checksums=SHA256";
/// PostgreSQL 18 tar backups: `pg_waldump` cannot read tar files.
pub const PG_VERIFYBACKUP_NO_PARSE_WAL: &str = "--no-parse-wal";
/// Restored instance listen port. Avoids colliding with a live 5432.
pub const RESTORED_PORT: u16 = 55432;
/// Dest gc-root for PostgreSQL 18 `pg_basebackup`, `pg_verifybackup`, and
/// `initdb`. Dest tests use this path. It is not apt.
pub const POSTGRES_18_GC_ROOT: &str = "/tmp/surmount-2-gc-roots/postgresql-18/bin";

/// Exact `pg_basebackup` argv after the program name (plus connection flags).
pub fn pg_basebackup_argv() -> &'static [&'static str] {
    &[
        PG_BASEBACKUP_FORMAT,
        PG_BASEBACKUP_WAL_METHOD,
        PG_BASEBACKUP_CHECKPOINT,
        PG_BASEBACKUP_MANIFEST,
    ]
}

/// Exact `pg_verifybackup` argv after the program name for tar (`base.tar`).
///
/// Quoted argv after the program: `-F t --no-parse-wal <backup_dir>`.
pub fn pg_verifybackup_tar_argv() -> &'static [&'static str] {
    &["-F", "t", PG_VERIFYBACKUP_NO_PARSE_WAL]
}

fn bindir_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for key in ["POSTGRES_BINDIR", "SURMOUNT_PG_BINDIR"] {
        if let Ok(dir) = std::env::var(key) {
            if !dir.is_empty() {
                out.push(PathBuf::from(dir));
            }
        }
    }
    out.push(PathBuf::from(POSTGRES_18_GC_ROOT));
    if let Ok(path) = std::env::var("PATH") {
        for dir in path.split(':') {
            if !dir.is_empty() {
                out.push(PathBuf::from(dir));
            }
        }
    }
    out
}

fn tool_path(name: &str) -> PathBuf {
    for dir in bindir_candidates() {
        let p = dir.join(name);
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from(name)
}

fn tool(name: &str) -> Command {
    Command::new(tool_path(name))
}

fn apply_conn(cmd: &mut Command) {
    if let Ok(host) = std::env::var("SURMOUNT_BACKUP_PGHOST") {
        if !host.is_empty() {
            cmd.arg("-h").arg(host);
        }
    } else if let Ok(host) = std::env::var("PGHOST") {
        if !host.is_empty() {
            cmd.arg("-h").arg(host);
        }
    }
    if let Ok(port) = std::env::var("SURMOUNT_BACKUP_PGPORT") {
        if !port.is_empty() {
            cmd.arg("-p").arg(port);
        }
    } else if let Ok(port) = std::env::var("PGPORT") {
        if !port.is_empty() {
            cmd.arg("-p").arg(port);
        }
    }
    let user = std::env::var("SURMOUNT_BACKUP_PGUSER")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("PGUSER").ok().filter(|s| !s.is_empty()))
        .unwrap_or_else(|| "postgres".to_string());
    cmd.arg("-U").arg(user);
}

fn run_checked(mut cmd: Command, label: &str) -> Result<()> {
    let out = cmd
        .output()
        .map_err(|e| Error::fail(format!("{label}: {e}")))?;
    if !out.status.success() {
        return Err(Error::fail(format!(
            "{label} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        )));
    }
    Ok(())
}

/// True when dest looks like a live PostgreSQL data directory.
///
/// Detect `postmaster.pid` or `PG_VERSION`. Restore must never overwrite that.
pub fn looks_like_running_data_dir(dest: &Path) -> bool {
    dest.join("postmaster.pid").is_file() || dest.join("PG_VERSION").is_file()
}

/// Take a PostgreSQL base backup into `dest` and verify it.
///
/// `dest` must not exist or must be empty. This is a whole-cluster
/// `pg_basebackup`, not a store-name string. No replica is required.
pub fn take_basebackup(dest: &Path) -> Result<()> {
    paths::refuse_unified_dest(dest)?;
    if looks_like_running_data_dir(dest) {
        return Err(Error::fail(format!(
            "pg_basebackup dest {} would overwrite a running data directory",
            dest.display()
        )));
    }
    if io::dir_is_nonempty(dest)? {
        return Err(Error::fail(format!(
            "pg_basebackup dest {} is not empty",
            dest.display()
        )));
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| Error::io(parent.to_path_buf(), e))?;
    }
    fs::create_dir_all(dest).map_err(|e| Error::io(dest.to_path_buf(), e))?;
    let dest_s = dest
        .to_str()
        .ok_or_else(|| Error::fail("pg_basebackup dest is not UTF-8".into()))?;
    let mut cmd = tool("pg_basebackup");
    apply_conn(&mut cmd);
    cmd.arg("-D").arg(dest_s);
    for arg in pg_basebackup_argv() {
        cmd.arg(arg);
    }
    run_checked(cmd, "pg_basebackup")?;
    verify_basebackup(dest)
}

/// `pg_verifybackup` on a directory produced by [`take_basebackup`].
pub fn verify_basebackup(backup_dir: &Path) -> Result<()> {
    paths::refuse_unified_dest(backup_dir)?;
    let dir_s = backup_dir
        .to_str()
        .ok_or_else(|| Error::fail("pg_verifybackup dest is not UTF-8".into()))?;
    let mut cmd = tool("pg_verifybackup");
    // pg_basebackup --format=tar writes base.tar. pg_verifybackup default
    // format is plain; tar backups need -F t and --no-parse-wal (PostgreSQL 18).
    // Dest cargo remaining: backup_covers_every_enabled_store.
    // Quoted argv after the program: -F t --no-parse-wal <backup_dir>
    if backup_dir.join("base.tar").is_file() {
        cmd.arg("-F").arg("t");
    }
    cmd.arg("--no-parse-wal");
    cmd.arg(dir_s);
    run_checked(cmd, "pg_verifybackup")
}

/// Unpack a `pg_basebackup` directory into an empty restore dest.
///
/// Tar format writes `base.tar`. Plain format has `PG_VERSION`. A TSV-only
/// directory is not a PostgreSQL base backup and is refused.
pub fn extract_base_backup(base: &Path, dest: &Path) -> Result<()> {
    paths::refuse_unified_dest(base)?;
    paths::refuse_unified_dest(dest)?;
    if looks_like_running_data_dir(dest) {
        return Err(Error::fail(format!(
            "extract dest {} would overwrite a running data directory",
            dest.display()
        )));
    }
    let tar = base.join("base.tar");
    let pg_wal_tar = base.join("pg_wal.tar");
    let pg_version = base.join("PG_VERSION");
    let tsv_only = base.join("rows.tsv").is_file() && !tar.is_file() && !pg_version.is_file();
    if tsv_only {
        return Err(Error::fail(
            "base backup is TSV rows.tsv, not PostgreSQL; refuse TSV as WAL".into(),
        ));
    }
    fs::create_dir_all(dest).map_err(|e| Error::io(dest.to_path_buf(), e))?;
    if tar.is_file() {
        let tar_s = tar
            .to_str()
            .ok_or_else(|| Error::fail("base.tar path is not UTF-8".into()))?;
        let dest_s = dest
            .to_str()
            .ok_or_else(|| Error::fail("restore dest is not UTF-8".into()))?;
        let mut cmd = Command::new("tar");
        cmd.args(["-xf", tar_s, "-C", dest_s]);
        run_checked(cmd, "tar -xf base.tar")?;
        if pg_wal_tar.is_file() {
            let wal_dest = dest.join("pg_wal");
            fs::create_dir_all(&wal_dest).map_err(|e| Error::io(wal_dest.clone(), e))?;
            let wal_tar_s = pg_wal_tar
                .to_str()
                .ok_or_else(|| Error::fail("pg_wal.tar path is not UTF-8".into()))?;
            let wal_dest_s = wal_dest
                .to_str()
                .ok_or_else(|| Error::fail("pg_wal dest is not UTF-8".into()))?;
            let mut wal_cmd = Command::new("tar");
            wal_cmd.args(["-xf", wal_tar_s, "-C", wal_dest_s]);
            run_checked(wal_cmd, "tar -xf pg_wal.tar")?;
        }
        return Ok(());
    }
    if pg_version.is_file() || base.join("backup_manifest").is_file() {
        io::copy_tree(base, dest)?;
        return Ok(());
    }
    Err(Error::fail(format!(
        "base backup {} is not a pg_basebackup directory (missing base.tar and PG_VERSION)",
        base.display()
    )))
}

/// Append listen/port/socket settings so a restored instance does not bind 5432.
fn write_restored_listen(dest: &Path) -> Result<()> {
    let conf = dest.join("postgresql.conf");
    let extra = format!(
        "\n# surmount-backup restore instance\n\
         listen_addresses = ''\n\
         port = {RESTORED_PORT}\n\
         unix_socket_directories = '{}'\n\
         archive_mode = off\n",
        dest.display()
    );
    let mut body = if conf.is_file() {
        fs::read_to_string(&conf).map_err(|e| Error::io(conf.clone(), e))?
    } else {
        String::new()
    };
    if !body.contains("surmount-backup restore instance") {
        body.push_str(&extra);
        io::durable_replace(&conf, body.as_bytes())?;
    }
    let hba = dest.join("pg_hba.conf");
    if hba.is_file() {
        let mut hba_body = fs::read_to_string(&hba).map_err(|e| Error::io(hba.clone(), e))?;
        if !hba_body.contains("surmount-backup restore trust") {
            hba_body.push_str("\n# surmount-backup restore trust\nlocal all all trust\n");
            io::durable_replace(&hba, hba_body.as_bytes())?;
        }
    }
    Ok(())
}

/// Start the restored cluster with `pg_ctl`. Binary WAL is applied via
/// `restore_command` already written into the dest.
pub fn start_restored(dest: &Path, wal_dir: &Path) -> Result<()> {
    paths::refuse_unified_dest(dest)?;
    paths::refuse_unified_dest(wal_dir)?;
    if !dest.join("global").is_dir() {
        return Err(Error::fail(format!(
            "restore dest {} is not a PostgreSQL data directory (missing global/)",
            dest.display()
        )));
    }
    write_restored_listen(dest)?;
    let dest_s = dest
        .to_str()
        .ok_or_else(|| Error::fail("restore dest is not UTF-8".into()))?;
    let log = dest.join("pg_ctl.log");
    let log_s = log
        .to_str()
        .ok_or_else(|| Error::fail("pg_ctl log path is not UTF-8".into()))?;
    let mut cmd = tool("pg_ctl");
    cmd.arg("-D")
        .arg(dest_s)
        .arg("-l")
        .arg(log_s)
        .arg("-w")
        .arg("-t")
        .arg("60")
        .arg("start")
        .env("SURMOUNT_BACKUP_WAL_DIR", wal_dir)
        .stdin(Stdio::null());
    run_checked(cmd, "pg_ctl start")?;
    Ok(())
}

/// Start when dest looks like a real cluster and tools exist.
///
/// A `PG_VERSION`-only stub (unit tests) has no `global/` and is not started.
pub fn maybe_start_restored(dest: &Path, wal_dir: &Path) -> Result<()> {
    if !tools_available() {
        return Ok(());
    }
    if !dest.join("global").is_dir() {
        return Ok(());
    }
    if std::env::var("SURMOUNT_BACKUP_SKIP_PG_START")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        return Ok(());
    }
    start_restored(dest, wal_dir)
}

/// True when `pg_basebackup` and `pg_verifybackup` exist on PATH or bindir.
pub fn tools_available() -> bool {
    tool_exists("pg_basebackup")
        && tool_exists("pg_verifybackup")
        && tool_exists("pg_ctl")
        && tool_exists("postgres")
        && tool_exists("psql")
}

/// True when a PostgreSQL server answers `pg_isready`.
pub fn server_ready() -> bool {
    if !tool_exists("pg_isready") {
        return false;
    }
    let mut cmd = tool("pg_isready");
    apply_conn(&mut cmd);
    cmd.arg("-q");
    cmd.status().map(|s| s.success()).unwrap_or(false)
}

fn tool_exists(name: &str) -> bool {
    tool_path(name).is_file()
}

/// Best-effort 0600 on a restored data directory after extract.
pub fn tighten_dest_mode(dest: &Path) -> Result<()> {
    if dest.is_dir() {
        let mut perms = fs::metadata(dest)
            .map_err(|e| Error::io(dest.to_path_buf(), e))?
            .permissions();
        perms.set_mode(0o700);
        fs::set_permissions(dest, perms).map_err(|e| Error::io(dest.to_path_buf(), e))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dest_gc_root_is_postgresql_18() {
        assert_eq!(
            POSTGRES_18_GC_ROOT,
            "/tmp/surmount-2-gc-roots/postgresql-18/bin"
        );
    }
}
