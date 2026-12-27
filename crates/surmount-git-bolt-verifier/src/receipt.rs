use crate::carbonado::{BoltBlobIds, CarbonadoReceiptWriter, encode_cobj1_envelope, plan_blob_ids};
use crate::protocol::{
    CARBONADO_NAMESPACE, PG_SCHEMA, RECEIPT_KEY_FILE_ENV, VerifyReceipt, receipt_mac_key_from_bytes,
};
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

pub const GITBOLT_DDL: &str = r#"
CREATE SCHEMA IF NOT EXISTS gitbolt;
CREATE TABLE IF NOT EXISTS gitbolt.receipts (
  receipt_id TEXT PRIMARY KEY,
  rid TEXT NOT NULL,
  ref_name TEXT NOT NULL,
  git_oid TEXT NOT NULL,
  canonical_digest TEXT NOT NULL,
  ciphertext_blake3 TEXT NOT NULL,
  envelope BYTEA NOT NULL,
  epoch BIGINT NOT NULL,
  host TEXT NOT NULL,
  signature TEXT NOT NULL
);
"#;

pub const GITBOLT_INSERT: &str = r#"
INSERT INTO gitbolt.receipts (
  receipt_id, rid, ref_name, git_oid, canonical_digest, ciphertext_blake3,
  envelope, epoch, host, signature
) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
"#;

#[derive(Debug)]
pub enum PersistError {
    Io(io::Error),
    Postgres(String),
    PostgresUnavailable,
    Envelope(String),
    KeyFile(String),
}

impl From<io::Error> for PersistError {
    fn from(e: io::Error) -> Self {
        PersistError::Io(e)
    }
}

impl std::fmt::Display for PersistError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PersistError::Io(e) => write!(f, "persist io: {e}"),
            PersistError::Postgres(e) => write!(f, "persist postgres: {e}"),
            PersistError::PostgresUnavailable => {
                write!(f, "persist postgres unavailable (schema gitbolt)")
            }
            PersistError::Envelope(e) => write!(f, "persist envelope: {e}"),
            PersistError::KeyFile(e) => write!(f, "receipt key file: {e}"),
        }
    }
}

impl std::error::Error for PersistError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitboltReceiptRow {
    pub receipt_id: String,
    pub rid: String,
    pub ref_name: String,
    pub git_oid: String,
    pub canonical_digest: String,
    pub ciphertext_blake3: String,
    pub envelope: Vec<u8>,
    pub epoch: i64,
    pub host: String,
    pub signature: String,
    pub ids: BoltBlobIds,
}

/// Dual-host JSONL. Test helper and local read-index. Product persist is
/// `persist_receipt` (PostgreSQL schema gitbolt and Carbonado namespace gitbolt).
pub fn persist_receipt_both_hosts(
    host_a: &Path,
    host_b: &Path,
    receipt: &VerifyReceipt,
) -> io::Result<(PathBuf, PathBuf)> {
    fs::create_dir_all(host_a)?;
    fs::create_dir_all(host_b)?;
    let name = format!("{}.jsonl", receipt.receipt_id);
    let path_a = host_a.join(&name);
    let path_b = host_b.join(&name);
    let mut line = serde_json::to_string(receipt).map_err(io::Error::other)?;
    line.push('\n');
    atomic_write(&path_a, line.as_bytes())?;
    atomic_write(&path_b, line.as_bytes())?;
    Ok((path_a, path_b))
}

fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("jsonl.tmp");
    {
        let mut f = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

/// Read-only receipt load. Never creates, truncates, or writes.
pub fn read_receipt(path: &Path) -> io::Result<VerifyReceipt> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    let f = opts.open(path)?;
    let mut reader = BufReader::new(f);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    serde_json::from_str(line.trim_end()).map_err(io::Error::other)
}

/// Load the receipt MAC key from a host-local file. Missing or empty file
/// is fail closed. Production Config load does not read
/// `SURMOUNT_GIT_BOLT_RECEIPT_KEY`.
pub fn load_receipt_mac_key_from_file(path: &Path) -> Result<[u8; 32], PersistError> {
    let bytes =
        fs::read(path).map_err(|e| PersistError::KeyFile(format!("{}: {e}", path.display())))?;
    if bytes.is_empty() {
        return Err(PersistError::KeyFile(format!(
            "{} is empty",
            path.display()
        )));
    }
    Ok(receipt_mac_key_from_bytes(&bytes))
}

/// `SURMOUNT_GIT_BOLT_RECEIPT_KEY_FILE` must name an existing file.
pub fn load_receipt_mac_key_from_env() -> Result<[u8; 32], PersistError> {
    let path = std::env::var(RECEIPT_KEY_FILE_ENV)
        .map_err(|_| PersistError::KeyFile(format!("{RECEIPT_KEY_FILE_ENV} is unset")))?;
    if path.is_empty() {
        return Err(PersistError::KeyFile(format!(
            "{RECEIPT_KEY_FILE_ENV} is empty"
        )));
    }
    load_receipt_mac_key_from_file(Path::new(&path))
}

