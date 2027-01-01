//! Fail-closed errors for the PostgreSQL HA controller.

use std::fmt;
use std::io;
use std::path::PathBuf;
use std::process::ExitStatus;

/// sysexits.h EX_CONFIG. Missing cert/key paths and unsigned operator config.
pub const EX_CONFIG: u8 = 78;

/// HA controller, PostgreSQL 18 process, or dest-cluster error.
#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Config(String),
    Postgres {
        context: String,
        detail: String,
    },
    CommandFailed {
        program: String,
        status: ExitStatus,
        stderr: String,
    },
    Timeout(String),
    StaleEpoch {
        expected: u64,
        got: u64,
    },
    Fenced {
        node: String,
    },
    Unimplemented(&'static str),
    PythonOrPatroni(String),
    NotFound(String),
    Path(PathBuf, String),
}

impl Error {
    pub fn postgres(context: impl Into<String>, detail: impl Into<String>) -> Self {
        Self::Postgres {
            context: context.into(),
            detail: detail.into(),
        }
    }

    pub fn is_stale_epoch(&self) -> bool {
        matches!(self, Self::StaleEpoch { .. })
    }

    pub fn is_unimplemented(&self) -> bool {
        matches!(self, Self::Unimplemented(_))
    }

    /// True when a required cert, key, or config file is absent.
    pub fn is_missing_path(&self) -> bool {
        match self {
            Self::NotFound(_) => true,
            Self::Path(path, msg) => {
                let lower = msg.to_ascii_lowercase();
                lower.contains("missing")
                    || lower.contains("not found")
                    || lower.contains("no such file")
                    || !path.exists()
            }
            Self::Config(msg) => {
                let lower = msg.to_ascii_lowercase();
                lower.contains("missing") && (lower.contains("cert") || lower.contains("key"))
            }
            _ => false,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "io: {err}"),
            Self::Config(msg) => write!(f, "config: {msg}"),
            Self::Postgres { context, detail } => {
                write!(f, "postgres {context}: {detail}")
            }
            Self::CommandFailed {
                program,
                status,
                stderr,
            } => write!(f, "{program} failed ({status}): {stderr}"),
            Self::Timeout(msg) => write!(f, "timeout: {msg}"),
            Self::StaleEpoch { expected, got } => {
                write!(f, "stale epoch: writer={got} cluster={expected}")
            }
            Self::Fenced { node } => write!(f, "node {node} is fenced"),
            Self::Unimplemented(what) => write!(f, "unimplemented: {what}"),
            Self::PythonOrPatroni(msg) => write!(f, "python or patroni in closure: {msg}"),
            Self::NotFound(msg) => write!(f, "not found: {msg}"),
            Self::Path(path, msg) => write!(f, "{msg}: {}", path.display()),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<serde_json::Error> for Error {
    fn from(err: serde_json::Error) -> Self {
        Self::Config(err.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;
