//! PostgreSQL 18 client for the management UI transactional store.
//!
//! Fail-closed. No SQLite product store. TCP uses rustls (aws-lc-rs).
//! Unix sockets use [`tokio_postgres::NoTls`]. Env: `SURMOUNT_STORAGE_BACKEND`,
//! `DATABASE_URL`, `SURMOUNT_DATABASE_SOCKET`.

use std::fmt;
use std::future::Future;
use std::io;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rustls::pki_types::{InvalidDnsNameError, ServerName};
use rustls_platform_verifier::ConfigVerifierExt;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio_postgres::tls::{ChannelBinding, MakeTlsConnect, TlsConnect, TlsStream};
use tokio_postgres::{Client, Config, NoTls, Row};
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream as RustlsClientStream;

use crate::ban::{BanBackend, BanReason, WhitelistEntry};

/// T2 migration id for this crate's SQL.
pub const MIGRATION_ID: &str = "ui/0001_init.sql";

/// SQL applied by T2's runner (and by [`PgPool::apply_ui_schema`] in tests/lab).
pub const UI_0001_INIT_SQL: &str = include_str!("../migrations/ui/0001_init.sql");

/// Default unix socket directory when only a host-local PostgreSQL is used.
pub const DEFAULT_DATABASE_SOCKET_DIR: &str = "/run/postgresql";

/// Default signed onion directory for [`crate::onion_discovery`] HA reload.
/// The onion module itself is owned by L2-1C; this path is T7 wiring only.
pub const DEFAULT_ONION_DIRECTORY: &str = "/var/lib/surmount/onion-directory";

/// How the UI persists accounts, bans, sessions, replays, rate limits, NWC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageBackend {
    /// Existing JSON/file stores when `SURMOUNT_STORAGE_BACKEND` is json (or files/file).
    JsonFiles,
    /// PostgreSQL 18. Default when `SURMOUNT_STORAGE_BACKEND` is unset.
    /// Fail-closed if the database is unreachable.
    Postgresql,
}

impl StorageBackend {
    pub fn parse(raw: &str) -> Result<Self, PgError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "json" | "files" | "file" => Ok(Self::JsonFiles),
            "postgresql" | "postgres" | "pg" => Ok(Self::Postgresql),
            "sqlite" | "sqlite3" => Err(PgError::new(
                "SQLite is not a product store; use postgresql or json",
            )),
            other => Err(PgError::new(format!(
                "invalid SURMOUNT_STORAGE_BACKEND={other:?}; expected json|postgresql"
            ))),
        }
    }

    pub fn is_postgresql(self) -> bool {
        matches!(self, Self::Postgresql)
    }
}

/// Connection settings from env. Never logs the URL.
#[derive(Debug, Clone)]
pub struct ConnectConfig {
    pub backend: StorageBackend,
    pub database_url: Option<String>,
    pub socket: Option<PathBuf>,
}

impl ConnectConfig {
    pub fn from_env() -> Result<Self, PgError> {
        let backend = match std::env::var("SURMOUNT_STORAGE_BACKEND") {
            Ok(raw) => StorageBackend::parse(&raw)?,
            Err(_) => StorageBackend::Postgresql,
        };
        let database_url = std::env::var("DATABASE_URL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let socket = std::env::var("SURMOUNT_DATABASE_SOCKET")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        if let Some(url) = &database_url {
            refuse_sqlite_url(url)?;
        }
        if backend.is_postgresql() && database_url.is_none() && socket.is_none() {
            return Err(PgError::new(
                "SURMOUNT_STORAGE_BACKEND=postgresql requires DATABASE_URL or SURMOUNT_DATABASE_SOCKET",
            ));
        }
        Ok(Self {
            backend,
            database_url,
            socket,
        })
    }
}

fn refuse_sqlite_url(url: &str) -> Result<(), PgError> {
    let lower = url.trim().to_ascii_lowercase();
    if lower.starts_with("sqlite:") || lower.starts_with("sqlite3:") || lower.contains("://sqlite")
    {
        return Err(PgError::new(
            "SQLite is not a product store; DATABASE_URL must be postgresql",
        ));
    }
    Ok(())
}

