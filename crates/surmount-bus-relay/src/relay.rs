//! Relay: ingest socket server, durable admission, and signed webhook
//! delivery with exponential backoff. Journald gets one line per delivery
//! attempt: dedupe key, route label, attempt number, HTTP status or error
//! class, and result. Never the key, the body, or the webhook URL.
//!
//! `serve` uses PostgreSQL (`datastore: postgresql`). Filesystem
//! `{queue,seen,dead}` is tests and import only.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{RwLock, Semaphore};

use crate::config::RelayConfig;
use crate::dynamic::{DynamicTable, resolve_merged};
use crate::ed25519::HostSigningKey;
use crate::event::{self, Event, MAX_LINE_BYTES};
use crate::pg::PgStore;
use crate::signature::{SIGNATURE_HEADER, SigningKey, signature_header};
use crate::store::{Admission, QueuedRecord, Store};
use crate::time::{unix_now_millis, unix_now_secs};

/// Bytes read per ingest line before it is refused: the line, CR, LF.
const LINE_READ_LIMIT: u64 = MAX_LINE_BYTES as u64 + 2;
const PRUNE_INTERVAL: Duration = Duration::from_secs(3_600);

/// Delay after attempt number `attempts` (1-based): base, 2x base, 4x base,
/// and so on, capped at `cap_ms`.
pub fn backoff_delay_ms(attempts: u32, base_ms: u64, cap_ms: u64) -> u64 {
    let doublings = attempts.saturating_sub(1).min(32);
    base_ms.saturating_mul(1_u64 << doublings).min(cap_ms)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttemptOutcome {
    Delivered,
    Retry,
    Dead,
    Dropped,
}

impl AttemptOutcome {
    pub fn as_str(self) -> &'static str {
        match self {
            AttemptOutcome::Delivered => "delivered",
            AttemptOutcome::Retry => "retry",
            AttemptOutcome::Dead => "dead",
            AttemptOutcome::Dropped => "dropped",
        }
    }
}

/// Live event store. PostgreSQL on `serve`. Filesystem is tests/import.
enum DurableStore {
    Filesystem(Store),
    Postgres(Mutex<PgStore>),
}

impl DurableStore {
    fn open(config: &RelayConfig) -> io::Result<Self> {
        match config.datastore.as_deref() {
            None => Ok(Self::Filesystem(Store::open(&config.state_dir)?)),
            Some("postgresql") => {
                let pg = config.postgres.as_ref().ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "postgres connection fields are required when datastore is postgresql",
                    )
                })?;
                let conninfo = pg.conninfo();
                // postgres 0.19 current-thread Runtime panics inside tokio.
                let store = thread::spawn(move || PgStore::connect(&conninfo))
                    .join()
                    .unwrap_or_else(|_| {
                        Err(io::Error::other("postgres connect thread panicked"))
                    })?;
                Ok(Self::Postgres(Mutex::new(store)))
            }
            Some(other) => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("datastore must be postgresql (got {other})"),
            )),
        }
    }

    fn with_pg<T, F>(pg: &Mutex<PgStore>, f: F) -> io::Result<T>
    where
        F: FnOnce(&mut PgStore) -> io::Result<T> + Send,
        T: Send,
    {
        // spawn_blocking can still hold a tokio Handle; postgres 0.19
        // Runtime::block_on panics if one is current.
        thread::scope(|s| {
            s.spawn(|| {
                let mut guard = pg
                    .lock()
                    .map_err(|_| io::Error::other("postgres store lock poisoned"))?;
                f(&mut guard)
            })
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("postgres worker thread panicked")))
        })
    }

    fn admit(&self, event: &Event, now_ms: i64) -> io::Result<Admission> {
        match self {
            Self::Filesystem(store) => store.admit(event, now_ms),
            Self::Postgres(pg) => Self::with_pg(pg, |store| store.admit(event, now_ms)),
        }
    }

    fn load_pending(&self) -> io::Result<Vec<QueuedRecord>> {
        match self {
            Self::Filesystem(store) => store.load_pending(),
            Self::Postgres(pg) => Self::with_pg(pg, PgStore::load_pending),
        }
    }

    fn prune_seen(&self, now_ms: i64) -> io::Result<usize> {
        match self {
            Self::Filesystem(store) => store.prune_seen(now_ms),
            Self::Postgres(pg) => Self::with_pg(pg, |store| store.prune_seen(now_ms)),
        }
    }

    fn complete(&self, dedupe_key: &str) -> io::Result<()> {
        match self {
            Self::Filesystem(store) => store.complete(dedupe_key),
            Self::Postgres(pg) => Self::with_pg(pg, |store| store.complete(dedupe_key)),
        }
    }

    fn update(&self, record: &QueuedRecord) -> io::Result<()> {
        match self {
            Self::Filesystem(store) => store.update(record),
            Self::Postgres(pg) => Self::with_pg(pg, |store| store.update_record(record)),
        }
    }

    fn mark_dead(&self, record: &QueuedRecord) -> io::Result<()> {
        match self {
            Self::Filesystem(store) => store.mark_dead(record),
            Self::Postgres(pg) => Self::with_pg(pg, |store| {
                let Some(mut event) = store.get_event(&record.dedupe_key)? else {
                    return Ok(());
                };
                event.record = record.clone();
                store.mark_dead(&event, "retry-window-exhausted")
            }),
        }
    }

    /// Filesystem JSON, or leftover JSON import plus `bus.dynamic_routes`.
    fn load_dynamic(&self, state_dir: &Path) -> io::Result<DynamicTable> {
        match self {
            Self::Filesystem(_) => DynamicTable::load(state_dir),
            Self::Postgres(pg) => {
                Self::with_pg(pg, |store| DynamicTable::load_postgres(state_dir, store))
            }
        }
    }
}

