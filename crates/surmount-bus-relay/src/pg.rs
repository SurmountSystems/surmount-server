//! PostgreSQL 18 store for bus-relay: `bus.seen`, `bus.events`, `bus.dead`,
//! `bus.dynamic_routes`.
//!
//! Admission writes the seen marker and the event row in one transaction.
//! Workers claim with `FOR UPDATE SKIP LOCKED` and a 60-second lease. Dedupe
//! is seven days from first receipt. Retry is 24 hours, then dead. Import
//! reads both hosts' `{queue,seen,dead}` directories and merges seen by
//! earliest first-seen without restarting those windows. Dynamic route
//! secrets stay on disk; only metadata is imported.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;

use postgres::{Client, NoTls, Transaction};
use serde::Deserialize;
use serde_json::json;

use crate::event::{DEDUPE_WINDOW_SECS, Event};
use crate::store::{Admission, QueuedRecord, key_digest};

/// Lease longer than the default 30-second request timeout.
pub const LEASE_MS: i64 = 60_000;
/// Retry window. Matches `maxRetrySeconds = 86400`.
pub const MAX_RETRY_MS: i64 = 86_400_000;
/// Dedupe window in milliseconds (seven days).
pub const DEDUPE_WINDOW_MS: i64 = DEDUPE_WINDOW_SECS * 1_000;

const QUEUE_DIR: &str = "queue";
const SEEN_DIR: &str = "seen";
const DEAD_DIR: &str = "dead";
const DYNAMIC_JSON: &str = "routes/dynamic-routes.json";

const SCHEMA_SQL: &str = r#"
CREATE SCHEMA IF NOT EXISTS bus;

CREATE TABLE IF NOT EXISTS bus.seen (
    dedupe_key TEXT PRIMARY KEY,
    first_seen_unix_ms BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS bus.events (
    id TEXT PRIMARY KEY DEFAULT (gen_random_uuid()::text),
    dedupe_key TEXT NOT NULL UNIQUE,
    session_id TEXT NOT NULL,
    session_title TEXT NOT NULL,
    body TEXT NOT NULL,
    first_seen_unix_ms BIGINT NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    next_attempt_unix_ms BIGINT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('pending', 'leased', 'delivered', 'dead')),
    lease_owner TEXT,
    lease_expiry_unix_ms BIGINT,
    epoch BIGINT NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS bus.dead (
    id TEXT PRIMARY KEY,
    dedupe_key TEXT NOT NULL,
    session_id TEXT NOT NULL,
    session_title TEXT NOT NULL,
    body TEXT NOT NULL,
    first_seen_unix_ms BIGINT NOT NULL,
    attempts INTEGER NOT NULL,
    next_attempt_unix_ms BIGINT NOT NULL,
    failure_reason TEXT NOT NULL,
    original JSONB NOT NULL
);

CREATE TABLE IF NOT EXISTS bus.dynamic_routes (
    kind TEXT NOT NULL CHECK (kind IN ('session_id', 'session_title')),
    key TEXT NOT NULL,
    url TEXT NOT NULL,
    PRIMARY KEY (kind, key)
);

CREATE INDEX IF NOT EXISTS events_claim_idx
    ON bus.events (state, next_attempt_unix_ms, first_seen_unix_ms);
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventState {
    Pending,
    Leased,
    Delivered,
    Dead,
}

impl EventState {
    fn as_str(self) -> &'static str {
        match self {
            EventState::Pending => "pending",
            EventState::Leased => "leased",
            EventState::Delivered => "delivered",
            EventState::Dead => "dead",
        }
    }

    fn parse(text: &str) -> io::Result<Self> {
        match text {
            "pending" => Ok(EventState::Pending),
            "leased" => Ok(EventState::Leased),
            "delivered" => Ok(EventState::Delivered),
            "dead" => Ok(EventState::Dead),
            other => Err(io::Error::other(format!("unknown event state {other}"))),
        }
    }
}

/// One `bus.events` row plus the queue record fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PgEvent {
    pub id: String,
    pub record: QueuedRecord,
    pub state: EventState,
    pub lease_owner: Option<String>,
    pub lease_expiry_unix_ms: Option<i64>,
    pub epoch: i64,
}