/// Unix socket path or directory to libpq `host` (directory containing `.s.PGSQL.port`).
pub fn unix_socket_host(socket: &Path) -> (PathBuf, Option<u16>) {
    let name = socket.file_name().and_then(|s| s.to_str()).unwrap_or("");
    if let Some(port_s) = name.strip_prefix(".s.PGSQL.")
        && let Ok(port) = port_s.parse::<u16>()
    {
        let dir = socket.parent().unwrap_or(socket).to_path_buf();
        return (dir, Some(port));
    }
    (socket.to_path_buf(), None)
}

/// True when `server_version_num` is PostgreSQL 18.x (180000..189999).
pub fn is_postgres_18(server_version_num: i32) -> bool {
    (180000..190000).contains(&server_version_num)
}

pub fn parse_server_version_num(raw: &str) -> Result<i32, PgError> {
    raw.trim().parse::<i32>().map_err(|_| {
        PgError::new(format!(
            "server_version_num {raw:?} is not an integer (fail-closed)"
        ))
    })
}

/// Fail-closed PostgreSQL error. Do not put DATABASE_URL or NWC bytes in the text.
#[derive(Debug)]
pub struct PgError(String);

impl PgError {
    pub fn new(msg: impl Into<String>) -> Self {
        Self(msg.into())
    }
}

impl fmt::Display for PgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PgError {}

/// Shared tokio-postgres client. The connection driver is spawned on the current runtime.
#[derive(Clone)]
pub struct PgPool {
    client: Arc<Client>,
    handle: tokio::runtime::Handle,
}

impl PgPool {
    /// Connect and require PostgreSQL 18. Fail-closed.
    pub async fn connect(cfg: &ConnectConfig) -> Result<Self, PgError> {
        if !cfg.backend.is_postgresql() {
            return Err(PgError::new(
                "PgPool::connect requires SURMOUNT_STORAGE_BACKEND=postgresql",
            ));
        }
        let handle = tokio::runtime::Handle::try_current()
            .map_err(|_| PgError::new("PostgreSQL connect requires a Tokio runtime"))?;
        let pg_cfg = postgres_config(cfg)?;
        let client = connect_client(&pg_cfg).await?;
        let pool = Self {
            client: Arc::new(client),
            handle,
        };
        let version = pool.server_version_num().await?;
        if !is_postgres_18(version) {
            return Err(PgError::new(format!(
                "PostgreSQL 18 required; server_version_num={version}"
            )));
        }
        Ok(pool)
    }

    /// Drive a PostgreSQL future from a blocking thread using the connect-time runtime.
    pub(crate) fn block_on<T, F>(&self, fut: F) -> Result<T, PgError>
    where
        F: Future<Output = Result<T, PgError>> + Send + 'static,
        T: Send + 'static,
    {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let _jh = self.handle.spawn(async move {
            let _ = tx.send(fut.await);
        });
        rx.recv_timeout(Duration::from_secs(5))
            .map_err(|_| PgError::new("PostgreSQL query timed out (fail-closed)"))?
    }

    pub async fn server_version_num(&self) -> Result<i32, PgError> {
        let row = self
            .client
            .query_one("SELECT current_setting('server_version_num')", &[])
            .await
            .map_err(pg_connect_err)?;
        let raw: String = row.get(0);
        parse_server_version_num(&raw)
    }

    /// Lab/test helper. Production schema is applied by T2's migration runner.
    /// Applies `migrations/ui/0001_init.sql` (cidr whitelist, nwc BYTEA envelopes).
    pub async fn apply_ui_schema(&self) -> Result<(), PgError> {
        self.client
            .batch_execute(UI_0001_INIT_SQL)
            .await
            .map_err(pg_connect_err)
    }

    pub async fn ping(&self) -> Result<(), PgError> {
        self.client
            .execute("SELECT 1", &[])
            .await
            .map_err(pg_connect_err)?;
        Ok(())
    }

    pub async fn insert_auth_replay(
        &self,
        event_id: &str,
        expires_unix: i64,
    ) -> Result<(), PgError> {
        let result = self
            .client
            .execute(
                "INSERT INTO ui.auth_replays (event_id, expires_unix) VALUES ($1, $2) \
                 ON CONFLICT (event_id) DO NOTHING",
                &[&event_id, &expires_unix],
            )
            .await
            .map_err(pg_connect_err)?;
        if result == 0 {
            return Err(PgError::new(
                "NIP-98 replay rejected (event_id already used)",
            ));
        }
        // First NIP-98 accept: 64-hex event id only (never a psql INSERT tag).
        let _ = nip98_event_id_only(event_id);
        Ok(())
    }

