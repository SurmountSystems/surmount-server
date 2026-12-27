use std::env;
use std::path::PathBuf;

use crate::database_url::load_database_url;
use crate::error::{MigrateError, Result};
use crate::migrate::{MigrateRequest, migrate, verify};
use crate::tokens::{copy_rsa_key, init_host_token_key, publish_token_public_key, reuse_rsa_key};

const USAGE: &str = "\
surmount-vaultwarden-migrate: typed SQLite-to-PostgreSQL copy and per-host token keys

Usage:
  surmount-vaultwarden-migrate migrate --sqlite PATH [--database-url-file PATH]
  surmount-vaultwarden-migrate verify --sqlite PATH [--database-url-file PATH]
  surmount-vaultwarden-migrate init-host-token-key --data-dir PATH --host-id NAME
  surmount-vaultwarden-migrate publish-token-public-key --from PATH --keyring PATH
  surmount-vaultwarden-migrate copy-rsa-key --from PATH --to PATH
  surmount-vaultwarden-migrate reuse-rsa-key --from PATH --to PATH

DATABASE_URL comes from the environment or --database-url-file (a host secret).
Do not pass the credential on the command line. SQLite is not an enabled
production store. copy-rsa-key and reuse-rsa-key always fail closed.
This tool does not use pgloader.
";

pub fn run(args: impl IntoIterator<Item = String>) -> Result<()> {
    let args: Vec<String> = args.into_iter().collect();
    if args.is_empty() {
        return Err(MigrateError::usage(USAGE.trim_end().to_string()));
    }
    match args[0].as_str() {
        "-h" | "--help" | "help" => {
            println!("{}", USAGE.trim_end());
            Ok(())
        }
        "migrate" => cmd_migrate(&args[1..], false),
        "verify" => cmd_migrate(&args[1..], true),
        "init-host-token-key" => cmd_init_key(&args[1..]),
        "publish-token-public-key" => cmd_publish(&args[1..]),
        "copy-rsa-key" => cmd_copy_key(&args[1..], false),
        "reuse-rsa-key" => cmd_copy_key(&args[1..], true),
        other => Err(MigrateError::usage(format!(
            "unknown command {other}\n{}",
            USAGE.trim_end()
        ))),
    }
}

fn cmd_migrate(args: &[String], verify_only: bool) -> Result<()> {
    refuse_database_url_flag(args)?;
    let sqlite = required_path(args, "--sqlite")?;
    let url_file = optional_path(args, "--database-url-file")?;
    let database_url = load_database_url(url_file.as_deref())?;
    let req = MigrateRequest {
        sqlite_path: sqlite,
        database_url,
    };
    let report = if verify_only {
        verify(&req)?
    } else {
        migrate(&req)?
    };
    for table in &report.tables {
        println!(
            "{} rows={} digest={}",
            table.table, table.row_count, table.digest_hex
        );
    }
    Ok(())
}

fn cmd_init_key(args: &[String]) -> Result<()> {
    let data_dir = required_path(args, "--data-dir")?;
    let host_id = required_value(args, "--host-id")?;
    let key = init_host_token_key(&data_dir, &host_id)?;
    println!("host_id={} key_id={}", key.host_id, key.key_id);
    Ok(())
}

fn cmd_publish(args: &[String]) -> Result<()> {
    let from = required_path(args, "--from")?;
    let keyring = required_path(args, "--keyring")?;
    publish_token_public_key(&from, &keyring)?;
    Ok(())
}

fn cmd_copy_key(args: &[String], reuse: bool) -> Result<()> {
    let from = required_path(args, "--from")?;
    let to = required_path(args, "--to")?;
    if reuse {
        reuse_rsa_key(&from, &to)
    } else {
        copy_rsa_key(&from, &to)
    }
}

fn refuse_database_url_flag(args: &[String]) -> Result<()> {
    if args
        .iter()
        .any(|a| a == "--database-url" || a.starts_with("--database-url="))
    {
        return Err(MigrateError::fail(
            "refusing --database-url on the command line (credential leak). Use DATABASE_URL or --database-url-file.",
        ));
    }
    Ok(())
}

fn required_path(args: &[String], flag: &str) -> Result<PathBuf> {
    Ok(PathBuf::from(required_value(args, flag)?))
}

fn optional_path(args: &[String], flag: &str) -> Result<Option<PathBuf>> {
    match optional_value(args, flag)? {
        Some(v) => Ok(Some(PathBuf::from(v))),
        None => Ok(None),
    }
}

fn required_value(args: &[String], flag: &str) -> Result<String> {
    optional_value(args, flag)?.ok_or_else(|| MigrateError::usage(format!("missing {flag}")))
}

fn optional_value(args: &[String], flag: &str) -> Result<Option<String>> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == flag {
            let v = args
                .get(i + 1)
                .ok_or_else(|| MigrateError::usage(format!("{flag} requires a value")))?;
            return Ok(Some(v.clone()));
        }
        if let Some(rest) = args[i].strip_prefix(&format!("{flag}=")) {
            return Ok(Some(rest.to_string()));
        }
        i += 1;
    }
    Ok(None)
}

#[allow(dead_code)]
pub fn main_from_env() -> Result<()> {
    run(env::args().skip(1))
}
