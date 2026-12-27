//! `X-Grok-Oss-Signature: t=<unix seconds>,v1=<lowercase hex HMAC-SHA256>`
//! over `"<t>.<raw body>"` (RFC 2104 HMAC, RFC 4231 SHA-256 vectors).
//! The key is the per-route secret when present, else the shared
//! webhook-key file contents with trailing whitespace trimmed. Key bytes
//! never reach Debug output or logs.

use std::fmt;
use std::fmt::Write as _;

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

pub const SIGNATURE_HEADER: &str = "X-Grok-Oss-Signature";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyError {
    Empty,
}

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KeyError::Empty => {
                f.write_str("signing key is empty after trimming trailing whitespace")
            }
        }
    }
}

impl std::error::Error for KeyError {}

/// Shared webhook signing key.
#[derive(Clone)]
pub struct SigningKey(Vec<u8>);

impl SigningKey {
    /// Key file contents with trailing whitespace trimmed. Leading bytes are kept.
    pub fn from_file_contents(raw: &[u8]) -> Result<Self, KeyError> {
        let trimmed = raw.trim_ascii_end();
        if trimmed.is_empty() {
            return Err(KeyError::Empty);
        }
        Ok(Self(trimmed.to_vec()))
    }

    pub(crate) fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// Per-route secret, trailing whitespace trimmed. Same 32 through 4096
    /// byte floor as rotated keys (`MIN_ROTATED_KEY_BYTES` /
    /// `MAX_KEY_FILE_BYTES`); callers validate first. HMAC is unchanged.
    pub(crate) fn from_secret_bytes(bytes: &[u8]) -> Self {
        Self(bytes.trim_ascii_end().to_vec())
    }

    fn mac(&self) -> HmacSha256 {
        HmacSha256::new_from_slice(&self.0).expect("HMAC-SHA256 accepts keys of any length")
    }

    /// Lowercase hex HMAC-SHA256 of `"<unix_seconds>.<body>"`.
    pub fn tag(&self, unix_seconds: u64, body: &[u8]) -> String {
        let mut mac = self.mac();
        mac.update(unix_seconds.to_string().as_bytes());
        mac.update(b".");
        mac.update(body);
        to_lower_hex(mac.finalize().into_bytes().as_slice())
    }
}

impl fmt::Debug for SigningKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SigningKey(<redacted>)")
    }
}

/// Plain HMAC-SHA256 as lowercase hex (RFC 4231 vectors).
pub fn hmac_sha256_hex(key: &[u8], message: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC-SHA256 accepts keys of any length");
    mac.update(message);
    to_lower_hex(mac.finalize().into_bytes().as_slice())
}

/// The full header value: `t=<unix_seconds>,v1=<hex>`.
pub fn signature_header(key: &SigningKey, unix_seconds: u64, body: &[u8]) -> String {
    format!("t={unix_seconds},v1={}", key.tag(unix_seconds, body))
}

/// Receiver-side check (used by the mock receiver in tests): parse
/// `t` and `v1`, refuse a `t` outside `tolerance_secs` of `now_unix`, and
/// compare the MAC in constant time.
pub fn verify_signature_header(
    key: &SigningKey,
    header: &str,
    body: &[u8],
    now_unix: u64,
    tolerance_secs: u64,
) -> bool {
    let mut t = None;
    let mut v1 = None;
    for part in header.split(',') {
        if let Some(value) = part.strip_prefix("t=") {
            t = value.parse::<u64>().ok();
        } else if let Some(value) = part.strip_prefix("v1=") {
            v1 = decode_lower_hex(value);
        }
    }
    let (Some(t), Some(v1)) = (t, v1) else {
        return false;
    };
    if t.abs_diff(now_unix) > tolerance_secs {
        return false;
    }
    let mut mac = key.mac();
    mac.update(t.to_string().as_bytes());
    mac.update(b".");
    mac.update(body);
    mac.verify_slice(&v1).is_ok()
}

pub fn to_lower_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn lower_hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

fn decode_lower_hex(text: &str) -> Option<Vec<u8>> {
    if text.is_empty() || !text.len().is_multiple_of(2) {
        return None;
    }
    let (pairs, _) = text.as_bytes().as_chunks::<2>();
    pairs
        .iter()
        .map(|&[hi, lo]| Some((lower_hex_value(hi)? << 4) | lower_hex_value(lo)?))
        .collect()
}
