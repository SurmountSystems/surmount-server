use std::fmt;
use std::io;

pub type Result<T> = std::result::Result<T, MigrateError>;

#[derive(Debug)]
pub struct MigrateError {
    pub message: String,
    pub exit_code: i32,
}

impl MigrateError {
    pub fn fail(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            exit_code: 1,
        }
    }

    pub fn usage(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            exit_code: 2,
        }
    }
}

impl fmt::Display for MigrateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for MigrateError {}

impl From<io::Error> for MigrateError {
    fn from(e: io::Error) -> Self {
        Self::fail(e.to_string())
    }
}

impl From<rusqlite::Error> for MigrateError {
    fn from(e: rusqlite::Error) -> Self {
        Self::fail(format!("sqlite: {e}"))
    }
}

impl From<postgres::Error> for MigrateError {
    fn from(e: postgres::Error) -> Self {
        Self::fail(format!("postgres: {e}"))
    }
}

impl From<rsa::Error> for MigrateError {
    fn from(e: rsa::Error) -> Self {
        Self::fail(format!("rsa: {e}"))
    }
}

impl From<rsa::pkcs8::Error> for MigrateError {
    fn from(e: rsa::pkcs8::Error) -> Self {
        Self::fail(format!("rsa pem: {e}"))
    }
}

impl From<rsa::pkcs8::spki::Error> for MigrateError {
    fn from(e: rsa::pkcs8::spki::Error) -> Self {
        Self::fail(format!("rsa public pem: {e}"))
    }
}

impl From<serde_json::Error> for MigrateError {
    fn from(e: serde_json::Error) -> Self {
        Self::fail(format!("json: {e}"))
    }
}

impl From<base64::DecodeError> for MigrateError {
    fn from(e: base64::DecodeError) -> Self {
        Self::fail(format!("base64: {e}"))
    }
}
