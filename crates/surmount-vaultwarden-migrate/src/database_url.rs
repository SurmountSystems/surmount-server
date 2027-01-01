use std::env;
use std::fs;
use std::path::Path;

use crate::error::{MigrateError, Result};

/// Load DATABASE_URL from a host secret file or the process environment.
/// Never logs the value. Never accepts a path under /nix/store.
pub fn load_database_url(file: Option<&Path>) -> Result<String> {
    let url = if let Some(path) = file {
        reject_nix_store_secret_path(path)?;
        let body = fs::read_to_string(path).map_err(|e| {
            MigrateError::fail(format!(
                "reading --database-url-file {}: {e}",
                path.display()
            ))
        })?;
        parse_database_url_file(&body)?
    } else {
        match env::var("DATABASE_URL") {
            Ok(v) if !v.trim().is_empty() => v.trim().to_string(),
            _ => {
                return Err(MigrateError::usage(
                    "DATABASE_URL is missing. Set the environment or pass --database-url-file. Do not pass the credential on the command line.",
                ));
            }
        }
    };
    assert_postgres_runtime_url(&url)?;
    Ok(url)
}

fn parse_database_url_file(body: &str) -> Result<String> {
    for raw in body.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("DATABASE_URL=") {
            let rest = rest.trim().trim_matches('"').trim();
            if rest.is_empty() {
                return Err(MigrateError::fail(
                    "DATABASE_URL= in the secret file is empty",
                ));
            }
            return Ok(rest.to_string());
        }
        if line.contains("://") {
            return Ok(line.to_string());
        }
    }
    Err(MigrateError::fail(
        "secret file has no DATABASE_URL= line and no postgres URL",
    ))
}

/// Enabled production store is PostgreSQL. SQLite URLs fail closed.
pub fn assert_postgres_runtime_url(url: &str) -> Result<()> {
    let trimmed = url.trim();
    let scheme = trimmed.split(':').next().unwrap_or("").to_ascii_lowercase();
    if scheme == "sqlite" || scheme == "file" || trimmed.starts_with("sqlite:") {
        return Err(MigrateError::fail(
            "SQLite is not an enabled production store. DATABASE_URL must be PostgreSQL.",
        ));
    }
    if scheme != "postgres" && scheme != "postgresql" {
        return Err(MigrateError::fail(
            "DATABASE_URL must be a postgres:// or postgresql:// runtime URL, never a Nix store path and never SQLite.",
        ));
    }
    if trimmed.contains("/nix/store/") {
        return Err(MigrateError::fail(
            "DATABASE_URL must not come from a Nix store path",
        ));
    }
    Ok(())
}

/// Host secret files live on the machine. A Nix store path is world-readable.
pub fn reject_nix_store_secret_path(path: &Path) -> Result<()> {
    let s = path.to_string_lossy();
    if s.starts_with("/nix/store/") || s.contains("/nix/store/") {
        return Err(MigrateError::fail(
            "refusing a DATABASE_URL file under /nix/store; use a host secret path",
        ));
    }
    Ok(())
}
