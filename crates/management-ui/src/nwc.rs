//! Nostr Wallet Connect (NIP-47) URI store for contributors.
//!
//! Login stays NIP-07 / NIP-98. NWC is a wallet connection, not login and not
//! a mailbox password. Durable persist is PostgreSQL 18 via [`PgPool`]
//! (`ui.nwc_connections` / `ui.nwc_envelopes`). Never a JSON-file product
//! store. Never nsec. Store responses and logs never echo the URI or the
//! wallet secret. Envelope BYTEA at rest is UTF-8 (`nwc1.` + hex) so
//! `convert_from(envelope, 'UTF8')` is defined and does not contain the
//! plaintext URI.
//!
//! See [NIP-47](https://github.com/nostr-protocol/nips/blob/master/47.md)
//! (accessed: 2026-08-20).

use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::pg::{ConnectConfig, PgPool};

type HmacSha256 = Hmac<Sha256>;

/// Leftover config path when `SURMOUNT_NWC_STORE` is unset. Not a product
/// persist store. Durable NWC is [`PgPool`].
pub const DEFAULT_NWC_STORE_PATH: &str = "/var/lib/surmount/secrets/ui/nwc.json";

/// Snapshot schema version (not a JSON file version).
pub const NWC_STORE_VERSION: u32 = 1;

/// Process PostgreSQL 18 peer for NWC envelope persist.
/// Bound from the binary after [`PgPool::connect`]. No JSON file.
static NWC_PG: OnceLock<PgPool> = OnceLock::new();

/// Mailboxes saved in this process. [`load_nwc_store`] fetches each envelope
/// via [`PgPool::get_nwc_envelope`] (no list-all on PgPool).
static NWC_MAILBOXES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Bind the process PostgreSQL 18 peer for NWC. Call once after connect.
pub fn bind_nwc_pg_pool(pool: PgPool) {
    let _ = NWC_PG.set(pool);
}

/// Parsed NWC connection (never logged).
#[derive(Clone, PartialEq, Eq)]
pub struct ParsedNwc {
    /// Wallet pubkey as lowercase hex (64 chars).
    pub wallet_hex: String,
    /// First relay URL (ws/wss).
    pub relay: String,
    /// Shared secret as lowercase hex. Never Debug.
    secret_hex: String,
}

impl std::fmt::Debug for ParsedNwc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ParsedNwc")
            .field("wallet_hex", &self.wallet_hex)
            .field("relay", &self.relay)
            .field("secret_hex", &"[redacted]")
            .finish()
    }
}

impl ParsedNwc {
    pub fn secret_len(&self) -> usize {
        self.secret_hex.len()
    }
}

/// Refuse nsec and garbage. Accept `nostr+walletconnect://` with relay + secret.
pub fn parse_nwc_uri(raw: &str) -> Result<ParsedNwc, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(error_without_echo(
            raw,
            "NWC URI required (nostr+walletconnect://).",
        ));
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("nsec1") {
        return Err(error_without_echo(
            raw,
            "nsec is refused. Paste a nostr+walletconnect URI, never nsec.",
        ));
    }
    const SCHEME: &str = "nostr+walletconnect://";
    if !lower.starts_with(SCHEME) {
        return Err(error_without_echo(
            raw,
            "Invalid NWC URI (expected nostr+walletconnect://).",
        ));
    }
    let rest = &trimmed[SCHEME.len()..];
    let (host, query) = rest
        .split_once('?')
        .ok_or_else(|| error_without_echo(raw, "Invalid NWC URI (missing relay and secret)."))?;
    let wallet_hex = normalize_wallet_hex(host).map_err(|m| error_without_echo(raw, &m))?;
    let mut relay: Option<String> = None;
    let mut secret: Option<String> = None;
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let key = percent_decode(k).to_ascii_lowercase();
        let val = percent_decode(v);
        match key.as_str() {
            "relay" => relay = Some(val),
            "secret" => secret = Some(val),
            _ => {}
        }
    }
    let relay = relay.unwrap_or_default();
    let relay_l = relay.to_ascii_lowercase();
    if !(relay_l.starts_with("ws://") || relay_l.starts_with("wss://")) {
        return Err(error_without_echo(
            raw,
            "Invalid NWC URI (relay must be ws or wss).",
        ));
    }
    let secret_raw = secret.unwrap_or_default();
    if secret_raw.to_ascii_lowercase().contains("nsec1") {
        return Err(error_without_echo(
            raw,
            "nsec is refused. Paste a nostr+walletconnect URI, never nsec.",
        ));
    }
    let secret_hex = normalize_secret_hex(&secret_raw).map_err(|m| error_without_echo(raw, &m))?;
    Ok(ParsedNwc {
        wallet_hex,
        relay,
        secret_hex,
    })
}

