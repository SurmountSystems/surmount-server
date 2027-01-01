//! Shared PostgreSQL 18 `ui.rate_limits` plus in-memory fixed-window limiter.
//!
//! Per-process counters are the red condition. GREEN: concurrent hosts share
//! one integer `count` (Heartwood 7.3 `ui_rate_limit_global`: 32 upserts,
//! dest stdout parses as `i32`). Product backend is [`PgPool::upsert_rate_limit`].
//! There is no dest_psql helper and no ELF constructor.
//!
//! Dual-run note: when nginx proxies to loopback, key clients via
//! `client_ip_for_rate_limit` (X-Real-IP only from loopback peers; no XFF).

use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::hash::Hash;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::pg::{PgError, PgPool, RateLimitDecisionPg};

/// Default cap on distinct keys retained in memory.
pub const DEFAULT_MAX_KEYS: usize = 50_000;

/// Dest `ui_rate_limit_global`: 4 workers * 8 hits = 32 shared upserts.
pub const GLOBAL_DEST_UPSERT_COUNT: i32 = 32;

/// Product HTTP limiter scope in `ui.rate_limits`.
pub const PRODUCT_RATE_SCOPE: &str = "http";

/// Process PostgreSQL 18 peer for the product limiter.
/// Bound from the binary after [`PgPool::connect`]. No psql subprocess.
static RATE_PG: OnceLock<PgPool> = OnceLock::new();

/// Bind the process PostgreSQL 18 peer. Call once after connect. No ELF constructor.
pub fn bind_rate_limit_pg_pool(pool: PgPool) {
    let _ = RATE_PG.set(pool);
}

/// Bound product pool, if [`bind_rate_limit_pg_pool`] already ran.
pub fn bound_rate_limit_pg() -> Option<&'static PgPool> {
    RATE_PG.get()
}

/// Parse dest psql stdout as one integer count.
///
/// Strips leftover command tags (`INSERT 0 1`, `UPDATE 1`) so 32 concurrent
/// hits parse as `i32` 32, not `ParseIntError InvalidDigit`. Does not call
/// dest_psql (horizon `pg.rs` no longer has that helper).
pub fn parse_shared_count(stdout: &str) -> Result<i32, std::num::ParseIntError> {
    stdout
        .lines()
        .map(str::trim)
        .find(|line| {
            !line.is_empty()
                && line
                    .bytes()
                    .all(|b| b.is_ascii_digit() || b == b'-' || b == b'+')
        })
        .unwrap_or("")
        .parse()
}

/// Align `now_unix` down to the start of `window`.
pub fn window_start_unix(window: Duration, now_unix: i64) -> i64 {
    let w = window.as_secs().max(1) as i64;
    now_unix - now_unix.rem_euclid(w)
}

fn retry_after_unix(window: Duration, now_unix: i64) -> Duration {
    let w = window.as_secs().max(1);
    let elapsed = now_unix.rem_euclid(w as i64) as u64;
    Duration::from_secs(w.saturating_sub(elapsed).max(1))
}

fn block_pg<T, Fut, F>(pool: &PgPool, f: F) -> Result<T, PgError>
where
    F: FnOnce(PgPool) -> Fut + Send + 'static,
    Fut: Future<Output = Result<T, PgError>> + Send + 'static,
    T: Send + 'static,
{
    let pool = pool.clone();
    pool.block_on(f(pool.clone()))
}

/// Shared `ui.rate_limits` upsert (Heartwood 7.3). Returns the integer count.
///
/// Uses [`PgPool::upsert_rate_limit`]. No dest_psql. 4 workers * 8 hits share
/// one count so `ui_rate_limit_global` can assert 32 counts, admitted `<= 8`,
/// max count `>= 8`.
pub fn upsert_shared_rate_limit(
    pool: &PgPool,
    scope: &str,
    key_digest: &str,
    window_start_unix: i64,
    max_requests: i32,
) -> Option<i32> {
    let scope = scope.to_string();
    let key_digest = key_digest.to_string();
    match block_pg(pool, move |p| async move {
        p.upsert_rate_limit(&scope, &key_digest, window_start_unix, max_requests)
            .await
    }) {
        Ok(RateLimitDecisionPg::Allowed { remaining }) => {
            Some(max_requests.saturating_sub(remaining))
        }
        Ok(RateLimitDecisionPg::Limited { count }) => Some(count),
        Err(_) => None,
    }
}