pub struct Relay {
    pub(crate) config: RelayConfig,
    key: SigningKey,
    ed25519: Option<HostSigningKey>,
    durable: DurableStore,
    client: reqwest::Client,
    permits: Semaphore,
    pub(crate) dynamic: RwLock<DynamicTable>,
    pub(crate) admin_peer_uid: Mutex<Option<u32>>,
    pub(crate) nss_paths: Mutex<Option<(PathBuf, PathBuf)>>,
}

impl Relay {
    pub fn new(config: RelayConfig, key: SigningKey) -> io::Result<Arc<Self>> {
        Self::with_host_key(config, key, None)
    }

    /// HMAC plus optional per-host Ed25519. `serve` always passes the host key.
    pub fn with_host_key(
        config: RelayConfig,
        key: SigningKey,
        ed25519: Option<HostSigningKey>,
    ) -> io::Result<Arc<Self>> {
        config
            .validate()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let durable = DurableStore::open(&config)?;
        let client = reqwest::Client::builder()
            .timeout(Duration::from_millis(config.request_timeout_ms))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| io::Error::other(format!("http client: {}", e.without_url())))?;
        let permits = Semaphore::new(config.max_parallel_deliveries);
        let dynamic = RwLock::new(durable.load_dynamic(&config.state_dir)?);
        Ok(Arc::new(Self {
            config,
            key,
            ed25519,
            durable,
            client,
            permits,
            dynamic,
            admin_peer_uid: Mutex::new(None),
            nss_paths: Mutex::new(None),
        }))
    }

    /// Filesystem `{queue,seen,dead}` for tests. Panics if this relay is PostgreSQL.
    pub fn store(&self) -> &Store {
        match &self.durable {
            DurableStore::Filesystem(store) => store,
            DurableStore::Postgres(_) => {
                panic!("filesystem Store is tests and import only; serve uses PostgreSQL")
            }
        }
    }

    /// True when `serve --config` opened PostgreSQL (`datastore: postgresql`).
    pub fn uses_postgres(&self) -> bool {
        matches!(self.durable, DurableStore::Postgres(_))
    }

    /// Resume queued records, start the dedupe pruner, then serve ingest.
    /// Optional admin listener runs on its own task. Missing admin is fine.
    ///
    /// Resume is fail-closed: a `resume_pending` error returns and does not
    /// serve. Tests that need a live ingest socket after a later queue
    /// sabotage (`err queue-io`, not a dropped listener) call
    /// `resume_pending` first, then `serve_forever`.
    pub async fn run(
        self: Arc<Self>,
        ingest: UnixListener,
        admin: Option<UnixListener>,
    ) -> io::Result<()> {
        self.resume_pending().await?;
        if let Some(admin) = admin {
            let relay = Arc::clone(&self);
            tokio::spawn(async move {
                if let Err(e) = relay.serve_admin(admin).await {
                    eprintln!("surmount-bus-relay: admin listener: {e}");
                }
            });
        }
        self.serve_forever(ingest).await
    }

    /// Pruner plus ingest accept loop. Resume first, separately.
    pub(crate) async fn serve_forever(self: Arc<Self>, listener: UnixListener) -> io::Result<()> {
        tokio::spawn(Arc::clone(&self).prune_loop());
        self.serve(listener).await
    }

    pub async fn resume_pending(self: &Arc<Self>) -> io::Result<()> {
        let relay = Arc::clone(self);
        let pending = tokio::task::spawn_blocking(move || relay.durable.load_pending())
            .await
            .map_err(io::Error::other)??;
        eprintln!("surmount-bus-relay: resume pending={}", pending.len());
        for record in pending {
            self.spawn_delivery(record);
        }
        Ok(())
    }

    fn spawn_delivery(self: &Arc<Self>, record: QueuedRecord) {
        let relay = Arc::clone(self);
        tokio::spawn(async move { relay.deliver_until_done(record).await });
    }

    async fn prune_loop(self: Arc<Self>) {
        let mut ticker = tokio::time::interval(PRUNE_INTERVAL);
        loop {
            ticker.tick().await;
            let relay = Arc::clone(&self);
            match tokio::task::spawn_blocking(move || relay.durable.prune_seen(unix_now_millis()))
                .await
            {
                Ok(Ok(0)) => {}
                Ok(Ok(removed)) => eprintln!("surmount-bus-relay: pruned seen markers={removed}"),
                Ok(Err(e)) => eprintln!("surmount-bus-relay: prune failed: {e}"),
                Err(e) => eprintln!("surmount-bus-relay: prune task failed: {e}"),
            }
        }
    }

    /// Accept ingest connections forever; each connection runs on its own task.
    pub async fn serve(self: Arc<Self>, listener: UnixListener) -> io::Result<()> {
        loop {
            match listener.accept().await {
                Ok((stream, _addr)) => {
                    let relay = Arc::clone(&self);
                    tokio::spawn(async move {
                        if let Err(e) = relay.handle_connection(stream).await {
                            eprintln!("surmount-bus-relay: ingest connection error: {e}");
                        }
                    });
                }
                Err(e) => {
                    eprintln!("surmount-bus-relay: accept failed: {e}");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            }
        }
    }

    async fn handle_connection(self: Arc<Self>, stream: UnixStream) -> io::Result<()> {
        let (read_half, mut write_half) = stream.into_split();
        let mut reader = BufReader::new(read_half);
        let mut line = Vec::with_capacity(1_024);
        loop {
            line.clear();
            let mut limited = (&mut reader).take(LINE_READ_LIMIT);
            let read = limited.read_until(b'\n', &mut line).await?;
            if read == 0 {
                return Ok(());
            }
            let too_long = line.last() != Some(&b'\n') && line.len() as u64 >= LINE_READ_LIMIT;
            let reply = if too_long {
                "err too-long".to_string()
            } else {
                self.admit_line(&line).await
            };
            write_half.write_all(reply.as_bytes()).await?;
            write_half.write_all(b"\n").await?;
            write_half.flush().await?;
            if too_long {
                return Ok(());
            }
        }
    }

    /// Validate, durably queue, and answer one line: `ok <dedupe_key>` only
    /// after the queue record and dedupe marker are fsynced, `dup <key>` for a
    /// replay, `err <reason>` otherwise.
    pub async fn admit_line(self: &Arc<Self>, line: &[u8]) -> String {
        let event = match event::validate_bytes(line, unix_now_secs()) {
            Ok(event) => event,
            Err(reject) => return format!("err {}", reject.reason()),
        };
        let key = event.dedupe_key.clone();
        let relay = Arc::clone(self);
        let admitted =
            tokio::task::spawn_blocking(move || relay.durable.admit(&event, unix_now_millis()))
                .await;
        match admitted {
            Ok(Ok(Admission::Queued(record))) => {
                eprintln!("surmount-bus-relay: queued dedupe_key={key}");
                self.spawn_delivery(record);
                format!("ok {key}")
            }
            Ok(Ok(Admission::Duplicate)) => format!("dup {key}"),
            Ok(Err(e)) => {
                eprintln!("surmount-bus-relay: queue write failed dedupe_key={key}: {e}");
                "err queue-io".to_string()
            }
            Err(e) => {
                eprintln!("surmount-bus-relay: queue task failed dedupe_key={key}: {e}");
                "err queue-io".to_string()
            }
        }
    }

    async fn deliver_until_done(self: Arc<Self>, mut record: QueuedRecord) {
        loop {
            let wait_ms = record
                .next_attempt_unix_ms
                .saturating_sub(unix_now_millis());
            if wait_ms > 0 {
                let wait = Duration::from_millis(u64::try_from(wait_ms).unwrap_or(0));
                tokio::time::sleep(wait).await;
            }
            if self.attempt(&mut record).await != AttemptOutcome::Retry {
                return;
            }
        }
    }

    /// One delivery attempt, with its single journal line and store update.
    pub async fn attempt(self: &Arc<Self>, record: &mut QueuedRecord) -> AttemptOutcome {
        let Some(route) = ({
            let table = self.dynamic.read().await;
            resolve_merged(
                &self.config,
                &table,
                &record.session_id,
                &record.session_title,
            )
        }) else {
            eprintln!(
                "surmount-bus-relay: delivery dedupe_key={} route=none attempt=0 status=none result=dropped",
                record.dedupe_key
            );
            let key = record.dedupe_key.clone();
            self.store_op("complete", &record.dedupe_key, move |store| {
                store.complete(&key)
            })
            .await;
            return AttemptOutcome::Dropped;
        };
        record.attempts = record.attempts.saturating_add(1);
        let key = route.signing_key.as_ref().unwrap_or(&self.key);
        let result = match self.permits.acquire().await {
            Ok(_permit) => self.post(&route.url, &record.body, key).await,
            Err(_) => Err("shutdown"),
        };
        let now_ms = unix_now_millis();
        let delivered = matches!(result, Ok(status) if (200..300).contains(&status));
        let max_age_ms = i64::try_from(self.config.max_retry_ms).unwrap_or(i64::MAX);
        let expired = now_ms.saturating_sub(record.first_seen_unix_ms) >= max_age_ms;
        let outcome = if delivered {
            AttemptOutcome::Delivered
        } else if expired {
            AttemptOutcome::Dead
        } else {
            AttemptOutcome::Retry
        };
        let status = match result {
            Ok(code) => code.to_string(),
            Err(class) => format!("none error={class}"),
        };
        eprintln!(
            "surmount-bus-relay: delivery dedupe_key={} route={} attempt={} status={status} result={}",
            record.dedupe_key,
            route.label,
            record.attempts,
            outcome.as_str()
        );
        match outcome {
            AttemptOutcome::Delivered | AttemptOutcome::Dropped => {
                let key = record.dedupe_key.clone();
                self.store_op("complete", &record.dedupe_key, move |store| {
                    store.complete(&key)
                })
                .await;
            }
            AttemptOutcome::Dead => {
                let dead = record.clone();
                self.store_op("dead", &record.dedupe_key, move |store| {
                    store.mark_dead(&dead)
                })
                .await;
            }
            AttemptOutcome::Retry => {
                let delay = backoff_delay_ms(
                    record.attempts,
                    self.config.retry_base_ms,
                    self.config.retry_cap_ms,
                );
                record.next_attempt_unix_ms =
                    now_ms.saturating_add(i64::try_from(delay).unwrap_or(i64::MAX));
                let pending = record.clone();
                self.store_op("update", &record.dedupe_key, move |store| {
                    store.update(&pending)
                })
                .await;
            }
        }
        outcome
    }

    async fn store_op<F>(self: &Arc<Self>, what: &'static str, dedupe_key: &str, op: F)
    where
        F: FnOnce(&DurableStore) -> io::Result<()> + Send + 'static,
    {
        let relay = Arc::clone(self);
        match tokio::task::spawn_blocking(move || op(&relay.durable)).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                eprintln!("surmount-bus-relay: store {what} failed dedupe_key={dedupe_key}: {e}");
            }
            Err(e) => {
                eprintln!(
                    "surmount-bus-relay: store {what} task failed dedupe_key={dedupe_key}: {e}"
                );
            }
        }
    }

    async fn post(&self, url: &str, body: &str, key: &SigningKey) -> Result<u16, &'static str> {
        let t = u64::try_from(unix_now_secs()).unwrap_or(0);
        let signature = signature_header(key, t, body.as_bytes());
        let mut req = self
            .client
            .post(url)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .header(SIGNATURE_HEADER, signature);
        if let Some(ed) = &self.ed25519 {
            for (name, value) in ed.sign(t, body.as_bytes()).as_pairs() {
                req = req.header(name, value);
            }
        }
        let sent = req.body(body.to_owned()).send().await;
        match sent {
            Ok(response) => Ok(response.status().as_u16()),
            Err(e) if e.is_timeout() => Err("timeout"),
            Err(e) if e.is_connect() => Err("connect"),
            Err(_) => Err("request"),
        }
    }
}
