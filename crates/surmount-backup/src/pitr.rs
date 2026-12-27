//! Base backup plus binary WAL replay into a new empty directory.
//!
//! Never overwrite a running data directory. Dest must be empty.
//! WAL is opaque PostgreSQL 18 binary segments applied through
//! `restore_command`. This module does not treat TSV as WAL.

use std::fs;
use std::path::Path;

use crate::error::{Error, Result};
use crate::io;
use crate::paths;
use crate::postgres;

fn paths_equal(a: &Path, b: &Path) -> bool {
    let ta = paths::trim_slash(a);
    let tb = paths::trim_slash(b);
    if ta == tb {
        return true;
    }
    match (fs::canonicalize(&ta), fs::canonicalize(&tb)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => false,
    }
}

fn refuse_running_dest(dest: &Path, running_data_dir: Option<&Path>) -> Result<()> {
    if let Some(running) = running_data_dir
        && paths_equal(dest, running)
    {
        return Err(Error::fail(format!(
            "restore dest {} would overwrite the running data directory {}",
            dest.display(),
            running.display()
        )));
    }
    if postgres::looks_like_running_data_dir(dest) {
        return Err(Error::fail(format!(
            "restore dest {} would overwrite the running data directory (postmaster.pid or PG_VERSION present)",
            dest.display()
        )));
    }
    Ok(())
}

/// Restore a PostgreSQL base backup into `dest` and write recovery settings.
///
/// Copies/unwraps the base backup into an empty dest, writes
/// `restore_command` that copies binary WAL segments, `recovery_target_time`,
/// and `recovery.signal`. Then starts `pg_ctl` when dest is a real cluster.
pub fn restore_pitr(
    target_time: &str,
    dest: &Path,
    base: &Path,
    wal_dir: &Path,
    running_data_dir: Option<&Path>,
) -> Result<()> {
    if target_time.is_empty() {
        return Err(Error::usage("--target-time is empty".into()));
    }
    paths::refuse_unified_dest(dest)?;
    paths::refuse_unified_dest(wal_dir)?;
    paths::refuse_unified_dest(base)?;
    refuse_running_dest(dest, running_data_dir)?;
    if io::dir_is_nonempty(dest)? {
        return Err(Error::fail(format!(
            "restore dest {} is not empty",
            dest.display()
        )));
    }
    if !base.is_dir() {
        return Err(Error::fail(format!(
            "base backup {} is not a directory",
            base.display()
        )));
    }
    fs::create_dir_all(dest).map_err(|e| Error::io(dest.to_path_buf(), e))?;
    postgres::extract_base_backup(base, dest)?;
    postgres::tighten_dest_mode(dest)?;
    let auto = format!(
        "restore_command = 'surmount-backup wal-restore %f %p'\n\
         recovery_target_time = '{target_time}'\n\
         recovery_target_action = 'promote'\n"
    );
    io::durable_replace(&dest.join("postgresql.auto.conf"), auto.as_bytes())?;
    let conf_path = dest.join("postgresql.conf");
    let mut conf_body = if conf_path.is_file() {
        fs::read_to_string(&conf_path).map_err(|e| Error::io(conf_path.clone(), e))?
    } else {
        String::new()
    };
    if !conf_body.contains("restore_command") {
        conf_body.push('\n');
        conf_body.push_str(&auto);
        io::durable_replace(&conf_path, conf_body.as_bytes())?;
    }
    io::durable_replace(&dest.join("recovery.signal"), b"")?;
    postgres::maybe_start_restored(dest, wal_dir)?;
    Ok(())
}