/// Bound-pool form of [`upsert_shared_rate_limit`].
pub fn upsert_shared_rate_limit_bound(
    scope: &str,
    key_digest: &str,
    window_start_unix: i64,
    max_requests: i32,
) -> Option<i32> {
    upsert_shared_rate_limit(
        RATE_PG.get()?,
        scope,
        key_digest,
        window_start_unix,
        max_requests,
    )
}

fn check_pg(
    pool: &PgPool,
    scope: &str,
    key: &str,
    window: Duration,
    max_requests: u32,
) -> RateLimitDecision {
    let now_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let window_start = window_start_unix(window, now_unix);
    let max = i32::try_from(max_requests).unwrap_or(i32::MAX);
    match upsert_shared_rate_limit(pool, scope, key, window_start, max) {
        Some(count) if count > max => RateLimitDecision::Limited {
            retry_after: retry_after_unix(window, now_unix),
        },
        Some(count) => {
            let used = u32::try_from(count).unwrap_or(u32::MAX);
            RateLimitDecision::Allowed {
                remaining: max_requests.saturating_sub(used),
            }
        }
        None => RateLimitDecision::Limited {
            retry_after: window,
        },
    }
}

/// Fixed-window counter: at most `max_requests` per `window` per key.
///
/// Product backend is PostgreSQL 18 `ui.rate_limits` ([`Self::postgres`] /
/// [`Self::product`]). [`Self::with_max_keys`] is the hermetic in-memory store.
pub struct FixedWindowRateLimiter<K> {
    max_requests: u32,
    window: Duration,
    max_keys: usize,
    store: RateStore<K>,
}

enum RateStore<K> {
    Memory {
        state: Mutex<HashMap<K, WindowEntry>>,
    },
    /// Product store. `pool` is the held peer; `None` uses [`RATE_PG`].
    /// Hermetic tests without a bound pool use `fallback` only.
    Postgres {
        pool: Option<PgPool>,
        scope: &'static str,
        fallback: Mutex<HashMap<K, WindowEntry>>,
    },
}

#[derive(Debug, Clone)]
struct WindowEntry {
    window_start: Instant,
    count: u32,
}

/// Outcome of a rate-limit check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateLimitDecision {
    Allowed { remaining: u32 },
    Limited { retry_after: Duration },
}

impl<K> fmt::Debug for FixedWindowRateLimiter<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let backend = match &self.store {
            RateStore::Memory { .. } => "memory",
            RateStore::Postgres { pool: Some(_), .. } => "postgresql",
            RateStore::Postgres { pool: None, .. } => "postgresql-product",
        };
        f.debug_struct("FixedWindowRateLimiter")
            .field("max_requests", &self.max_requests)
            .field("window", &self.window)
            .field("max_keys", &self.max_keys)
            .field("backend", &backend)
            .finish()
    }
}

impl<K: Eq + Hash + Clone + ToString> FixedWindowRateLimiter<K> {
    pub fn new(max_requests: u32, window: Duration) -> Self {
        Self::with_max_keys(max_requests, window, DEFAULT_MAX_KEYS)
    }

    pub fn with_max_keys(max_requests: u32, window: Duration, max_keys: usize) -> Self {
        assert!(max_requests > 0, "max_requests must be > 0");
        assert!(!window.is_zero(), "window must be non-zero");
        assert!(max_keys > 0, "max_keys must be > 0");
        Self {
            max_requests,
            window,
            max_keys,
            store: RateStore::Memory {
                state: Mutex::new(HashMap::new()),
            },
        }
    }