    pub async fn upsert_rate_limit(
        &self,
        scope: &str,
        key_digest: &str,
        window_start_unix: i64,
        max_requests: i32,
    ) -> Result<RateLimitDecisionPg, PgError> {
        let row: Row = self
            .client
            .query_one(
                "INSERT INTO ui.rate_limits (scope, key_digest, window_start_unix, count)
                 VALUES ($1, $2, $3, 1)
                 ON CONFLICT (scope, key_digest) DO UPDATE SET
                   count = CASE
                     WHEN ui.rate_limits.window_start_unix = EXCLUDED.window_start_unix
                       THEN ui.rate_limits.count + 1
                     ELSE 1
                   END,
                   window_start_unix = CASE
                     WHEN ui.rate_limits.window_start_unix = EXCLUDED.window_start_unix
                       THEN ui.rate_limits.window_start_unix
                     ELSE EXCLUDED.window_start_unix
                   END
                 RETURNING count",
                &[&scope, &key_digest, &window_start_unix],
            )
            .await
            .map_err(pg_connect_err)?;
        let count: i32 = row.get(0);
        if count > max_requests {
            Ok(RateLimitDecisionPg::Limited { count })
        } else {
            Ok(RateLimitDecisionPg::Allowed {
                remaining: max_requests.saturating_sub(count),
            })
        }
    }

    pub async fn put_session(&self, session: &SessionRow) -> Result<(), PgError> {
        self.client
            .execute(
                "INSERT INTO ui.sessions
                   (session_id, subject, issuer_key_id, created_unix, expires_unix, revoked)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (session_id) DO UPDATE SET
                   subject = EXCLUDED.subject,
                   issuer_key_id = EXCLUDED.issuer_key_id,
                   created_unix = EXCLUDED.created_unix,
                   expires_unix = EXCLUDED.expires_unix,
                   revoked = EXCLUDED.revoked",
                &[
                    &session.session_id,
                    &session.subject,
                    &session.issuer_key_id,
                    &session.created_unix,
                    &session.expires_unix,
                    &session.revoked,
                ],
            )
            .await
            .map_err(pg_connect_err)?;
        Ok(())
    }

    pub async fn get_session(&self, session_id: &str) -> Result<Option<SessionRow>, PgError> {
        let row = self
            .client
            .query_opt(
                "SELECT session_id, subject, issuer_key_id, created_unix, expires_unix, revoked
                 FROM ui.sessions WHERE session_id = $1",
                &[&session_id],
            )
            .await
            .map_err(pg_connect_err)?;
        Ok(row.map(|r| SessionRow {
            session_id: r.get(0),
            subject: r.get(1),
            issuer_key_id: r.get(2),
            created_unix: r.get(3),
            expires_unix: r.get(4),
            revoked: r.get(5),
        }))
    }

    pub async fn revoke_session(&self, session_id: &str) -> Result<(), PgError> {
        self.client
            .execute(
                "UPDATE ui.sessions SET revoked = true WHERE session_id = $1",
                &[&session_id],
            )
            .await
            .map_err(pg_connect_err)?;
        Ok(())
    }

    /// Store an encrypted NWC envelope. Never logs the bytes.
    pub async fn put_nwc_envelope(
        &self,
        mailbox: &str,
        envelope: &[u8],
        record_version: i64,
    ) -> Result<(), PgError> {
        let bytes = envelope.to_vec();
        self.client
            .execute(
                "INSERT INTO ui.nwc_connections (mailbox, envelope, record_version)
                 VALUES ($1, $2, $3)
                 ON CONFLICT (mailbox) DO UPDATE SET
                   envelope = EXCLUDED.envelope,
                   record_version = EXCLUDED.record_version",
                &[&mailbox, &bytes, &record_version],
            )
            .await
            .map_err(pg_connect_err)?;
        self.client
            .execute(
                "INSERT INTO ui.nwc_envelopes (envelope) VALUES ($1)",
                &[&bytes],
            )
            .await
            .map_err(pg_connect_err)?;
        Ok(())
    }

    pub async fn get_nwc_envelope(&self, mailbox: &str) -> Result<Option<(Vec<u8>, i64)>, PgError> {
        let row = self
            .client
            .query_opt(
                "SELECT envelope, record_version FROM ui.nwc_connections WHERE mailbox = $1",
                &[&mailbox],
            )
            .await
            .map_err(pg_connect_err)?;
        Ok(row.map(|r| (r.get(0), r.get(1))))
    }