/// Counts from importing host directories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ImportReport {
    pub seen: usize,
    pub events: usize,
    pub dead: usize,
    pub routes: usize,
    pub unmatched_seen: usize,
}

/// One `bus.dead` row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeadRow {
    pub id: String,
    pub record: QueuedRecord,
    pub failure_reason: String,
}

/// PostgreSQL 18 client for the bus schema.
pub struct PgStore {
    client: Client,
    conninfo: String,
}

impl PgStore {
    /// Connect and apply the schema. `synchronous_commit` is on.
    pub fn connect(conninfo: &str) -> io::Result<Self> {
        let mut client = Client::connect(conninfo, NoTls).map_err(pg_err)?;
        client
            .batch_execute("SET synchronous_commit = on;")
            .map_err(pg_err)?;
        client.batch_execute(SCHEMA_SQL).map_err(pg_err)?;
        Ok(Self {
            client,
            conninfo: conninfo.to_string(),
        })
    }

    pub fn conninfo(&self) -> &str {
        &self.conninfo
    }

    /// Open a second session against the same cluster (concurrent workers).
    pub fn reconnect(&self) -> io::Result<Self> {
        Self::connect(&self.conninfo)
    }

    pub fn batch_execute(&mut self, sql: &str) -> io::Result<()> {
        self.client.batch_execute(sql).map_err(pg_err)
    }

    /// Admit in one transaction: both seen and event rows, or neither.
    pub fn admit(&mut self, event: &Event, now_ms: i64) -> io::Result<Admission> {
        let mut tx = self.client.transaction().map_err(pg_err)?;
        let admission = admit_in_tx(&mut tx, event, now_ms)?;
        tx.commit().map_err(pg_err)?;
        Ok(admission)
    }

    pub fn get_seen(&mut self, dedupe_key: &str) -> io::Result<Option<i64>> {
        let row = self
            .client
            .query_opt(
                "SELECT first_seen_unix_ms FROM bus.seen WHERE dedupe_key = $1",
                &[&dedupe_key],
            )
            .map_err(pg_err)?;
        Ok(row.map(|row| row.get(0)))
    }

    pub fn get_event(&mut self, dedupe_key: &str) -> io::Result<Option<PgEvent>> {
        let row = self
            .client
            .query_opt(
                "SELECT id, dedupe_key, session_id, session_title, body,
                        first_seen_unix_ms, attempts, next_attempt_unix_ms,
                        state, lease_owner, lease_expiry_unix_ms, epoch
                 FROM bus.events WHERE dedupe_key = $1",
                &[&dedupe_key],
            )
            .map_err(pg_err)?;
        row.map(row_to_event).transpose()
    }

    pub fn count_seen(&mut self) -> io::Result<i64> {
        count(&mut self.client, "SELECT COUNT(*) FROM bus.seen")
    }

    pub fn count_events(&mut self) -> io::Result<i64> {
        count(&mut self.client, "SELECT COUNT(*) FROM bus.events")
    }

    pub fn count_dead(&mut self) -> io::Result<i64> {
        count(&mut self.client, "SELECT COUNT(*) FROM bus.dead")
    }

    pub fn count_routes(&mut self) -> io::Result<i64> {
        count(&mut self.client, "SELECT COUNT(*) FROM bus.dynamic_routes")
    }

    pub fn get_dead(&mut self, dedupe_key: &str) -> io::Result<Option<DeadRow>> {
        let row = self
            .client
            .query_opt(
                "SELECT id, dedupe_key, session_id, session_title, body,
                        first_seen_unix_ms, attempts, next_attempt_unix_ms,
                        failure_reason
                 FROM bus.dead WHERE dedupe_key = $1
                 ORDER BY first_seen_unix_ms ASC
                 LIMIT 1",
                &[&dedupe_key],
            )
            .map_err(pg_err)?;
        Ok(row.map(|row| {
            let attempts: i32 = row.get("attempts");
            DeadRow {
                id: row.get("id"),
                record: QueuedRecord {
                    dedupe_key: row.get("dedupe_key"),
                    session_id: row.get("session_id"),
                    session_title: row.get("session_title"),
                    body: row.get("body"),
                    first_seen_unix_ms: row.get("first_seen_unix_ms"),
                    attempts: u32::try_from(attempts).unwrap_or(0),
                    next_attempt_unix_ms: row.get("next_attempt_unix_ms"),
                },
                failure_reason: row.get("failure_reason"),
            }
        }))
    }