/// Encode SURMOUNT-COBJ1 envelope and distinct Git OID / canonical digest /
/// ciphertext BLAKE3. Does not talk to PostgreSQL.
pub fn persist_receipt_plan(
    receipt: &VerifyReceipt,
    git_oid: &str,
    canonical_digest: &str,
) -> Result<GitboltReceiptRow, PersistError> {
    if git_oid.is_empty() || canonical_digest.is_empty() {
        return Err(PersistError::Envelope(
            "git oid and canonical digest are required".into(),
        ));
    }
    let payload = serde_json::to_vec(receipt).map_err(|e| PersistError::Envelope(e.to_string()))?;
    let envelope = encode_cobj1_envelope(CARBONADO_NAMESPACE, git_oid, canonical_digest, &payload);
    let ids = plan_blob_ids(git_oid, canonical_digest, &envelope);
    if !ids.distinct() {
        return Err(PersistError::Envelope(
            "git oid, canonical digest, and ciphertext BLAKE3 must be distinct".into(),
        ));
    }
    Ok(GitboltReceiptRow {
        receipt_id: receipt.receipt_id.clone(),
        rid: receipt.rid.clone(),
        ref_name: receipt.ref_name.clone(),
        git_oid: git_oid.to_string(),
        canonical_digest: canonical_digest.to_string(),
        ciphertext_blake3: ids.ciphertext_blake3.clone(),
        envelope,
        epoch: i64::try_from(receipt.epoch).unwrap_or(i64::MAX),
        host: receipt.host.clone(),
        signature: receipt.signature.clone(),
        ids,
    })
}

/// PostgreSQL schema `gitbolt` writer. Dest postgres may be absent; tests
/// prove SQL and envelope without a live server.
#[derive(Debug, Clone)]
pub struct PostgresReceiptWriter {
    pub schema: String,
}

impl PostgresReceiptWriter {
    pub fn gitbolt() -> Self {
        Self {
            schema: PG_SCHEMA.to_string(),
        }
    }

    pub fn insert_sql(&self) -> &'static str {
        GITBOLT_INSERT
    }

    pub fn ddl_sql(&self) -> &'static str {
        GITBOLT_DDL
    }

    pub fn insert_blocking(&self, dsn: &str, row: &GitboltReceiptRow) -> Result<(), PersistError> {
        if self.schema != PG_SCHEMA {
            return Err(PersistError::Postgres("schema must be gitbolt".into()));
        }
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| PersistError::Postgres(e.to_string()))?;
        rt.block_on(insert_postgres(dsn, row))
    }
}

async fn insert_postgres(dsn: &str, row: &GitboltReceiptRow) -> Result<(), PersistError> {
    let (client, connection) = tokio_postgres::connect(dsn, tokio_postgres::NoTls)
        .await
        .map_err(|e| PersistError::Postgres(e.to_string()))?;
    tokio::spawn(async move {
        let _ = connection.await;
    });
    client
        .batch_execute(GITBOLT_DDL)
        .await
        .map_err(|e| PersistError::Postgres(e.to_string()))?;
    client
        .execute(
            GITBOLT_INSERT,
            &[
                &row.receipt_id,
                &row.rid,
                &row.ref_name,
                &row.git_oid,
                &row.canonical_digest,
                &row.ciphertext_blake3,
                &row.envelope,
                &row.epoch,
                &row.host,
                &row.signature,
            ],
        )
        .await
        .map_err(|e| PersistError::Postgres(e.to_string()))?;
    Ok(())
}

/// Product persist: Carbonado namespace `gitbolt` and PostgreSQL schema
/// `gitbolt`. JSONL is not this path.
pub fn persist_receipt(
    carbonado: &CarbonadoReceiptWriter,
    pg: &PostgresReceiptWriter,
    pg_dsn: Option<&str>,
    receipt: &VerifyReceipt,
    git_oid: &str,
    canonical_digest: &str,
) -> Result<GitboltReceiptRow, PersistError> {
    let row = persist_receipt_plan(receipt, git_oid, canonical_digest)?;
    carbonado
        .put(&row.ids, &row.envelope)
        .map_err(PersistError::Io)?;
    let dsn = pg_dsn.ok_or(PersistError::PostgresUnavailable)?;
    if dsn.is_empty() {
        return Err(PersistError::PostgresUnavailable);
    }
    pg.insert_blocking(dsn, &row)?;
    Ok(row)
}

/// Test helper. Product `handle_verify` must not call this. Carbonado
/// namespace `gitbolt` still writes. PostgreSQL is skipped only when dest
/// PG is absent.
pub fn persist_receipt_skip_pg_when_dest_absent(
    carbonado: &CarbonadoReceiptWriter,
    receipt: &VerifyReceipt,
    git_oid: &str,
    canonical_digest: &str,
) -> Result<GitboltReceiptRow, PersistError> {
    let row = persist_receipt_plan(receipt, git_oid, canonical_digest)?;
    carbonado
        .put(&row.ids, &row.envelope)
        .map_err(PersistError::Io)?;
    Ok(row)
}
