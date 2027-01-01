//! Fail-closed errors for surmount-backup.

use std::fmt;
use std::io;
use std::path::PathBuf;

#[derive(Debug)]
pub struct Error {
    pub message: String,
    pub exit_code: i32,
}

impl Error {
    pub fn fail(message: String) -> Self {
        Self {
            message,
            exit_code: 1,
        }
    }

    pub fn usage(message: String) -> Self {
        Self {
            message,
            exit_code: 2,
        }
    }

    pub fn io(path: PathBuf, err: io::Error) -> Self {
        Self::fail(format!("{}: {err}", path.display()))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(err: io::Error) -> Self {
        Self::fail(err.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;
