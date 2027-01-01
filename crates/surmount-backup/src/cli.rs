//! CLI: wal-archive, wal-restore, restore-pitr, run, verify.

use std::path::PathBuf;

use crate::error::{Error, Result};
use crate::paths::{self, ARCHIVE_COMMAND, DEFAULT_LOCAL_COPY, DEFAULT_WAL_DIR};
use crate::{pitr, run, wal};

pub const USAGE: &str = "\
Usage: surmount-backup <command> [options]

  Unified PITR backups. WAL archive is independent of replication.
  Destinations never include /mnt/hdd/backups/stalwart-mail or its
  historical dated snapshots (including 2026-12-12).

  archive_command (postgresql.conf): surmount-backup wal-archive %p %f

  wal-archive [--wal-dir DIR] [--local-copy DIR] <path> <filename>
  wal-restore [--wal-dir DIR] <filename> <path>
  restore-pitr --target-time RFC3339 --dest DIR --base DIR [--wal-dir DIR]
               [--running-data-dir DIR]
  run [--dest DIR] [--enabled STORE]...
  verify --dest DIR

  Env (flags override): SURMOUNT_BACKUP_WAL_DIR, SURMOUNT_BACKUP_LOCAL_COPY,
  SURMOUNT_BACKUP_RUNNING_DATA_DIR. Replication is not required.

  -h, --help           print this help
";

pub enum Command {
    Help,
    WalArchive {
        src: PathBuf,
        filename: String,
        wal_dir: PathBuf,
        local_copy: PathBuf,
    },
    WalRestore {
        filename: String,
        dest: PathBuf,
        wal_dir: PathBuf,
    },
    RestorePitr {
        target_time: String,
        dest: PathBuf,
        base: PathBuf,
        wal_dir: PathBuf,
        running_data_dir: Option<PathBuf>,
    },
    Run {
        dest: PathBuf,
        enabled: Vec<String>,
    },
    Verify {
        dest: PathBuf,
    },
}

