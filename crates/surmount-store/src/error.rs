//! Fail-closed store errors. Do not put DATABASE_URL or private keys in the text.

use std::fmt;
use std::io;
use std::path::PathBuf;

/// Store, pool, migration, or dest PostgreSQL 18 error.
#[derive(Debug)]
pub enum StoreError {
    Io(io::Error),
    Config(String),
    Postgres { context: String, detail: String },
    StaleEpoch { expected: u64, got: u64 },
    Fenced { node: String, writer: String },
    Migration { id: String, detail: String },
    PrivateKey(String),
    PythonOrPatroni(String),
    Timeout(String),
    NotFound(String),
    Path(PathBuf, String),
}

impl StoreError {
    pub fn postgres(context: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::Postgres {
            context: context.into(),
            detail: detail.into(),
        }
    }

    pub fn is_stale_epoch(&self) -> bool {
        matches!(self, Self::StaleEpoch { .. })
            || match self {
                Self::Postgres { detail, .. } => detail.contains("stale epoch"),
                _ => self.to_string().contains("stale epoch"),
            }
    }

    pub fn is_fenced(&self) -> bool {
        matches!(self, Self::Fenced { .. })
            || match self {
                Self::Postgres { detail, .. } => {
                    detail.contains("fenced:") || detail.contains("fenced ")
                }
                _ => self.to_string().contains("fenced:"),
            }
    }

    pub fn is_checksum_mismatch(&self) -> bool {
        match self {
            Self::Migration { detail, .. } => {
                detail.contains("checksum mismatch") || detail.contains("digest mismatch")
            }
            _ => false,
        }
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "io: {err}"),
            Self::Config(msg) => write!(f, "config: {msg}"),
            Self::Postgres { context, detail } => write!(f, "postgres {context}: {detail}"),
            Self::StaleEpoch { expected, got } => {
                write!(f, "stale epoch: writer={got} cluster={expected}")
            }
            Self::Fenced { node, writer } => {
                write!(f, "fenced: node={node} writer={writer}")
            }
            Self::Migration { id, detail } => write!(f, "migration {id}: {detail}"),
            Self::PrivateKey(msg) => write!(f, "private-key: {msg}"),
            Self::PythonOrPatroni(msg) => write!(f, "python or patroni in closure: {msg}"),
            Self::Timeout(msg) => write!(f, "timeout: {msg}"),
            Self::NotFound(msg) => write!(f, "not found: {msg}"),
            Self::Path(path, msg) => write!(f, "{msg}: {}", path.display()),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<io::Error> for StoreError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<tokio_postgres::Error> for StoreError {
    fn from(err: tokio_postgres::Error) -> Self {
        // tokio-postgres Display of Kind::Db is "db error". The RAISE text
        // lives on as_db_error() and, when that is empty, on source().
        classify_postgres(&postgres_sql_text(&err))
    }
}

fn postgres_sql_text(err: &tokio_postgres::Error) -> String {
    let mut chunks: Vec<String> = Vec::new();
    if let Some(db) = err.as_db_error() {
        chunks.push(db.message().to_string());
        if let Some(detail) = db.detail() {
            chunks.push(detail.to_string());
        }
        if let Some(hint) = db.hint() {
            chunks.push(hint.to_string());
        }
    }
    let mut cur: Option<&dyn std::error::Error> = Some(err);
    while let Some(e) = cur {
        let text = e.to_string();
        if !chunks.iter().any(|c| c == &text) {
            chunks.push(text);
        }
        cur = e.source();
    }
    chunks.join(": ")
}

fn classify_postgres(msg: &str) -> StoreError {
    if msg.contains("stale epoch") {
        let mut expected = 0u64;
        let mut got = 0u64;
        for part in msg.split_whitespace() {
            if let Some(v) = part.strip_prefix("cluster=") {
                expected = v
                    .trim_matches(|c| c == ',' || c == '"')
                    .parse()
                    .unwrap_or(0);
            }
            if let Some(v) = part.strip_prefix("writer=") {
                got = v
                    .trim_matches(|c| c == ',' || c == '"')
                    .parse()
                    .unwrap_or(0);
            }
        }
        return StoreError::StaleEpoch { expected, got };
    }
    if msg.contains("fenced:") {
        let mut node = String::new();
        let mut writer = String::new();
        for part in msg.split_whitespace() {
            if let Some(v) = part.strip_prefix("node=") {
                node = v.trim_matches(|c| c == ',' || c == '"').to_string();
            }
            if let Some(v) = part.strip_prefix("writer=") {
                writer = v.trim_matches(|c| c == ',' || c == '"').to_string();
            }
        }
        return StoreError::Fenced { node, writer };
    }
    StoreError::postgres("client", msg)
}

pub type Result<T> = std::result::Result<T, StoreError>;
