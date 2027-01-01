//! Fail-closed errors. Never include private key bytes in Display.

use std::fmt;
use std::io;
use std::path::PathBuf;

/// sysexits.h `EX_CONFIG`.
pub const EX_CONFIG: i32 = 78;

/// Host-identity failures. Display must stay free of private key material.
#[derive(Debug)]
pub enum IdentityError {
    ConfigMissing {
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
}

impl IdentityError {
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::ConfigMissing { .. } | Self::Forbidden { .. } => EX_CONFIG,
            Self::Io { .. } | Self::Crypto { .. } => 1,
        }
    }

    pub fn forbidden(detail: impl Into<String>) -> Self {
        Self::Forbidden {
            detail: detail.into(),
        }
    }
}

impl fmt::Display for IdentityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ConfigMissing { path, detail } => match path {
                Some(p) => write!(f, "config missing at {}: {detail}", p.display()),
                None => write!(f, "config missing: {detail}"),
            },
            Self::Forbidden { detail } => write!(f, "forbidden: {detail}"),
            Self::Io { path, detail } => match path {
                Some(p) => write!(f, "io error at {}: {detail}", p.display()),
                None => write!(f, "io error: {detail}"),
            },
            Self::Crypto { detail } => write!(f, "crypto: {detail}"),
        }
    }
}

impl std::error::Error for IdentityError {}

impl From<io::Error> for IdentityError {
    fn from(err: io::Error) -> Self {
        Self::Io {
            path: None,
            detail: err.to_string(),
        }
    }
}