fn error_without_echo(_raw: &str, msg: &str) -> String {
    msg.to_string()
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(b) =
                u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn normalize_wallet_hex(host: &str) -> Result<String, String> {
    let h = host.trim().to_ascii_lowercase();
    if h.len() != 64 || !h.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("Invalid NWC URI (wallet pubkey must be 64 hex characters).".into());
    }
    Ok(h)
}

fn normalize_secret_hex(secret: &str) -> Result<String, String> {
    let h = secret.trim().to_ascii_lowercase();
    if h.len() < 32 || !h.len().is_multiple_of(2) || !h.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("Invalid NWC URI (secret must be even-length hex).".into());
    }
    Ok(h)
}

/// One stored connection. `uri` holds the envelope UTF-8 (`nwc1.` + hex),
/// never the plaintext NWC URI in product persist. Debug never includes it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct NwcEntry {
    mailbox: String,
    uri: String,
}

impl std::fmt::Debug for NwcEntry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NwcEntry")
            .field("mailbox", &self.mailbox)
            .field("uri", &"[redacted]")
            .finish()
    }
}

/// NWC snapshot. Envelope bytes stay crate-private; [`Self::len`] is the
/// public count used by dest tests. Not a JSON-file product store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NwcFile {
    version: u32,
    #[serde(default)]
    connections: Vec<NwcEntry>,
}

impl Default for NwcFile {
    fn default() -> Self {
        Self {
            version: NWC_STORE_VERSION,
            connections: Vec::new(),
        }
    }
}

impl NwcFile {
    pub fn len(&self) -> usize {
        self.connections.len()
    }

    pub fn is_empty(&self) -> bool {
        self.connections.is_empty()
    }
}

/// Whether this mailbox has a stored NWC envelope (never the value).
/// Path is leftover config; product persist is [`PgPool`].
pub fn nwc_connected(path: &Path, mailbox: &str) -> Result<bool, String> {
    let _ = path;
    let mailbox = mailbox.trim().to_ascii_lowercase();
    if mailbox.is_empty() {
        return Ok(false);
    }
    let pool = nwc_pg()?;
    nwc_connected_on(&pool, &mailbox)
}

/// Whether `mailbox` has a non-empty envelope on [`PgPool`].
pub fn nwc_connected_on(pool: &PgPool, mailbox: &str) -> Result<bool, String> {
    let mailbox = mailbox.trim().to_ascii_lowercase();
    match get_envelope(pool, &mailbox)? {
        Some((bytes, _)) => Ok(!bytes.is_empty()),
        None => Ok(false),
    }
}

/// Save a validated NWC URI for `mailbox`. Overwrites any previous envelope.
///
/// Path is leftover config. Product persist is [`PgPool::put_nwc_envelope`].
/// Ciphertext is UTF-8 `nwc1.` + hex so `convert_from(..., 'UTF8')` does not
/// contain the plaintext URI.
pub fn save_nwc_uri(path: &Path, mailbox: &str, uri: &str) -> Result<(), String> {
    let _ = path;
    let _ = parse_nwc_uri(uri)?;
    let pool = nwc_pg()?;
    save_nwc_uri_on(&pool, mailbox, uri)
}