    pub fn list_routes(&mut self) -> io::Result<Vec<(String, String, String)>> {
        let rows = self
            .client
            .query(
                "SELECT kind, key, url FROM bus.dynamic_routes ORDER BY kind, key",
                &[],
            )
            .map_err(pg_err)?;
        Ok(rows
            .iter()
            .map(|row| (row.get(0), row.get(1), row.get(2)))
            .collect())
    }

    /// Live rows. Same SELECT as `list_routes`. HMAC bytes are not a column.
    pub fn load_dynamic_routes(&mut self) -> io::Result<Vec<(String, String, String)>> {
        self.list_routes()
    }

    /// Insert or update `url` for `(kind, key)`. No secret column.
    pub fn upsert_dynamic_route(&mut self, kind: &str, key: &str, url: &str) -> io::Result<()> {
        self.client
            .execute(
                "INSERT INTO bus.dynamic_routes (kind, key, url)
                 VALUES ($1, $2, $3)
                 ON CONFLICT (kind, key) DO UPDATE SET url = EXCLUDED.url",
                &[&kind, &key, &url],
            )
            .map_err(pg_err)?;
        Ok(())
    }

    pub fn delete_dynamic_route(&mut self, kind: &str, key: &str) -> io::Result<()> {
        self.client
            .execute(
                "DELETE FROM bus.dynamic_routes WHERE kind = $1 AND key = $2",
                &[&kind, &key],
            )
            .map_err(pg_err)?;
        Ok(())
    }

