use crate::protocol::{
    PROTOCOL_VERSION, VERIFY_SOCKET_PATH, VerifyFailure, VerifyReceipt, VerifyRequest,
    receipt_signature_ok,
};
use serde_json::Value;
use std::io::{self, BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const VERIFY_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub enum VerifyError {
    SocketMissing { path: PathBuf },
    ConnectFailed { path: PathBuf, source: io::Error },
    Timeout,
    NotOk { error: String },
    ReceiptMismatch,
    InvalidJson(serde_json::Error),
    Io(io::Error),
    Signature,
    Protocol,
}

impl From<io::Error> for VerifyError {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::TimedOut || e.kind() == io::ErrorKind::WouldBlock {
            VerifyError::Timeout
        } else {
            VerifyError::Io(e)
        }
    }
}

impl From<serde_json::Error> for VerifyError {
    fn from(e: serde_json::Error) -> Self {
        VerifyError::InvalidJson(e)
    }
}

impl std::fmt::Display for VerifyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VerifyError::SocketMissing { path } => {
                write!(f, "verify socket missing: {}", path.display())
            }
            VerifyError::ConnectFailed { path, source } => {
                write!(
                    f,
                    "verify socket connect failed ({}): {source}",
                    path.display()
                )
            }
            VerifyError::Timeout => write!(f, "verify socket timeout"),
            VerifyError::NotOk { error } => write!(f, "verify ok=false: {error}"),
            VerifyError::ReceiptMismatch => {
                write!(f, "verify receipt fields do not match request")
            }
            VerifyError::InvalidJson(e) => write!(f, "verify json: {e}"),
            VerifyError::Io(e) => write!(f, "verify io: {e}"),
            VerifyError::Signature => write!(f, "verify receipt signature"),
            VerifyError::Protocol => write!(f, "verify protocol version"),
        }
    }
}

impl std::error::Error for VerifyError {}

/// Fail-closed: any error, `ok` false, mismatch, or bad signature is not verified.
pub fn is_verified(result: &Result<VerifyReceipt, VerifyError>, req: &VerifyRequest) -> bool {
    match result {
        Ok(receipt) => receipt.matches_request(req),
        Err(_) => false,
    }
}

pub fn verify(req: &VerifyRequest) -> Result<VerifyReceipt, VerifyError> {
    verify_at(Path::new(VERIFY_SOCKET_PATH), req, None)
}

pub fn verify_at(
    socket: &Path,
    req: &VerifyRequest,
    mac_key: Option<&[u8; 32]>,
) -> Result<VerifyReceipt, VerifyError> {
    verify_at_with_timeout(socket, req, VERIFY_TIMEOUT, mac_key)
}

pub fn verify_at_with_timeout(
    socket: &Path,
    req: &VerifyRequest,
    timeout: Duration,
    mac_key: Option<&[u8; 32]>,
) -> Result<VerifyReceipt, VerifyError> {
    if !req.is_protocol_ok() {
        return Err(VerifyError::Protocol);
    }
    if !socket.exists() {
        return Err(VerifyError::SocketMissing {
            path: socket.to_path_buf(),
        });
    }
    let stream = UnixStream::connect(socket).map_err(|source| VerifyError::ConnectFailed {
        path: socket.to_path_buf(),
        source,
    })?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    let mut stream = stream;
    stream.write_all(req.to_json_line()?.as_bytes())?;
    stream.flush()?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let n = reader.read_line(&mut line)?;
    if n == 0 {
        return Err(VerifyError::ReceiptMismatch);
    }
    let trimmed = line.trim_end();
    let value: Value = serde_json::from_str(trimmed)?;
    let version = value.get("version").and_then(Value::as_u64);
    if version != Some(u64::from(PROTOCOL_VERSION)) {
        return Err(VerifyError::Protocol);
    }
    let ok = value.get("ok").and_then(Value::as_bool).unwrap_or(false);
    if !ok {
        let failure: VerifyFailure =
            serde_json::from_value(value).unwrap_or_else(|_| VerifyFailure::new("ok false"));
        return Err(VerifyError::NotOk {
            error: failure.error,
        });
    }
    let receipt: VerifyReceipt = serde_json::from_value(value)?;
    if !receipt.matches_request(req) {
        return Err(VerifyError::ReceiptMismatch);
    }
    if let Some(key) = mac_key {
        if !receipt_signature_ok(&receipt, key) {
            return Err(VerifyError::Signature);
        }
    }
    Ok(receipt)
}
