//! Fail-closed errors. Display never includes private key bytes.

use std::fmt;
use std::io;
use std::path::PathBuf;

/// sysexits.h `EX_CONFIG`.
pub const EX_CONFIG: i32 = 78;

/// Host-keys failures. Display must stay free of private key material.
#[derive(Debug)]
pub enum HostKeysError {
    Usage {
        detail: String,
    },
    Config {
        path: Option<PathBuf>,
        detail: String,
    },
    Forbidden {
        detail: String,
    },
    Io {
        path: Option<PathBuf>,
        detail: String,
    },
    Crypto {
        detail: String,
    },
    Entropy,
}

impl HostKeysError {
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::Usage { .. } => 2,
            Self::Config { .. } | Self::Forbidden { .. } => EX_CONFIG,
            Self::Io { .. } | Self::Crypto { .. } | Self::Entropy => 1,
        }
    }

    pub fn usage(detail: impl Into<String>) -> Self {
        Self::Usage {
            detail: detail.into(),
        }
    }

    pub fn config(path: Option<PathBuf>, detail: impl Into<String>) -> Self {
        Self::Config {
            path,
            detail: detail.into(),
        }
    }

    pub fn forbidden(detail: impl Into<String>) -> Self {
        Self::Forbidden {
            detail: detail.into(),
        }
    }

    pub fn io(path: Option<PathBuf>, detail: impl Into<String>) -> Self {
        Self::Io {
            path,
            detail: detail.into(),
        }
    }

    pub fn crypto(detail: impl Into<String>) -> Self {
        Self::Crypto {
            detail: detail.into(),
        }
    }
}

impl fmt::Display for HostKeysError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage { detail } => write!(f, "usage: {detail}"),
            Self::Config { path, detail } => match path {
                Some(p) => write!(f, "config at {}: {detail}", p.display()),
                None => write!(f, "config: {detail}"),
            },
            Self::Forbidden { detail } => write!(f, "forbidden: {detail}"),
            Self::Io { path, detail } => match path {
                Some(p) => write!(f, "io at {}: {detail}", p.display()),
                None => write!(f, "io: {detail}"),
            },
            Self::Crypto { detail } => write!(f, "crypto: {detail}"),
            Self::Entropy => f.write_str("getrandom entropy is unavailable"),
        }
    }
}

impl std::error::Error for HostKeysError {}

impl From<io::Error> for HostKeysError {
    fn from(err: io::Error) -> Self {
        Self::io(None, err.to_string())
    }
}