    /// Claim one due event. Concurrent workers cannot both hold a valid lease.
    pub fn claim(&mut self, owner: &str, now_ms: i64) -> io::Result<Option<PgEvent>> {
        let expiry = now_ms.saturating_add(LEASE_MS);
        let row = self
            .client
            .query_opt(
                "WITH picked AS (
                     SELECT id FROM bus.events
                     WHERE (state = 'pending' AND next_attempt_unix_ms <= $2)
                        OR (state = 'leased' AND COALESCE(lease_expiry_unix_ms, 0) <= $2)
                     ORDER BY first_seen_unix_ms ASC, id ASC
                     FOR UPDATE SKIP LOCKED
                     LIMIT 1
                 )
                 UPDATE bus.events e
                 SET state = 'leased',
                     lease_owner = $1,
                     lease_expiry_unix_ms = $3,
                     epoch = e.epoch + 1
                 FROM picked
                 WHERE e.id = picked.id
                 RETURNING e.id, e.dedupe_key, e.session_id, e.session_title, e.body,
                           e.first_seen_unix_ms, e.attempts, e.next_attempt_unix_ms,
                           e.state, e.lease_owner, e.lease_expiry_unix_ms, e.epoch",
                &[&owner, &now_ms, &expiry],
            )
            .map_err(pg_err)?;
        row.map(row_to_event).transpose()
    }

    /// Pending and leased rows for daemon resume. Claim happens per attempt.
    pub fn load_pending(&mut self) -> io::Result<Vec<QueuedRecord>> {
        let rows = self
            .client
            .query(
                "SELECT id, dedupe_key, session_id, session_title, body,
                        first_seen_unix_ms, attempts, next_attempt_unix_ms,
                        state, lease_owner, lease_expiry_unix_ms, epoch
                 FROM bus.events
                 WHERE state IN ('pending', 'leased')
                 ORDER BY first_seen_unix_ms ASC, id ASC",
                &[],
            )
            .map_err(pg_err)?;
        let mut records = Vec::with_capacity(rows.len());
        for row in rows {
            records.push(row_to_event(row)?.record);
        }
        Ok(records)
    }

    /// Lease one named due event. Concurrent workers cannot both hold it.
    pub fn claim_dedupe(
        &mut self,
        owner: &str,
        dedupe_key: &str,
        now_ms: i64,
    ) -> io::Result<Option<PgEvent>> {
        let expiry = now_ms.saturating_add(LEASE_MS);
        let row = self
            .client
            .query_opt(
                "UPDATE bus.events e
                 SET state = 'leased',
                     lease_owner = $1,
                     lease_expiry_unix_ms = $3,
                     epoch = e.epoch + 1
                 WHERE e.dedupe_key = $2
                   AND (
                     (e.state = 'pending' AND e.next_attempt_unix_ms <= $4)
                     OR (e.state = 'leased' AND COALESCE(e.lease_expiry_unix_ms, 0) <= $4)
                   )
                 RETURNING e.id, e.dedupe_key, e.session_id, e.session_title, e.body,
                           e.first_seen_unix_ms, e.attempts, e.next_attempt_unix_ms,
                           e.state, e.lease_owner, e.lease_expiry_unix_ms, e.epoch",
                &[&owner, &dedupe_key, &expiry, &now_ms],
            )
            .map_err(pg_err)?;
        row.map(row_to_event).transpose()
    }

    /// Persist attempts and next attempt for the daemon retry path.
    pub fn update_record(&mut self, record: &QueuedRecord) -> io::Result<()> {
        self.client
            .execute(
                "UPDATE bus.events
                 SET attempts = $2,
                     next_attempt_unix_ms = $3,
                     state = 'pending',
                     lease_owner = NULL,
                     lease_expiry_unix_ms = NULL
                 WHERE dedupe_key = $1 AND state IN ('pending', 'leased')",
                &[
                    &record.dedupe_key,
                    &(i32::try_from(record.attempts).unwrap_or(i32::MAX)),
                    &record.next_attempt_unix_ms,
                ],
            )
            .map_err(pg_err)?;
        Ok(())
    }

    /// Persist attempts and next attempt while keeping a valid lease.
    pub fn update_retry(&mut self, event: &PgEvent) -> io::Result<()> {
        let n = self
            .client
            .execute(
                "UPDATE bus.events
                 SET attempts = $2,
                     next_attempt_unix_ms = $3,
                     state = 'pending',
                     lease_owner = NULL,
                     lease_expiry_unix_ms = NULL
                 WHERE id = $1 AND state = 'leased'",
                &[
                    &event.id,
                    &(i32::try_from(event.record.attempts).unwrap_or(i32::MAX)),
                    &event.record.next_attempt_unix_ms,
                ],
            )
            .map_err(pg_err)?;
        if n == 0 {
            return Err(io::Error::other("update_retry missed leased row"));
        }
        Ok(())
    }

    /// Delivered: keep the seen marker, mark the event delivered.
    pub fn complete(&mut self, dedupe_key: &str) -> io::Result<()> {
        self.client
            .execute(
                "UPDATE bus.events
                 SET state = 'delivered',
                     lease_owner = NULL,
                     lease_expiry_unix_ms = NULL
                 WHERE dedupe_key = $1",
                &[&dedupe_key],
            )
            .map_err(pg_err)?;
        Ok(())
    }

    /// Move a row to dead after the 24-hour retry window.
    pub fn mark_dead(&mut self, event: &PgEvent, failure_reason: &str) -> io::Result<()> {
        let mut tx = self.client.transaction().map_err(pg_err)?;
        mark_dead_in_tx(&mut tx, event, failure_reason)?;
        tx.commit().map_err(pg_err)?;
        Ok(())
    }

    /// Events whose age is at least `max_retry_ms` become dead. Age is
    /// `now - first_seen`; import must not reset `first_seen`.
    pub fn expire_retries(&mut self, now_ms: i64, max_retry_ms: i64) -> io::Result<usize> {
        let cutoff = now_ms.saturating_sub(max_retry_ms);
        let mut tx = self.client.transaction().map_err(pg_err)?;
        let rows = tx
            .query(
                "SELECT id, dedupe_key, session_id, session_title, body,
                        first_seen_unix_ms, attempts, next_attempt_unix_ms,
                        state, lease_owner, lease_expiry_unix_ms, epoch
                 FROM bus.events
                 WHERE state IN ('pending', 'leased')
                   AND first_seen_unix_ms <= $1
                 FOR UPDATE",
                &[&cutoff],
            )
            .map_err(pg_err)?;
        let mut moved = 0;
        for row in rows {
            let event = row_to_event(row)?;
            mark_dead_in_tx(&mut tx, &event, "retry-window-exhausted")?;
            moved += 1;
        }
        tx.commit().map_err(pg_err)?;
        Ok(moved)
    }

    /// Drop seen markers (and finished events) older than seven days.
    pub fn prune_seen(&mut self, now_ms: i64) -> io::Result<usize> {
        let cutoff = now_ms.saturating_sub(DEDUPE_WINDOW_MS);
        let mut tx = self.client.transaction().map_err(pg_err)?;
        tx.execute(
            "DELETE FROM bus.dead d
             USING bus.seen s
             WHERE d.dedupe_key = s.dedupe_key
               AND s.first_seen_unix_ms <= $1",
            &[&cutoff],
        )
        .map_err(pg_err)?;
        tx.execute(
            "DELETE FROM bus.events e
             USING bus.seen s
             WHERE e.dedupe_key = s.dedupe_key
               AND s.first_seen_unix_ms <= $1
               AND e.state IN ('delivered', 'dead')",
            &[&cutoff],
        )
        .map_err(pg_err)?;
        let n = tx
            .execute(
                "DELETE FROM bus.seen WHERE first_seen_unix_ms <= $1",
                &[&cutoff],
            )
            .map_err(pg_err)?;
        tx.commit().map_err(pg_err)?;
        Ok(usize::try_from(n).unwrap_or(usize::MAX))
    }

    /// Import `{queue,seen,dead}` and dynamic route metadata from each host
    /// directory. Secrets under `routes/secrets/` are not read. Idempotent.
    pub fn import_all_directories(
        &mut self,
        dirs: &[&Path],
        now_ms: i64,
    ) -> io::Result<ImportReport> {
        let mut tx = self.client.transaction().map_err(pg_err)?;
        let mut report = ImportReport::default();
        let mut records: Vec<Imported> = Vec::new();
        let mut seen_files: Vec<SeenFile> = Vec::new();

        for dir in dirs {
            collect_dir(dir, &mut records, &mut seen_files, &mut report)?;
            report.routes += import_dynamic_routes(&mut tx, dir)?;
        }

        merge_seen_into_records(&mut records, &mut seen_files, now_ms, &mut report);
        for file in &seen_files {
            if !file.matched {
                report.unmatched_seen += 1;
            }
        }

        for item in records {
            if now_ms.saturating_sub(item.record.first_seen_unix_ms) >= DEDUPE_WINDOW_MS {
                continue;
            }
            upsert_imported(&mut tx, &item, &mut report)?;
        }
        tx.commit().map_err(pg_err)?;
        Ok(report)
    }
}