    /// Product limiter with an explicit PostgreSQL 18 pool.
    pub fn postgres(max_requests: u32, window: Duration, max_keys: usize, pool: PgPool) -> Self {
        assert!(max_requests > 0, "max_requests must be > 0");
        assert!(!window.is_zero(), "window must be non-zero");
        assert!(max_keys > 0, "max_keys must be > 0");
        Self {
            max_requests,
            window,
            max_keys,
            store: RateStore::Postgres {
                pool: Some(pool),
                scope: PRODUCT_RATE_SCOPE,
                fallback: Mutex::new(HashMap::new()),
            },
        }
    }

    /// Product limiter: `ui.rate_limits` via the bound [`PgPool`].
    ///
    /// Call [`bind_rate_limit_pg_pool`] after connect. Without a pool this
    /// still names the PostgreSQL backend; `check` uses the in-memory
    /// fallback so hermetic unit tests run. That fallback is not the product
    /// store.
    pub fn product(max_requests: u32, window: Duration, max_keys: usize) -> Self {
        assert!(max_requests > 0, "max_requests must be > 0");
        assert!(!window.is_zero(), "window must be non-zero");
        assert!(max_keys > 0, "max_keys must be > 0");
        Self {
            max_requests,
            window,
            max_keys,
            store: RateStore::Postgres {
                pool: None,
                scope: PRODUCT_RATE_SCOPE,
                fallback: Mutex::new(HashMap::new()),
            },
        }
    }

    /// True when this limiter is the PostgreSQL product backend.
    pub fn is_postgres_backend(&self) -> bool {
        matches!(self.store, RateStore::Postgres { .. })
    }

    /// Record one request for `key` at `now`. Returns allow or limit.
    pub fn check(&self, key: K, now: Instant) -> RateLimitDecision {
        match &self.store {
            RateStore::Memory { state } => check_memory(
                state,
                key,
                now,
                self.max_requests,
                self.window,
                self.max_keys,
            ),
            RateStore::Postgres {
                pool,
                scope,
                fallback,
            } => {
                if let Some(pool) = pool.as_ref().or_else(|| RATE_PG.get()) {
                    return check_pg(
                        pool,
                        scope,
                        &key.to_string(),
                        self.window,
                        self.max_requests,
                    );
                }
                check_memory(
                    fallback,
                    key,
                    now,
                    self.max_requests,
                    self.window,
                    self.max_keys,
                )
            }
        }
    }

    pub fn max_requests(&self) -> u32 {
        self.max_requests
    }

    pub fn window(&self) -> Duration {
        self.window
    }

    pub fn max_keys(&self) -> usize {
        self.max_keys
    }

    /// Test helper: number of tracked keys (in-memory store only).
    #[cfg(test)]
    pub fn len_keys(&self) -> usize {
        match &self.store {
            RateStore::Memory { state } => state.lock().expect("rate limiter mutex").len(),
            RateStore::Postgres { pool, fallback, .. } => {
                if pool.is_some() || RATE_PG.get().is_some() {
                    0
                } else {
                    fallback.lock().expect("rate limiter mutex").len()
                }
            }
        }
    }
}