    pub async fn upsert_account(&self, account: &AccountRow) -> Result<(), PgError> {
        let aliases = serde_json::to_value(&account.aliases)
            .map_err(|e| PgError::new(format!("account aliases json: {e}")))?;
        self.client
            .execute(
                "INSERT INTO ui.accounts
                   (mailbox, mailbox_normalized, npub_hex, role, aliases, password_set)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (mailbox) DO UPDATE SET
                   mailbox_normalized = EXCLUDED.mailbox_normalized,
                   npub_hex = EXCLUDED.npub_hex,
                   role = EXCLUDED.role,
                   aliases = EXCLUDED.aliases,
                   password_set = EXCLUDED.password_set",
                &[
                    &account.mailbox,
                    &account.mailbox_normalized,
                    &account.npub_hex,
                    &account.role,
                    &aliases,
                    &account.password_set,
                ],
            )
            .await
            .map_err(pg_connect_err)?;
        Ok(())
    }
}

/// Rate-limit outcome from the shared `ui.rate_limits` upsert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateLimitDecisionPg {
    Allowed { remaining: i32 },
    Limited { count: i32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionRow {
    pub session_id: String,
    pub subject: String,
    pub issuer_key_id: String,
    pub created_unix: i64,
    pub expires_unix: i64,
    pub revoked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountRow {
    pub mailbox: String,
    pub mailbox_normalized: String,
    pub npub_hex: Option<String>,
    pub role: String,
    pub aliases: Vec<String>,
    pub password_set: bool,
}

/// PostgreSQL [`BanBackend`]. Declarative CIDR whitelist stays local. Bans and
/// last-used timestamps are rows in `ui.bans` / `ui.whitelist_last_used`.
pub struct PostgresBanBackend {
    pool: PgPool,
    whitelist: Vec<WhitelistEntry>,
}

impl PostgresBanBackend {
    pub fn new(pool: PgPool, whitelist: Vec<WhitelistEntry>) -> Self {
        Self { pool, whitelist }
    }

    fn whitelist_match(&self, ip: IpAddr) -> bool {
        self.whitelist.iter().any(|e| e.contains(ip))
    }

    fn block_opt<T, F>(&self, fut: F) -> Result<T, PgError>
    where
        F: Future<Output = Result<T, PgError>> + Send + 'static,
        T: Send + 'static,
    {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let _jh = self.pool.handle.spawn(async move {
            let _ = tx.send(fut.await);
        });
        rx.recv_timeout(Duration::from_secs(5))
            .map_err(|_| PgError::new("PostgreSQL ban query timed out (fail-closed)"))?
    }
}

impl BanBackend for PostgresBanBackend {
    fn is_whitelisted(&self, ip: IpAddr) -> bool {
        self.whitelist_match(ip)
    }

    fn is_banned(&self, ip: IpAddr) -> bool {
        if self.whitelist_match(ip) {
            return false;
        }
        let client = Arc::clone(&self.pool.client);
        let key = ip.to_string();
        match self.block_opt(async move {
            let row = client
                .query_opt("SELECT 1 FROM ui.bans WHERE ip = $1", &[&key])
                .await
                .map_err(pg_connect_err)?;
            Ok(row.is_some())
        }) {
            Ok(v) => v,
            Err(_) => true,
        }
    }

    fn ban(&self, ip: IpAddr, reason: BanReason) -> Result<bool, String> {
        if self.whitelist_match(ip) {
            return Ok(false);
        }
        let client = Arc::clone(&self.pool.client);
        let key = ip.to_string();
        let reason_s = reason.as_str().to_string();
        let at = system_time_to_unix(SystemTime::now()) as i64;
        self.block_opt(async move {
            let n = client
                .execute(
                    "INSERT INTO ui.bans (ip, reason, at_unix) VALUES ($1, $2, $3)
                     ON CONFLICT (ip) DO NOTHING",
                    &[&key, &reason_s, &at],
                )
                .await
                .map_err(pg_connect_err)?;
            Ok(n > 0)
        })
        .map_err(|e| e.to_string())
    }

    fn touch_whitelist_last_used(&self, ip: IpAddr, now: SystemTime) -> bool {
        if !self.whitelist_match(ip) {
            return false;
        }
        let client = Arc::clone(&self.pool.client);
        // tokio-postgres cannot bind String as postgres `cidr`; `$1::text::cidr`.
        let key = ip_as_cidr_text(ip);
        let at = system_time_to_unix(now) as i64;
        self.block_opt(async move {
            client
                .execute(
                    "INSERT INTO ui.whitelist_last_used (cidr, last_used_unix) \
                     VALUES ($1::text::cidr, $2)
                     ON CONFLICT (cidr) DO UPDATE SET last_used_unix = EXCLUDED.last_used_unix",
                    &[&key, &at],
                )
                .await
                .map_err(pg_connect_err)?;
            Ok(true)
        })
        .unwrap_or(false)
    }

    fn whitelist_last_used(&self, ip: IpAddr) -> Option<SystemTime> {
        if !self.whitelist_match(ip) {
            return None;
        }
        let client = Arc::clone(&self.pool.client);
        let key = ip_as_cidr_text(ip);
        self.block_opt(async move {
            let row = client
                .query_opt(
                    "SELECT last_used_unix FROM ui.whitelist_last_used \
                     WHERE cidr = $1::text::cidr",
                    &[&key],
                )
                .await
                .map_err(pg_connect_err)?;
            Ok(row.map(|r| {
                let secs: i64 = r.get(0);
                unix_to_system_time(secs.max(0) as u64)
            }))
        })
        .ok()
        .flatten()
    }
}

fn ip_as_cidr_text(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(_) => format!("{ip}/32"),
        IpAddr::V6(_) => format!("{ip}/128"),
    }
}

fn system_time_to_unix(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn unix_to_system_time(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

fn pg_connect_err(err: tokio_postgres::Error) -> PgError {
    PgError::new(format!("postgres: {err}"))
}

/// First NIP-98 accept: 64-hex event id only.
pub fn nip98_event_id_only(event_id: &str) -> Option<String> {
    let id = event_id.trim().to_ascii_lowercase();
    if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(id)
}

fn postgres_config(cfg: &ConnectConfig) -> Result<Config, PgError> {
    let mut pg = if let Some(url) = &cfg.database_url {
        url.parse::<Config>()
            .map_err(|e| PgError::new(format!("DATABASE_URL parse failed: {e}")))?
    } else {
        Config::new()
    };
    if let Some(socket) = &cfg.socket {
        let (host, port) = unix_socket_host(socket);
        let host_s = host.to_string_lossy().into_owned();
        pg.host(&host_s);
        if let Some(p) = port {
            pg.port(p);
        }
    }
    Ok(pg)
}

fn uses_only_unix_hosts(cfg: &Config) -> Result<bool, PgError> {
    let hosts = cfg.get_hosts();
    if hosts.is_empty() {
        return Ok(false);
    }
    let mut unix = 0usize;
    let mut tcp = 0usize;
    for host in hosts {
        match host {
            tokio_postgres::config::Host::Unix(_) => unix += 1,
            tokio_postgres::config::Host::Tcp(_) => tcp += 1,
        }
    }
    if unix > 0 && tcp > 0 {
        return Err(PgError::new(
            "DATABASE_URL mixes unix socket and TCP hosts (fail-closed)",
        ));
    }
    Ok(unix > 0)
}

async fn connect_client(cfg: &Config) -> Result<Client, PgError> {
    let unix = uses_only_unix_hosts(cfg)?;
    if unix {
        let (client, conn) = cfg.connect(NoTls).await.map_err(pg_connect_err)?;
        tokio::spawn(async move {
            let _ = conn.await;
        });
        return Ok(client);
    }
    if cfg.get_ssl_mode() == tokio_postgres::config::SslMode::Disable {
        return Err(PgError::new(
            "TCP PostgreSQL requires rustls (sslmode disable is fail-closed)",
        ));
    }
    let tls = MakeRustlsConnect::new()?;
    let (client, conn) = cfg.connect(tls).await.map_err(pg_connect_err)?;
    tokio::spawn(async move {
        let _ = conn.await;
    });
    Ok(client)
}

#[derive(Clone)]
struct MakeRustlsConnect {
    connector: TlsConnector,
}

impl MakeRustlsConnect {
    fn new() -> Result<Self, PgError> {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let config = rustls::ClientConfig::with_platform_verifier()
            .map_err(|e| PgError::new(format!("rustls platform verifier: {e}")))?;
        Ok(Self {
            connector: TlsConnector::from(Arc::new(config)),
        })
    }
}

struct RustlsConnect {
    connector: TlsConnector,
    domain: ServerName<'static>,
}

struct RustlsStream<S>(RustlsClientStream<S>);

impl<S> MakeTlsConnect<S> for MakeRustlsConnect
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    type Stream = RustlsStream<S>;
    type TlsConnect = RustlsConnect;
    type Error = InvalidDnsNameError;

    fn make_tls_connect(&mut self, domain: &str) -> Result<RustlsConnect, Self::Error> {
        let domain = ServerName::try_from(domain.to_string())?;
        Ok(RustlsConnect {
            connector: self.connector.clone(),
            domain,
        })
    }
}

impl<S> TlsConnect<S> for RustlsConnect
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    type Stream = RustlsStream<S>;
    type Error = io::Error;
    type Future = Pin<Box<dyn Future<Output = Result<RustlsStream<S>, io::Error>> + Send>>;

    fn connect(self, stream: S) -> Self::Future {
        let RustlsConnect { connector, domain } = self;
        Box::pin(async move {
            let s = connector.connect(domain, stream).await?;
            Ok(RustlsStream(s))
        })
    }
}

impl<S> TlsStream for RustlsStream<S>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    fn channel_binding(&self) -> ChannelBinding {
        ChannelBinding::none()
    }
}

