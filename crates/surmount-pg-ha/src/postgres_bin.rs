//! Locate a real PostgreSQL 18 tool directory. Dest tests refuse mocks.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{Error, Result};

/// Directory that contains `postgres`, `initdb`, `pg_ctl`, `pg_basebackup`,
/// `pg_rewind`, and `psql` from PostgreSQL 18.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PostgresBin {
    pub bindir: PathBuf,
    pub version: String,
}

impl PostgresBin {
    /// Fail closed unless the tools are PostgreSQL 18.
    pub fn discover() -> Result<Self> {
        let mut candidates: Vec<PathBuf> = Vec::new();
        if let Ok(dir) = std::env::var("POSTGRES_BINDIR") {
            candidates.push(PathBuf::from(dir));
        }
        if let Ok(dir) = std::env::var("SURMOUNT_PG_BINDIR") {
            candidates.push(PathBuf::from(dir));
        }
        candidates.push(PathBuf::from("/tmp/surmount-2-gc-roots/postgresql-18/bin"));
        if let Ok(path) = std::env::var("PATH") {
            for entry in path.split(':') {
                if !entry.is_empty() {
                    candidates.push(PathBuf::from(entry));
                }
            }
        }
        let mut last =
            Error::NotFound("PostgreSQL 18 bindir not found (set POSTGRES_BINDIR)".to_string());
        for dir in candidates {
            match Self::from_bindir(&dir) {
                Ok(found) => return Ok(found),
                Err(err) => last = err,
            }
        }
        Err(last)
    }

    pub fn from_bindir(bindir: &Path) -> Result<Self> {
        let postgres = bindir.join("postgres");
        if !postgres.is_file() {
            return Err(Error::NotFound(format!(
                "no postgres in {}",
                bindir.display()
            )));
        }
        for tool in [
            "initdb",
            "pg_ctl",
            "pg_basebackup",
            "pg_rewind",
            "psql",
            "pg_isready",
        ] {
            let path = bindir.join(tool);
            if !path.is_file() {
                return Err(Error::NotFound(format!(
                    "no {tool} in {}",
                    bindir.display()
                )));
            }
        }
        let output = Command::new(&postgres)
            .arg("--version")
            .output()
            .map_err(|err| Error::Path(postgres.clone(), format!("postgres --version: {err}")))?;
        if !output.status.success() {
            return Err(Error::CommandFailed {
                program: postgres.display().to_string(),
                status: output.status,
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            });
        }
        let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !is_postgres_18(&version) {
            return Err(Error::Postgres {
                context: "version".to_string(),
                detail: format!("need PostgreSQL 18, got {version}"),
            });
        }
        Ok(Self {
            bindir: bindir.to_path_buf(),
            version,
        })
    }

    pub fn tool(&self, name: &str) -> PathBuf {
        self.bindir.join(name)
    }
}

fn is_postgres_18(version: &str) -> bool {
    // "postgres (PostgreSQL) 18.7"
    let Some(after) = version.split("PostgreSQL)").nth(1) else {
        return version.split_whitespace().any(|tok| tok.starts_with("18."));
    };
    let token = after.trim().split_whitespace().next().unwrap_or("");
    token == "18" || token.starts_with("18.")
}

#[cfg(test)]
mod tests {
    use super::is_postgres_18;

    #[test]
    fn accepts_postgres_18_7_banner() {
        assert!(is_postgres_18("postgres (PostgreSQL) 18.7"));
    }

    #[test]
    fn rejects_postgres_16() {
        assert!(!is_postgres_18("postgres (PostgreSQL) 16.10"));
    }
}