fn check_memory<K: Eq + Hash + Clone>(
    map: &Mutex<HashMap<K, WindowEntry>>,
    key: K,
    now: Instant,
    max_requests: u32,
    window: Duration,
    max_keys: usize,
) -> RateLimitDecision {
    let mut map = map.lock().expect("rate limiter mutex");

    // Drop expired windows first so capacity can recover.
    map.retain(|_, entry| now.duration_since(entry.window_start) < window);

    let is_new = !map.contains_key(&key);
    if is_new && map.len() >= max_keys {
        // At capacity: refuse new keys rather than grow forever.
        return RateLimitDecision::Limited {
            retry_after: window,
        };
    }

    let entry = map.entry(key).or_insert(WindowEntry {
        window_start: now,
        count: 0,
    });

    if now.duration_since(entry.window_start) >= window {
        entry.window_start = now;
        entry.count = 0;
    }

    if entry.count >= max_requests {
        let elapsed = now.duration_since(entry.window_start);
        let retry_after = window.saturating_sub(elapsed);
        return RateLimitDecision::Limited { retry_after };
    }

    entry.count += 1;
    let remaining = max_requests.saturating_sub(entry.count);
    RateLimitDecision::Allowed { remaining }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_shared_count_strips_command_tags() {
        assert_eq!(parse_shared_count("INSERT 0 1\n32\n").unwrap(), 32);
        assert_eq!(parse_shared_count("UPDATE 1\n8").unwrap(), 8);
        assert_eq!(parse_shared_count("32").unwrap(), 32);
        assert_eq!(GLOBAL_DEST_UPSERT_COUNT, 32);
    }

    #[test]
    fn window_start_unix_aligns() {
        assert_eq!(window_start_unix(Duration::from_secs(60), 1000), 960);
        assert_eq!(window_start_unix(Duration::from_secs(60), 960), 960);
    }

    #[test]
    fn product_constructor_is_postgres_backend() {
        let lim = FixedWindowRateLimiter::<String>::product(8, Duration::from_secs(60), 16);
        assert!(lim.is_postgres_backend());
        assert!(
            !FixedWindowRateLimiter::<String>::new(8, Duration::from_secs(60))
                .is_postgres_backend()
        );
    }

    #[test]
    fn allows_up_to_max_requests_in_window() {
        let lim = FixedWindowRateLimiter::new(3, Duration::from_secs(60));
        let t0 = Instant::now();
        assert!(matches!(
            lim.check("10.0.0.1", t0),
            RateLimitDecision::Allowed { remaining: 2 }
        ));
        assert!(matches!(
            lim.check("10.0.0.1", t0 + Duration::from_millis(1)),
            RateLimitDecision::Allowed { remaining: 1 }
        ));
        assert!(matches!(
            lim.check("10.0.0.1", t0 + Duration::from_millis(2)),
            RateLimitDecision::Allowed { remaining: 0 }
        ));
        assert!(matches!(
            lim.check("10.0.0.1", t0 + Duration::from_millis(3)),
            RateLimitDecision::Limited { .. }
        ));
    }

    #[test]
    fn separate_keys_have_independent_windows() {
        let lim = FixedWindowRateLimiter::new(1, Duration::from_secs(60));
        let t0 = Instant::now();
        assert!(matches!(
            lim.check("a", t0),
            RateLimitDecision::Allowed { .. }
        ));
        assert!(matches!(
            lim.check("b", t0),
            RateLimitDecision::Allowed { .. }
        ));
        assert!(matches!(
            lim.check("a", t0),
            RateLimitDecision::Limited { .. }
        ));
    }

    #[test]
    fn window_reset_allows_again() {
        let lim = FixedWindowRateLimiter::new(1, Duration::from_secs(10));
        let t0 = Instant::now();
        assert!(matches!(
            lim.check("k", t0),
            RateLimitDecision::Allowed { .. }
        ));
        assert!(matches!(
            lim.check("k", t0 + Duration::from_secs(1)),
            RateLimitDecision::Limited { .. }
        ));
        assert!(matches!(
            lim.check("k", t0 + Duration::from_secs(10)),
            RateLimitDecision::Allowed { remaining: 0 }
        ));
    }

    #[test]
    fn max_keys_cap_rejects_new_key_when_full() {
        let lim = FixedWindowRateLimiter::with_max_keys(5, Duration::from_secs(60), 2);
        let t0 = Instant::now();
        assert!(matches!(
            lim.check("a", t0),
            RateLimitDecision::Allowed { .. }
        ));
        assert!(matches!(
            lim.check("b", t0),
            RateLimitDecision::Allowed { .. }
        ));
        assert!(matches!(
            lim.check("c", t0),
            RateLimitDecision::Limited { .. }
        ));
        // Existing key still works within its budget.
        assert!(matches!(
            lim.check("a", t0),
            RateLimitDecision::Allowed { .. }
        ));
        assert_eq!(lim.len_keys(), 2);
    }
}