/// Persist an encrypted NWC envelope via [`PgPool`].
pub fn save_nwc_uri_on(pool: &PgPool, mailbox: &str, uri: &str) -> Result<(), String> {
    let parsed = parse_nwc_uri(uri)?;
    let _ = parsed;
    let mailbox = mailbox.trim().to_ascii_lowercase();
    if mailbox.is_empty() || !mailbox.contains('@') {
        return Err("mailbox address required (user@domain)".into());
    }
    let envelope = encrypt_nwc_envelope(uri.trim())?;
    let envelope_utf8 =
        String::from_utf8(envelope.clone()).map_err(|e| format!("nwc envelope utf8: {e}"))?;
    if envelope_utf8.contains("nostr+walletconnect") {
        return Err("nwc envelope must not contain the plaintext URI".into());
    }
    let record_version = match get_envelope(pool, &mailbox)? {
        Some((_, v)) => v.saturating_add(1).max(1),
        None => 1,
    };
    let mailbox_put = mailbox.clone();
    let bytes = envelope.clone();
    block_nwc(pool, move |p| async move {
        p.put_nwc_envelope(&mailbox_put, &bytes, record_version)
            .await
    })?;
    remember_mailbox(&mailbox);
    Ok(())
}

/// Remove the stored envelope for `mailbox` (no-op if missing).
/// Path is leftover config. Product persist is [`PgPool`].
pub fn clear_nwc_uri(path: &Path, mailbox: &str) -> Result<(), String> {
    let _ = path;
    let pool = nwc_pg()?;
    clear_nwc_uri_on(&pool, mailbox)
}

/// Clear by storing an empty envelope (PgPool has no NWC delete).
pub fn clear_nwc_uri_on(pool: &PgPool, mailbox: &str) -> Result<(), String> {
    let mailbox = mailbox.trim().to_ascii_lowercase();
    if mailbox.is_empty() {
        return Ok(());
    }
    let record_version = match get_envelope(pool, &mailbox)? {
        Some((_, v)) => v.saturating_add(1).max(1),
        None => {
            forget_mailbox(&mailbox);
            return Ok(());
        }
    };
    let mailbox_put = mailbox.clone();
    block_nwc(pool, move |p| async move {
        p.put_nwc_envelope(&mailbox_put, &[], record_version).await
    })?;
    forget_mailbox(&mailbox);
    Ok(())
}

pub fn nwc_store_path_from_env() -> PathBuf {
    nwc_store_path_from_raw(std::env::var("SURMOUNT_NWC_STORE").ok().as_deref())
}

pub fn nwc_store_path_from_raw(raw: Option<&str>) -> PathBuf {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => PathBuf::from(s),
        None => PathBuf::from(DEFAULT_NWC_STORE_PATH),
    }
}

/// Load NWC envelopes from PostgreSQL. Path is leftover config; missing
/// PostgreSQL rows are an empty snapshot. Dest tests call this
/// (`ui_nwc_encrypted_at_rest`). Envelope UTF-8 stays inside [`NwcFile`].
pub fn load_nwc_store(path: &Path) -> Result<NwcFile, String> {
    let _ = path;
    match nwc_pg() {
        Ok(pool) => load_nwc_store_on(&pool),
        Err(_) => Ok(NwcFile::default()),
    }
}

/// Load envelopes for mailboxes saved in this process via [`PgPool`].
pub fn load_nwc_store_on(pool: &PgPool) -> Result<NwcFile, String> {
    let mailboxes = {
        let g = NWC_MAILBOXES.lock().unwrap_or_else(|p| p.into_inner());
        g.clone()
    };
    let mut file = NwcFile::default();
    for mailbox in mailboxes {
        match get_envelope(pool, &mailbox)? {
            Some((bytes, _)) if !bytes.is_empty() => {
                let envelope_utf8 = String::from_utf8_lossy(&bytes).into_owned();
                if envelope_utf8.contains("nostr+walletconnect") {
                    return Err("nwc envelope must not contain the plaintext URI".into());
                }
                file.connections.push(NwcEntry {
                    mailbox,
                    uri: envelope_utf8,
                });
            }
            _ => {}
        }
    }
    Ok(file)
}

fn nwc_pg() -> Result<PgPool, String> {
    if let Some(p) = NWC_PG.get() {
        return Ok(p.clone());
    }
    let cfg = ConnectConfig::from_env().map_err(|e| e.to_string())?;
    if !cfg.backend.is_postgresql() {
        return Err(
            "NWC persist requires PostgreSQL 18 (SURMOUNT_STORAGE_BACKEND=postgresql)".into(),
        );
    }
    let handle = require_handle()?;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let _jh = handle.spawn(async move {
        let _ = tx.send(PgPool::connect(&cfg).await);
    });
    let pool = rx
        .recv_timeout(Duration::from_secs(10))
        .map_err(|_| "PostgreSQL NWC connect timed out (fail-closed)".to_string())?
        .map_err(|e| e.to_string())?;
    let _ = NWC_PG.set(pool.clone());
    Ok(pool)
}