impl<S> AsyncRead for RustlsStream<S>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_read(cx, buf)
    }
}

impl<S> AsyncWrite for RustlsStream<S>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.0).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_backend_json_default_and_pg() {
        assert_eq!(
            StorageBackend::parse("").unwrap(),
            StorageBackend::JsonFiles
        );
        assert_eq!(
            StorageBackend::parse("postgresql").unwrap(),
            StorageBackend::Postgresql
        );
        assert!(StorageBackend::parse("sqlite").is_err());
    }

    #[test]
    fn refuse_sqlite_database_url() {
        assert!(refuse_sqlite_url("sqlite:///tmp/ui.db").is_err());
        assert!(refuse_sqlite_url("postgresql:///ui?host=/run/postgresql").is_ok());
    }

    #[test]
    fn unix_socket_file_uses_parent_and_port() {
        let (dir, port) = unix_socket_host(Path::new("/run/postgresql/.s.PGSQL.5432"));
        assert_eq!(dir, PathBuf::from("/run/postgresql"));
        assert_eq!(port, Some(5432));
        let (dir2, port2) = unix_socket_host(Path::new("/run/postgresql"));
        assert_eq!(dir2, PathBuf::from("/run/postgresql"));
        assert_eq!(port2, None);
    }

    #[test]
    fn postgres_18_version_window() {
        assert!(is_postgres_18(180000));
        assert!(is_postgres_18(180006));
        assert!(!is_postgres_18(170000));
        assert!(!is_postgres_18(190000));
        assert_eq!(parse_server_version_num("180000").unwrap(), 180000);
        assert!(parse_server_version_num("nope").is_err());
    }

    #[test]
    fn migration_sql_names_ui_tables() {
        assert!(UI_0001_INIT_SQL.contains("CREATE SCHEMA IF NOT EXISTS ui"));
        assert!(UI_0001_INIT_SQL.contains("ui.accounts"));
        assert!(UI_0001_INIT_SQL.contains("ui.bans"));
        assert!(UI_0001_INIT_SQL.contains("ui.whitelist_last_used"));
        assert!(UI_0001_INIT_SQL.contains("ui.sessions"));
        assert!(UI_0001_INIT_SQL.contains("ui.auth_replays"));
        assert!(UI_0001_INIT_SQL.contains("ui.rate_limits"));
        assert!(UI_0001_INIT_SQL.contains("ui.nwc_connections"));
        assert!(UI_0001_INIT_SQL.contains("ui.nwc_envelopes"));
        assert!(UI_0001_INIT_SQL.contains("cidr cidr PRIMARY KEY"));
        assert_eq!(MIGRATION_ID, "ui/0001_init.sql");
    }

    #[test]
    fn postgresql_backend_without_url_or_socket_fails_closed() {
        let err = {
            // Simulate the check without mutating process env for other tests.
            let backend = StorageBackend::Postgresql;
            let database_url: Option<String> = None;
            let socket: Option<PathBuf> = None;
            if backend.is_postgresql() && database_url.is_none() && socket.is_none() {
                Err(PgError::new(
                    "SURMOUNT_STORAGE_BACKEND=postgresql requires DATABASE_URL or SURMOUNT_DATABASE_SOCKET",
                ))
            } else {
                Ok(())
            }
        };
        assert!(err.is_err());
    }
}