pub fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Command> {
    let argv: Vec<String> = args.into_iter().collect();
    let mut i = 1;
    let mut wal_dir = paths::env_or("SURMOUNT_BACKUP_WAL_DIR", DEFAULT_WAL_DIR);
    let mut local_copy = paths::env_or("SURMOUNT_BACKUP_LOCAL_COPY", DEFAULT_LOCAL_COPY);
    let mut running = std::env::var("SURMOUNT_BACKUP_RUNNING_DATA_DIR")
        .ok()
        .filter(|s| !s.is_empty());
    let mut target_time = None;
    let mut dest = None;
    let mut base = None;
    let mut enabled: Vec<String> = Vec::new();
    let mut positionals: Vec<String> = Vec::new();
    let mut cmd: Option<&str> = None;

    while i < argv.len() {
        let a = &argv[i];
        match a.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "--wal-dir" => {
                i += 1;
                wal_dir = paths::need(&argv, i, "--wal-dir")?;
                paths::refuse_option_shaped("--wal-dir", &wal_dir)?;
            }
            "--local-copy" => {
                i += 1;
                local_copy = paths::need(&argv, i, "--local-copy")?;
                paths::refuse_option_shaped("--local-copy", &local_copy)?;
            }
            "--running-data-dir" => {
                i += 1;
                let v = paths::need(&argv, i, "--running-data-dir")?;
                paths::refuse_option_shaped("--running-data-dir", &v)?;
                running = Some(v);
            }
            "--target-time" => {
                i += 1;
                let v = paths::need(&argv, i, "--target-time")?;
                paths::refuse_option_shaped("--target-time", &v)?;
                target_time = Some(v);
            }
            "--dest" => {
                i += 1;
                let v = paths::need(&argv, i, "--dest")?;
                paths::refuse_option_shaped("--dest", &v)?;
                dest = Some(v);
            }
            "--base" => {
                i += 1;
                let v = paths::need(&argv, i, "--base")?;
                paths::refuse_option_shaped("--base", &v)?;
                base = Some(v);
            }
            "--enabled" => {
                i += 1;
                let v = paths::need(&argv, i, "--enabled")?;
                paths::refuse_option_shaped("--enabled", &v)?;
                enabled.push(v);
            }
            "wal-archive" | "wal-restore" | "restore-pitr" | "run" | "verify" if cmd.is_none() => {
                cmd = Some(a.as_str());
            }
            s if s.starts_with('-') => {
                return Err(Error::usage(format!("unknown flag: {s}")));
            }
            s => positionals.push(s.to_string()),
        }
        i += 1;
    }

    match cmd {
        None => Err(Error::usage(
            "need command: wal-archive, wal-restore, restore-pitr, run, verify".into(),
        )),
        Some("wal-archive") => {
            if positionals.len() != 2 {
                return Err(Error::usage(
                    "wal-archive needs <path> <filename> (%p %f)".into(),
                ));
            }
            Ok(Command::WalArchive {
                src: PathBuf::from(&positionals[0]),
                filename: positionals[1].clone(),
                wal_dir: PathBuf::from(wal_dir),
                local_copy: PathBuf::from(local_copy),
            })
        }
        Some("wal-restore") => {
            if positionals.len() != 2 {
                return Err(Error::usage(
                    "wal-restore needs <filename> <path> (%f %p)".into(),
                ));
            }
            Ok(Command::WalRestore {
                filename: positionals[0].clone(),
                dest: PathBuf::from(&positionals[1]),
                wal_dir: PathBuf::from(wal_dir),
            })
        }
        Some("restore-pitr") => {
            let target_time = target_time
                .ok_or_else(|| Error::usage("restore-pitr needs --target-time".into()))?;
            let dest = dest.ok_or_else(|| Error::usage("restore-pitr needs --dest".into()))?;
            let base = base.ok_or_else(|| Error::usage("restore-pitr needs --base".into()))?;
            Ok(Command::RestorePitr {
                target_time,
                dest: PathBuf::from(dest),
                base: PathBuf::from(base),
                wal_dir: PathBuf::from(wal_dir),
                running_data_dir: running.map(PathBuf::from),
            })
        }
        Some("run") => {
            let dest = dest.unwrap_or_else(|| local_copy.clone());
            Ok(Command::Run {
                dest: PathBuf::from(dest),
                enabled,
            })
        }
        Some("verify") => {
            let dest = dest.ok_or_else(|| Error::usage("verify needs --dest".into()))?;
            Ok(Command::Verify {
                dest: PathBuf::from(dest),
            })
        }
        Some(other) => Err(Error::usage(format!("unknown command: {other}"))),
    }
}

pub fn run_command(cmd: Command) -> Result<()> {
    match cmd {
        Command::Help => {
            print!("{USAGE}");
            println!("archive_command={ARCHIVE_COMMAND}");
            Ok(())
        }
        Command::WalArchive {
            src,
            filename,
            wal_dir,
            local_copy,
        } => wal::wal_archive(&src, &filename, &wal_dir, &local_copy),
        Command::WalRestore {
            filename,
            dest,
            wal_dir,
        } => wal::wal_restore(&filename, &dest, &wal_dir),
        Command::RestorePitr {
            target_time,
            dest,
            base,
            wal_dir,
            running_data_dir,
        } => pitr::restore_pitr(
            &target_time,
            &dest,
            &base,
            &wal_dir,
            running_data_dir.as_deref(),
        ),
        Command::Run { dest, enabled } => {
            let refs: Vec<&str> = enabled.iter().map(String::as_str).collect();
            let enabled_refs: Vec<&str> = if refs.is_empty() {
                run::COVERAGE_STORES.to_vec()
            } else {
                refs
            };
            let id = run::backup_run(&dest, &enabled_refs)?;
            println!("backup_id={id}");
            Ok(())
        }
        Command::Verify { dest } => {
            if run::stored_contains_plaintext_canary(&dest)? {
                return Err(Error::fail(
                    "stored backup contains plaintext canary".into(),
                ));
            }
            Ok(())
        }
    }
}
