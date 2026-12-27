//! Migration runner. IDs are `<service>/<four-digit-number>_<name>.sql`.
//! Checksums live in `ha.schema_migrations`. Advisory lock serializes apply.

use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use tokio_postgres::Client;

use crate::error::{Result, StoreError};
use crate::pool::PgPool;

/// Advisory lock key (same stable int as surmount-pg-ha).
pub const MIGRATION_LOCK_KEY: i64 = 0x5355_524D_5047;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Migration {
    pub id: String,
    pub checksum: String,
    pub sql: String,
    pub path: PathBuf,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

pub fn collect_migrations(dirs: &[PathBuf]) -> Result<Vec<Migration>> {
    let mut found = Vec::new();
    for dir in dirs {
        collect_dir(dir, dir, &mut found)?;
    }
    found.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(found)
}

fn collect_dir(root: &Path, dir: &Path, out: &mut Vec<Migration>) -> Result<()> {
    let entries = fs::read_dir(dir)
        .map_err(|err| StoreError::Path(dir.to_path_buf(), format!("read_dir: {err}")))?;
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_dir(root, &path, out)?;
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) != Some("sql") {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let id = migration_id(root, &path)?;
        let sql = fs::read_to_string(&path)
            .map_err(|err| StoreError::Path(path.clone(), format!("read: {err}")))?;
        let checksum = sha256_hex(sql.as_bytes());
        let _ = rel;
        out.push(Migration {
            id,
            checksum,
            sql,
            path,
        });
    }
    Ok(())
}

fn migration_id(root: &Path, path: &Path) -> Result<String> {
    let parent = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .ok_or_else(|| StoreError::Migration {
            id: path.display().to_string(),
            detail: "missing service directory".to_string(),
        })?;
    let file = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| StoreError::Migration {
            id: path.display().to_string(),
            detail: "missing file name".to_string(),
        })?;
    if !is_migration_file(parent, file) {
        return Err(StoreError::Migration {
            id: format!("{parent}/{file}"),
            detail: "id must be <service>/<four-digit-number>_<name>.sql".to_string(),
        });
    }
    let _ = root;
    Ok(format!("{parent}/{file}"))
}

fn is_migration_file(service: &str, file: &str) -> bool {
    if service.is_empty()
        || !service
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return false;
    }
    let Some(stem) = file.strip_suffix(".sql") else {
        return false;
    };
    let Some((num, name)) = stem.split_once('_') else {
        return false;
    };
    num.len() == 4
        && num.chars().all(|c| c.is_ascii_digit())
        && !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Apply SQL files under an advisory lock. Checksum mismatch aborts and
/// leaves already-applied rows intact.
pub fn apply_migrations(pool: &PgPool, dirs: &[PathBuf]) -> Result<Vec<Migration>> {
    if dirs.is_empty() {
        return Ok(Vec::new());
    }
    let migrations = collect_migrations(dirs)?;
    pool.block_on(async {
        let mut client = pool.lock_client().await;
        apply_on_client(&mut client, &migrations).await
    })?;
    Ok(migrations)
}

async fn apply_on_client(client: &mut Client, migrations: &[Migration]) -> Result<()> {
    client
        .execute("SELECT pg_advisory_lock($1)", &[&MIGRATION_LOCK_KEY])
        .await?;
    let result = apply_locked(client, migrations).await;
    let _ = client
        .execute("SELECT pg_advisory_unlock($1)", &[&MIGRATION_LOCK_KEY])
        .await;
    result
}

async fn apply_locked(client: &Client, migrations: &[Migration]) -> Result<()> {
    for mig in migrations {
        let existing = client
            .query_opt(
                "SELECT checksum FROM ha.schema_migrations WHERE id = $1",
                &[&mig.id],
            )
            .await;
        match existing {
            Ok(Some(row)) => {
                let checksum: String = row.get(0);
                if checksum != mig.checksum {
                    return Err(StoreError::Migration {
                        id: mig.id.clone(),
                        detail: format!(
                            "checksum mismatch: recorded={checksum} file={} (source left intact)",
                            mig.checksum
                        ),
                    });
                }
            }
            Ok(None) => {
                client
                    .batch_execute(&mig.sql)
                    .await
                    .map_err(|err| StoreError::Migration {
                        id: mig.id.clone(),
                        detail: err.to_string(),
                    })?;
                client
                    .execute(
                        "INSERT INTO ha.schema_migrations (id, checksum) VALUES ($1, $2)",
                        &[&mig.id, &mig.checksum],
                    )
                    .await?;
            }
            Err(err) => {
                if mig.id.ends_with("0001_init.sql") {
                    client
                        .batch_execute(&mig.sql)
                        .await
                        .map_err(|e| StoreError::Migration {
                            id: mig.id.clone(),
                            detail: e.to_string(),
                        })?;
                    client
                        .execute(
                            "INSERT INTO ha.schema_migrations (id, checksum) VALUES ($1, $2)
                             ON CONFLICT (id) DO NOTHING",
                            &[&mig.id, &mig.checksum],
                        )
                        .await?;
                } else {
                    return Err(StoreError::from(err));
                }
            }
        }
    }
    let count: i64 = client
        .query_one("SELECT count(*) FROM ha.schema_migrations", &[])
        .await?
        .get(0);
    if count < migrations.len() as i64 {
        return Err(StoreError::Migration {
            id: "*".to_string(),
            detail: format!("count mismatch: applied={count} files={}", migrations.len()),
        });
    }
    Ok(())
}

pub fn crate_migrations_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("migrations")
}

pub fn apply_crate_migrations(pool: &PgPool) -> Result<Vec<Migration>> {
    apply_migrations(pool, &[crate_migrations_dir()])
}

pub fn verify_counts_and_digests(pool: &PgPool, dirs: &[PathBuf]) -> Result<()> {
    let migrations = collect_migrations(dirs)?;
    pool.block_on(async {
        let client = pool.lock_client().await;
        for mig in &migrations {
            let row = client
                .query_opt(
                    "SELECT checksum FROM ha.schema_migrations WHERE id = $1",
                    &[&mig.id],
                )
                .await?;
            let Some(row) = row else {
                return Err(StoreError::Migration {
                    id: mig.id.clone(),
                    detail: "missing applied row".to_string(),
                });
            };
            let checksum: String = row.get(0);
            if checksum != mig.checksum {
                return Err(StoreError::Migration {
                    id: mig.id.clone(),
                    detail: format!("digest mismatch: recorded={checksum} file={}", mig.checksum),
                });
            }
        }
        Ok(())
    })
}