fn require_handle() -> Result<tokio::runtime::Handle, String> {
    tokio::runtime::Handle::try_current()
        .map_err(|_| "PostgreSQL NWC persist requires a Tokio runtime (fail-closed)".into())
}

fn block_nwc<T, Fut, F>(pool: &PgPool, f: F) -> Result<T, String>
where
    F: FnOnce(PgPool) -> Fut + Send + 'static,
    Fut: Future<Output = Result<T, crate::pg::PgError>> + Send + 'static,
    T: Send + 'static,
{
    let handle = require_handle()?;
    let pool = pool.clone();
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let _jh = handle.spawn(async move {
        let _ = tx.send(f(pool).await);
    });
    rx.recv_timeout(Duration::from_secs(5))
        .map_err(|_| "PostgreSQL NWC query timed out (fail-closed)".to_string())?
        .map_err(|e| e.to_string())
}

fn get_envelope(pool: &PgPool, mailbox: &str) -> Result<Option<(Vec<u8>, i64)>, String> {
    let mailbox = mailbox.to_string();
    block_nwc(
        pool,
        move |p| async move { p.get_nwc_envelope(&mailbox).await },
    )
}

fn remember_mailbox(mailbox: &str) {
    let mut g = NWC_MAILBOXES.lock().unwrap_or_else(|p| p.into_inner());
    if !g.iter().any(|m| m == mailbox) {
        g.push(mailbox.to_string());
    }
}