struct Imported {
    record: QueuedRecord,
    dead: bool,
    failure_reason: String,
}

struct SeenFile {
    digest: String,
    first_seen_unix_ms: i64,
    key: Option<String>,
    matched: bool,
}

fn admit_in_tx(tx: &mut Transaction<'_>, event: &Event, now_ms: i64) -> io::Result<Admission> {
    let key = event.dedupe_key.as_str();
    if let Some(row) = tx
        .query_opt(
            "SELECT first_seen_unix_ms FROM bus.seen WHERE dedupe_key = $1",
            &[&key],
        )
        .map_err(pg_err)?
    {
        let first: i64 = row.get(0);
        if now_ms.saturating_sub(first) < DEDUPE_WINDOW_MS {
            return Ok(Admission::Duplicate);
        }
        tx.execute("DELETE FROM bus.dead WHERE dedupe_key = $1", &[&key])
            .map_err(pg_err)?;
        tx.execute("DELETE FROM bus.events WHERE dedupe_key = $1", &[&key])
            .map_err(pg_err)?;
        tx.execute("DELETE FROM bus.seen WHERE dedupe_key = $1", &[&key])
            .map_err(pg_err)?;
    }

    tx.execute(
        "INSERT INTO bus.seen (dedupe_key, first_seen_unix_ms) VALUES ($1, $2)",
        &[&key, &now_ms],
    )
    .map_err(pg_err)?;
    let row = tx
        .query_one(
            "INSERT INTO bus.events (
                 dedupe_key, session_id, session_title, body,
                 first_seen_unix_ms, attempts, next_attempt_unix_ms, state
             ) VALUES ($1, $2, $3, $4, $5, 0, $5, 'pending')
             RETURNING id",
            &[
                &key,
                &event.session_id.as_str(),
                &event.session_title.as_str(),
                &event.raw.as_str(),
                &now_ms,
            ],
        )
        .map_err(pg_err)?;
    let id: String = row.get(0);
    let record = QueuedRecord {
        dedupe_key: event.dedupe_key.clone(),
        session_id: event.session_id.clone(),
        session_title: event.session_title.clone(),
        body: event.raw.clone(),
        first_seen_unix_ms: now_ms,
        attempts: 0,
        next_attempt_unix_ms: now_ms,
    };
    let _ = id;
    Ok(Admission::Queued(record))
}

fn mark_dead_in_tx(
    tx: &mut Transaction<'_>,
    event: &PgEvent,
    failure_reason: &str,
) -> io::Result<()> {
    let original = json!({
        "id": event.id,
        "dedupe_key": event.record.dedupe_key,
        "session_id": event.record.session_id,
        "session_title": event.record.session_title,
        "body": event.record.body,
        "first_seen_unix_ms": event.record.first_seen_unix_ms,
        "attempts": event.record.attempts,
        "next_attempt_unix_ms": event.record.next_attempt_unix_ms,
        "state": event.state.as_str(),
        "epoch": event.epoch,
    });
    let original_text = serde_json::to_string(&original).map_err(io::Error::other)?;
    tx.execute(
        "INSERT INTO bus.dead (
             id, dedupe_key, session_id, session_title, body,
             first_seen_unix_ms, attempts, next_attempt_unix_ms,
             failure_reason, original
         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10::text::jsonb)
         ON CONFLICT (id) DO NOTHING",
        &[
            &event.id,
            &event.record.dedupe_key.as_str(),
            &event.record.session_id.as_str(),
            &event.record.session_title.as_str(),
            &event.record.body.as_str(),
            &event.record.first_seen_unix_ms,
            &(i32::try_from(event.record.attempts).unwrap_or(i32::MAX)),
            &event.record.next_attempt_unix_ms,
            &failure_reason,
            &original_text,
        ],
    )
    .map_err(pg_err)?;
    tx.execute(
        "UPDATE bus.events
         SET state = 'dead',
             lease_owner = NULL,
             lease_expiry_unix_ms = NULL
         WHERE id = $1",
        &[&event.id],
    )
    .map_err(pg_err)?;
    Ok(())
}

fn collect_dir(
    dir: &Path,
    records: &mut Vec<Imported>,
    seen_files: &mut Vec<SeenFile>,
    _report: &mut ImportReport,
) -> io::Result<()> {
    read_record_dir(&dir.join(QUEUE_DIR), false, records)?;
    read_record_dir(&dir.join(DEAD_DIR), true, records)?;
    read_seen_dir(&dir.join(SEEN_DIR), seen_files)?;
    Ok(())
}

fn read_record_dir(path: &Path, dead: bool, records: &mut Vec<Imported>) -> io::Result<()> {
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name.starts_with('.') || !name.ends_with(".json") {
            continue;
        }
        let text = fs::read_to_string(entry.path())?;
        let record: QueuedRecord = match serde_json::from_str(&text) {
            Ok(record) => record,
            Err(e) => {
                eprintln!("surmount-bus-relay: skip unreadable import record {name}: {e}");
                continue;
            }
        };
        merge_imported(
            records,
            Imported {
                record,
                dead,
                failure_reason: if dead {
                    "imported from dead/".to_string()
                } else {
                    "imported from queue/".to_string()
                },
            },
        );
    }
    Ok(())
}

fn merge_imported(records: &mut Vec<Imported>, incoming: Imported) {
    if let Some(existing) = records
        .iter_mut()
        .find(|item| item.record.dedupe_key == incoming.record.dedupe_key)
    {
        existing.record.first_seen_unix_ms = existing
            .record
            .first_seen_unix_ms
            .min(incoming.record.first_seen_unix_ms);
        existing.record.attempts = existing.record.attempts.max(incoming.record.attempts);
        existing.record.next_attempt_unix_ms = existing
            .record
            .next_attempt_unix_ms
            .min(incoming.record.next_attempt_unix_ms);
        if incoming.dead {
            existing.dead = true;
            existing.failure_reason = incoming.failure_reason;
        }
        if existing.record.body.is_empty() {
            existing.record.body = incoming.record.body;
        }
        return;
    }
    records.push(incoming);
}