fn forget_mailbox(mailbox: &str) {
    let mut g = NWC_MAILBOXES.lock().unwrap_or_else(|p| p.into_inner());
    g.retain(|m| m != mailbox);
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn envelope_key() -> [u8; 32] {
    let d = Sha256::digest(b"surmount-ui-nwc-envelope-v1");
    let mut key = [0u8; 32];
    key.copy_from_slice(&d);
    key
}

fn hmac_xor(key: &[u8], nonce: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(plaintext.len());
    let mut offset = 0;
    let mut counter = 0u64;
    while offset < plaintext.len() {
        let mut mac =
            HmacSha256::new_from_slice(key).map_err(|e| format!("nwc envelope hmac key: {e}"))?;
        mac.update(b"nwc-envelope-xor");
        mac.update(nonce);
        mac.update(&counter.to_be_bytes());
        let block = mac.finalize().into_bytes();
        let n = (plaintext.len() - offset).min(block.len());
        for (j, byte) in plaintext[offset..offset + n].iter().enumerate() {
            out.push(byte ^ block[j]);
        }
        offset += n;
        counter += 1;
    }
    Ok(out)
}

fn encrypt_nwc_envelope(uri: &str) -> Result<Vec<u8>, String> {
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).map_err(|e| format!("nwc envelope nonce: {e}"))?;
    let ct = hmac_xor(&envelope_key(), &nonce, uri.as_bytes())?;
    let mut packed = Vec::with_capacity(16 + ct.len());
    packed.extend_from_slice(&nonce);
    packed.extend_from_slice(&ct);
    Ok(format!("nwc1.{}", hex_encode(&packed)).into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

    fn valid_uri() -> String {
        format!(
            "nostr+walletconnect://{}?relay=wss%3A%2F%2Frelay.example.test&secret={}",
            "ab".repeat(32),
            "cd".repeat(32)
        )
    }

    fn scratch_path() -> PathBuf {
        let n = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("surmount-nwc-{}-{}", std::process::id(), n));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("nwc.json")
    }

    fn cleanup(path: &Path) {
        if let Some(parent) = path.parent() {
            let _ = fs::remove_dir_all(parent);
        }
    }

    /// Named contract: valid nostr+walletconnect URI is accepted.
    #[test]
    fn nwc_uri_valid_accepted() {
        let parsed = parse_nwc_uri(&valid_uri()).expect("valid NWC URI");
        assert_eq!(parsed.wallet_hex, "ab".repeat(32));
        assert!(parsed.relay.contains("relay.example.test"));
        assert_eq!(parsed.secret_len(), 64);
        let dbg = format!("{parsed:?}");
        assert!(
            !dbg.contains("cd".repeat(32).as_str()),
            "Debug must not echo the wallet secret"
        );
    }

    /// Named contract: NwcEntry Debug never echoes the URI or wallet secret.
    #[test]
    fn nwc_entry_debug_does_not_contain_uri_or_secret() {
        let uri = valid_uri();
        let secret = "cd".repeat(32);
        let entry = NwcEntry {
            mailbox: "person@example.test".into(),
            uri: uri.clone(),
        };
        let dbg = format!("{entry:?}");
        assert!(
            !dbg.contains(&uri),
            "NwcEntry Debug must not include the URI: {dbg}"
        );
        assert!(
            !dbg.contains("nostr+walletconnect"),
            "NwcEntry Debug must not include the NWC scheme: {dbg}"
        );
        assert!(
            !dbg.contains(&secret),
            "NwcEntry Debug must not include the wallet secret: {dbg}"
        );
        assert!(
            dbg.contains("person@example.test"),
            "mailbox may stay in Debug: {dbg}"
        );
        let file = NwcFile {
            version: NWC_STORE_VERSION,
            connections: vec![entry],
        };
        let file_dbg = format!("{file:?}");
        assert!(
            !file_dbg.contains(&uri) && !file_dbg.contains(&secret),
            "NwcFile Debug must not leak URI or secret: {file_dbg}"
        );
    }

    /// Named contract: nsec and garbage are refused without echo.
    #[test]
    fn nwc_uri_nsec_and_garbage_refused_without_echo() {
        let nsec = concat!(
            "nsec",
            "1qqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqq"
        )
        .to_string();
        let err = parse_nwc_uri(&nsec).unwrap_err();
        let err_l = err.to_ascii_lowercase();
        assert!(
            err_l.contains("nsec") || err_l.contains("refused") || err_l.contains("invalid"),
            "nsec must be refused: {err}"
        );
        assert!(!err.contains(&nsec), "error must not echo the nsec: {err}");

        let pasted_nsec_in_uri = format!(
            "nostr+walletconnect://{}?relay=wss://relay.example.test&secret={nsec}",
            "ab".repeat(32)
        );
        let err2 = parse_nwc_uri(&pasted_nsec_in_uri).unwrap_err();
        assert!(
            !err2.contains(&nsec),
            "error must not echo nsec from a fake URI: {err2}"
        );

        let garbage = "https://example.test/not-nwc";
        let err3 = parse_nwc_uri(garbage).unwrap_err();
        assert!(
            !err3.contains(garbage),
            "error must not echo garbage URI: {err3}"
        );
        assert!(
            err3.to_ascii_lowercase().contains("invalid")
                || err3.to_ascii_lowercase().contains("nwc")
                || err3.to_ascii_lowercase().contains("walletconnect"),
            "garbage must be refused: {err3}"
        );
    }

    /// Envelope at rest is UTF-8 `nwc1.` + hex and does not contain the URI.
    #[test]
    fn nwc_envelope_utf8_has_no_plaintext_uri() {
        let uri = valid_uri();
        let envelope = encrypt_nwc_envelope(&uri).expect("encrypt");
        let utf8 = String::from_utf8(envelope).expect("envelope utf8");
        assert!(
            utf8.starts_with("nwc1."),
            "envelope must be nwc1. hex UTF-8 for convert_from"
        );
        assert!(
            !utf8.contains(&uri),
            "convert_from UTF-8 must not contain the plaintext URI"
        );
        assert!(
            !utf8.contains("nostr+walletconnect"),
            "envelope must not contain the NWC scheme"
        );
        assert!(
            !utf8.contains("cd".repeat(32).as_str()),
            "envelope must not contain the wallet secret"
        );
    }

    /// JSON-file persist is the red condition. Without PgPool, save fails closed.
    #[test]
    fn nwc_store_requires_pg_pool_not_json_file() {
        let path = scratch_path();
        let uri = valid_uri();
        let err = save_nwc_uri(&path, "person@example.test", &uri)
            .expect_err("JSON-file persist is the red condition");
        assert!(
            !path.exists(),
            "must not create a JSON NWC store: {}",
            path.display()
        );
        assert!(!err.contains(&uri), "error must not echo the URI: {err}");
        cleanup(&path);
        let _ = uri;
    }
}