fn read_seen_dir(path: &Path, seen_files: &mut Vec<SeenFile>) -> io::Result<()> {
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let text = match fs::read_to_string(entry.path()) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        let mut lines = text.lines();
        let Some(first) = lines.next() else {
            continue;
        };
        let Ok(first_seen_unix_ms) = first.trim().parse::<i64>() else {
            continue;
        };
        let key = lines
            .next()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string);
        seen_files.push(SeenFile {
            digest: name.to_string(),
            first_seen_unix_ms,
            key,
            matched: false,
        });
    }
    Ok(())
}

fn merge_seen_into_records(
    records: &mut Vec<Imported>,
    seen_files: &mut [SeenFile],
    now_ms: i64,
    _report: &mut ImportReport,
) {
    for file in seen_files.iter_mut() {
        if now_ms.saturating_sub(file.first_seen_unix_ms) >= DEDUPE_WINDOW_MS {
            file.matched = true;
            continue;
        }
        let key_from_digest = records
            .iter()
            .find(|item| key_digest(&item.record.dedupe_key) == file.digest)
            .map(|item| item.record.dedupe_key.clone());
        let Some(key) = file.key.clone().or(key_from_digest) else {
            continue;
        };
        file.matched = true;
        if let Some(existing) = records
            .iter_mut()
            .find(|item| item.record.dedupe_key == key)
        {
            existing.record.first_seen_unix_ms = existing
                .record
                .first_seen_unix_ms
                .min(file.first_seen_unix_ms);
            continue;
        }
        records.push(Imported {
            record: QueuedRecord {
                dedupe_key: key,
                session_id: String::new(),
                session_title: String::new(),
                body: String::new(),
                first_seen_unix_ms: file.first_seen_unix_ms,
                attempts: 0,
                next_attempt_unix_ms: file.first_seen_unix_ms,
            },
            dead: false,
            failure_reason: String::new(),
        });
    }
}

fn upsert_imported(
    tx: &mut Transaction<'_>,
    item: &Imported,
    report: &mut ImportReport,
) -> io::Result<()> {
    let key = item.record.dedupe_key.as_str();
    let inserted_seen = tx
        .execute(
            "INSERT INTO bus.seen (dedupe_key, first_seen_unix_ms)
             VALUES ($1, $2)
             ON CONFLICT (dedupe_key) DO UPDATE
             SET first_seen_unix_ms = LEAST(bus.seen.first_seen_unix_ms, EXCLUDED.first_seen_unix_ms)",
            &[&key, &item.record.first_seen_unix_ms],
        )
        .map_err(pg_err)?;
    if inserted_seen > 0 {
        report.seen += 1;
    }

    if item.record.body.is_empty() {
        return Ok(());
    }

    let state = if item.dead {
        EventState::Dead
    } else {
        EventState::Pending
    };
    let row = tx
        .query_opt(
            "SELECT id, first_seen_unix_ms, attempts, next_attempt_unix_ms, state
             FROM bus.events WHERE dedupe_key = $1 FOR UPDATE",
            &[&key],
        )
        .map_err(pg_err)?;
    if let Some(row) = row {
        let id: String = row.get(0);
        let first: i64 = row.get(1);
        let attempts: i32 = row.get(2);
        let next: i64 = row.get(3);
        let existing_state: String = row.get(4);
        let merged_first = first.min(item.record.first_seen_unix_ms);
        let merged_attempts = attempts.max(i32::try_from(item.record.attempts).unwrap_or(i32::MAX));
        let merged_next = next.min(item.record.next_attempt_unix_ms);
        let merged_state = if item.dead || existing_state == "dead" {
            "dead"
        } else {
            existing_state.as_str()
        };
        tx.execute(
            "UPDATE bus.events
             SET first_seen_unix_ms = $2,
                 attempts = $3,
                 next_attempt_unix_ms = $4,
                 state = $5
             WHERE id = $1",
            &[
                &id,
                &merged_first,
                &merged_attempts,
                &merged_next,
                &merged_state,
            ],
        )
        .map_err(pg_err)?;
        if item.dead || existing_state == "dead" {
            let event = PgEvent {
                id,
                record: QueuedRecord {
                    first_seen_unix_ms: merged_first,
                    attempts: u32::try_from(merged_attempts).unwrap_or(u32::MAX),
                    next_attempt_unix_ms: merged_next,
                    ..item.record.clone()
                },
                state: EventState::Dead,
                lease_owner: None,
                lease_expiry_unix_ms: None,
                epoch: 0,
            };
            mark_dead_in_tx(tx, &event, &item.failure_reason)?;
            report.dead += 1;
        }
        report.events += 1;
        return Ok(());
    }

    let row = tx
        .query_one(
            "INSERT INTO bus.events (
                 dedupe_key, session_id, session_title, body,
                 first_seen_unix_ms, attempts, next_attempt_unix_ms, state
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             RETURNING id",
            &[
                &key,
                &item.record.session_id.as_str(),
                &item.record.session_title.as_str(),
                &item.record.body.as_str(),
                &item.record.first_seen_unix_ms,
                &(i32::try_from(item.record.attempts).unwrap_or(i32::MAX)),
                &item.record.next_attempt_unix_ms,
                &state.as_str(),
            ],
        )
        .map_err(pg_err)?;
    let id: String = row.get(0);
    report.events += 1;
    if item.dead {
        let event = PgEvent {
            id,
            record: item.record.clone(),
            state: EventState::Dead,
            lease_owner: None,
            lease_expiry_unix_ms: None,
            epoch: 0,
        };
        mark_dead_in_tx(tx, &event, &item.failure_reason)?;
        report.dead += 1;
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
struct DynamicFile {
    #[allow(dead_code)]
    version: u32,
    routes: Vec<FileRoute>,
}

#[derive(Debug, Deserialize)]
struct FileRoute {
    session_id: Option<String>,
    session_title: Option<String>,
    url: String,
}

fn import_dynamic_routes(tx: &mut Transaction<'_>, dir: &Path) -> io::Result<usize> {
    let path = dir.join(DYNAMIC_JSON);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e),
    };
    let file: DynamicFile = match serde_json::from_str(&text) {
        Ok(file) => file,
        Err(e) => {
            eprintln!(
                "surmount-bus-relay: skip unreadable dynamic routes {}: {e}",
                path.display()
            );
            return Ok(0);
        }
    };
    let mut n = 0;
    for route in file.routes {
        let (kind, key) = match exclusive_key(&route.session_id, &route.session_title) {
            Some(pair) => pair,
            None => continue,
        };
        let inserted = tx
            .execute(
                "INSERT INTO bus.dynamic_routes (kind, key, url)
                 VALUES ($1, $2, $3)
                 ON CONFLICT (kind, key) DO NOTHING",
                &[&kind, &key, &route.url],
            )
            .map_err(pg_err)?;
        n += usize::try_from(inserted).unwrap_or(0);
    }
    Ok(n)
}

fn exclusive_key(
    session_id: &Option<String>,
    session_title: &Option<String>,
) -> Option<(&'static str, String)> {
    let id = session_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let title = session_title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    match (id, title) {
        (Some(id), None) => Some(("session_id", id.to_string())),
        (None, Some(title)) => Some(("session_title", title.to_string())),
        _ => None,
    }
}

fn row_to_event(row: postgres::Row) -> io::Result<PgEvent> {
    let attempts: i32 = row.get("attempts");
    Ok(PgEvent {
        id: row.get("id"),
        record: QueuedRecord {
            dedupe_key: row.get("dedupe_key"),
            session_id: row.get("session_id"),
            session_title: row.get("session_title"),
            body: row.get("body"),
            first_seen_unix_ms: row.get("first_seen_unix_ms"),
            attempts: u32::try_from(attempts).unwrap_or(0),
            next_attempt_unix_ms: row.get("next_attempt_unix_ms"),
        },
        state: EventState::parse(&row.get::<_, String>("state"))?,
        lease_owner: row.get("lease_owner"),
        lease_expiry_unix_ms: row.get("lease_expiry_unix_ms"),
        epoch: row.get("epoch"),
    })
}

fn count(client: &mut Client, sql: &str) -> io::Result<i64> {
    let row = client.query_one(sql, &[]).map_err(pg_err)?;
    Ok(row.get(0))
}

fn pg_err(err: postgres::Error) -> io::Error {
    let message = err
        .as_db_error()
        .map(|db| format!("db error: {}", db.message()));
    match message {
        Some(message) => io::Error::other(message),
        None => io::Error::other(err),
    }
}
