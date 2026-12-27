//! Probe sample store: in-process system of record plus a checksummed spool.
//!
//! PostgreSQL `uptime.probe_samples` (partitioned by day, 30-day retention)
//! is the production system of record. This type is the in-process stand-in
//! used by tests and by the monitor before a database backend is attached.
//! Samples always carry the HA epoch and active slot so status.rs can render
//! them. A local append-only spool (checksummed lines, unique sample id,
//! cap 100_000) buffers writes while the database is down and replays
//! idempotently.
//!
//! Spool codec and SHA-256 stay in this file. PostgreSQL attach lives in
//! `postgres.rs` and is skipped when `database_available` is false.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// Mutual probe over the direct encrypted link.
pub const PATH_DIRECT: &str = "direct";
/// Mutual probe over the restricted probes onion.
pub const PATH_ONION: &str = "onion";
/// Witness probe over public clearnet.
pub const PATH_EXTERNAL_CLEARNET: &str = "external-clearnet";
/// Witness probe over a node's public onion.
pub const PATH_EXTERNAL_ONION: &str = "external-onion";

/// Maximum samples held in the local spool while the database is down.
pub const MAX_SPOOL_SAMPLES: usize = 100_000;
/// Raw sample retention (seconds): 30 days.
pub const SAMPLE_RETENTION_SECS: i64 = 30 * 24 * 3600;
/// Hourly aggregate retention (seconds): 13 months of 30-day months.
pub const HOURLY_RETENTION_SECS: i64 = 13 * 30 * 24 * 3600;

/// Exclusive Unix file lock (libc flock(2) LOCK_EX).
const LOCK_EX: i32 = 2;
/// Linux O_NOFOLLOW so spool and lock opens refuse a symlink.
const O_NOFOLLOW: i32 = 0o400_000;

/// HA fencing epoch recorded on every stored sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Epoch(pub u64);

/// Active blue/green slot recorded on every stored sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SlotColor {
    Blue,
    Green,
}

/// Cluster node identity (frozen names from the HA contracts).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NodeId {
    Surmount1,
    Surmount2,
    Witness,
}

impl NodeId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Surmount1 => "surmount-1",
            Self::Surmount2 => "surmount-2",
            Self::Witness => "surmount-witness",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "surmount-1" => Some(Self::Surmount1),
            "surmount-2" => Some(Self::Surmount2),
            "surmount-witness" => Some(Self::Witness),
            _ => None,
        }
    }
}

impl SlotColor {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Blue => "blue",
            Self::Green => "green",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "blue" => Some(Self::Blue),
            "green" => Some(Self::Green),
            _ => None,
        }
    }
}

/// PostgreSQL `uptime.probe_samples` attach. Dest tests leave this unused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostgresConfig {
    pub socket: PathBuf,
    pub database: String,
    pub schema: String,
    pub table: String,
}

impl Default for PostgresConfig {
    fn default() -> Self {
        Self {
            socket: PathBuf::from("/run/postgresql"),
            database: "surmount".to_string(),
            schema: "uptime".to_string(),
            table: "probe_samples".to_string(),
        }
    }
}

/// SQL identifier charset for schema and table names (no quoting).
pub fn sql_ident(s: &str) -> Result<&str, StoreError> {
    if s.is_empty() || !s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(StoreError::Postgres(format!("invalid SQL identifier {s}")));
    }
    Ok(s)
}

/// Day-partitioned `uptime.probe_samples` plus 13-month hourly aggregates.
pub fn probe_samples_ddl(cfg: &PostgresConfig) -> Result<String, StoreError> {
    let schema = sql_ident(&cfg.schema)?;
    let table = sql_ident(&cfg.table)?;
    Ok(format!(
        "CREATE SCHEMA IF NOT EXISTS {schema};\n\
CREATE TABLE IF NOT EXISTS {schema}.{table} (\n\
  sample_id TEXT NOT NULL,\n\
  observer TEXT NOT NULL,\n\
  node TEXT NOT NULL,\n\
  service TEXT NOT NULL,\n\
  path TEXT NOT NULL,\n\
  observed_at TIMESTAMPTZ NOT NULL,\n\
  ok BOOLEAN NOT NULL,\n\
  latency_ms INTEGER NOT NULL,\n\
  epoch BIGINT NOT NULL,\n\
  slot TEXT NOT NULL,\n\
  detail TEXT,\n\
  PRIMARY KEY (sample_id, observed_at)\n\
) PARTITION BY RANGE (observed_at);\n\
CREATE TABLE IF NOT EXISTS {schema}.probe_hourly (\n\
  hour_start TIMESTAMPTZ NOT NULL,\n\
  node TEXT NOT NULL,\n\
  service TEXT NOT NULL,\n\
  path TEXT NOT NULL,\n\
  ok BIGINT NOT NULL,\n\
  fail BIGINT NOT NULL,\n\
  latency_ms_sum BIGINT NOT NULL,\n\
  PRIMARY KEY (hour_start, node, service, path)\n\
);\n"
    ))
}

/// One UTC day partition covering `observed_at`.
pub fn day_partition_ddl(cfg: &PostgresConfig, observed_at: i64) -> Result<String, StoreError> {
    let schema = sql_ident(&cfg.schema)?;
    let table = sql_ident(&cfg.table)?;
    let day = observed_at.div_euclid(86_400);
    let start = day.saturating_mul(86_400);
    let end = start.saturating_add(86_400);
    let name = format!("{table}_{}", day.max(0));
    let _ = sql_ident(&name)?;
    Ok(format!(
        "CREATE TABLE IF NOT EXISTS {schema}.{name} PARTITION OF {schema}.{table} \
FOR VALUES FROM (to_timestamp({start})) TO (to_timestamp({end}));"
    ))
}

/// Drop raw day partitions older than 30 days; trim hourly rows older than 13 months.
pub fn retention_sql(cfg: &PostgresConfig, now: i64) -> Result<String, StoreError> {
    let schema = sql_ident(&cfg.schema)?;
    let raw_cut = now.saturating_sub(SAMPLE_RETENTION_SECS);
    let hour_cut = now.saturating_sub(HOURLY_RETENTION_SECS);
    Ok(format!(
        "DELETE FROM {schema}.probe_hourly WHERE hour_start < to_timestamp({hour_cut});\n\
-- raw partitions older than to_timestamp({raw_cut}) are dropped by the monitor"
    ))
}

/// One probe observation. Epoch and slot are required at record time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProbeSample {
    pub sample_id: String,
    pub observer: String,
    pub node: NodeId,
    pub service: String,
    pub path: String,
    pub observed_at: i64,
    pub ok: bool,
    pub latency_ms: u32,
    pub epoch: Option<Epoch>,
    pub slot: Option<SlotColor>,
    pub detail: Option<String>,
}

/// Result of attempting to record one sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordOutcome {
    Stored,
    Spooled,
    Duplicate,
}

/// Counts from an idempotent spool replay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReplayReport {
    pub applied: usize,
    pub duplicates: usize,
    pub checksum_failures: usize,
    pub parse_failures: usize,
}

/// Hourly roll-up retained for 13 months.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HourAggregate {
    pub hour_start: i64,
    pub node: NodeId,
    pub service: String,
    pub path: String,
    pub ok: u64,
    pub fail: u64,
    pub latency_ms_sum: u64,
}

/// Store errors. Missing epoch or slot is refused so status.rs can render HA.
#[derive(Debug)]
pub enum StoreError {
    MissingEpoch,
    MissingSlot,
    MissingSampleId,
    SpoolFull,
    Checksum,
    Io(io::Error),
    Json(String),
    Postgres(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::MissingEpoch => write!(f, "probe sample omitted HA epoch"),
            StoreError::MissingSlot => write!(f, "probe sample omitted active slot"),
            StoreError::MissingSampleId => write!(f, "probe sample omitted sample_id"),
            StoreError::SpoolFull => write!(f, "uptime spool is at {MAX_SPOOL_SAMPLES} samples"),
            StoreError::Checksum => write!(f, "uptime spool checksum mismatch"),
            StoreError::Io(e) => write!(f, "uptime store io: {e}"),
            StoreError::Json(e) => write!(f, "uptime store json: {e}"),
            StoreError::Postgres(e) => write!(f, "uptime postgres: {e}"),
        }
    }
}

impl std::error::Error for StoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            StoreError::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for StoreError {
    fn from(e: io::Error) -> Self {
        StoreError::Io(e)
    }
}

/// In-process samples plus optional checksummed spool.
pub struct SampleStore {
    db_available: bool,
    samples: BTreeMap<String, ProbeSample>,
    hourly: BTreeMap<HourKey, HourAggregate>,
    spool_path: Option<PathBuf>,
    spool_ids: BTreeSet<String>,
    spool_len: usize,
    postgres: Option<PostgresConfig>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct HourKey {
    hour_start: i64,
    node: NodeId,
    service: String,
    path: String,
}

/// Lock file beside the spool. Exclusive Unix file lock (libc flock(2)).
pub fn spool_lock_path(spool: &Path) -> PathBuf {
    let mut lock = spool.to_path_buf();
    let name = spool
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("spool.jsonl");
    lock.set_file_name(format!("{name}.lock"));
    lock
}

impl SampleStore {
    /// Empty in-memory system of record. No spool.
    pub fn memory() -> Self {
        Self {
            db_available: true,
            samples: BTreeMap::new(),
            hourly: BTreeMap::new(),
            spool_path: None,
            spool_ids: BTreeSet::new(),
            spool_len: 0,
            postgres: None,
        }
    }

    /// In-memory system of record plus a checksummed append-only spool.
    pub fn with_spool(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        let spool_path = path.as_ref().to_path_buf();
        if let Some(parent) = spool_path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(parent)?;
            }
        }
        let mut store = Self {
            db_available: true,
            samples: BTreeMap::new(),
            hourly: BTreeMap::new(),
            spool_path: Some(spool_path),
            spool_ids: BTreeSet::new(),
            spool_len: 0,
            postgres: None,
        };
        store.reload_spool_index()?;
        Ok(store)
    }

    pub fn attach_postgres(&mut self, cfg: PostgresConfig) {
        self.postgres = Some(cfg);
    }

    pub fn postgres_config(&self) -> Option<&PostgresConfig> {
        self.postgres.as_ref()
    }

    pub fn set_database_available(&mut self, available: bool) {
        self.db_available = available;
    }

    pub fn database_available(&self) -> bool {
        self.db_available
    }

    /// Record one sample. Refuses a missing epoch, slot, or sample_id.
    pub fn record(&mut self, sample: ProbeSample) -> Result<RecordOutcome, StoreError> {
        if sample.sample_id.is_empty() {
            return Err(StoreError::MissingSampleId);
        }
        if sample.epoch.is_none() {
            return Err(StoreError::MissingEpoch);
        }
        if sample.slot.is_none() {
            return Err(StoreError::MissingSlot);
        }
        if self.samples.contains_key(&sample.sample_id) {
            return Ok(RecordOutcome::Duplicate);
        }
        if self.db_available {
            self.insert_stored(sample);
            return Ok(RecordOutcome::Stored);
        }
        if self.spool_ids.contains(&sample.sample_id) {
            return Ok(RecordOutcome::Duplicate);
        }
        self.append_spool(&sample)?;
        Ok(RecordOutcome::Spooled)
    }

    pub fn get(&self, sample_id: &str) -> Option<&ProbeSample> {
        self.samples.get(sample_id)
    }

    pub fn samples(&self) -> Vec<ProbeSample> {
        self.samples.values().cloned().collect()
    }

    pub fn hourly_aggregates(&self) -> Vec<HourAggregate> {
        self.hourly.values().cloned().collect()
    }

    /// Replay the spool into the system of record. Duplicate sample ids skip.
    pub fn replay_spool(&mut self) -> Result<ReplayReport, StoreError> {
        let Some(path) = self.spool_path.clone() else {
            return Ok(ReplayReport::default());
        };
        if !path.exists() {
            return Ok(ReplayReport::default());
        }
        let _lock = exclusive_lock(&spool_lock_path(&path))?;
        let file = open_nofollow(&path, false)?;
        let reader = BufReader::new(file);
        let mut report = ReplayReport::default();
        for line in reader.lines() {
            let line = line?;
            if line.is_empty() {
                continue;
            }
            match parse_spool_line(&line) {
                Err(StoreError::Checksum) => {
                    report.checksum_failures += 1;
                }
                Err(StoreError::Json(_)) => {
                    report.parse_failures += 1;
                }
                Err(e) => return Err(e),
                Ok(sample) => {
                    if self.samples.contains_key(&sample.sample_id) {
                        report.duplicates += 1;
                        continue;
                    }
                    if sample.epoch.is_none() || sample.slot.is_none() {
                        report.parse_failures += 1;
                        continue;
                    }
                    self.insert_stored(sample);
                    report.applied += 1;
                }
            }
        }
        Ok(report)
    }

    /// Drop raw samples older than 30 days and hourly rows older than 13 months.
    pub fn prune(&mut self, now: i64) {
        let sample_cut = now.saturating_sub(SAMPLE_RETENTION_SECS);
        self.samples.retain(|_, s| s.observed_at >= sample_cut);
        let hour_cut = now.saturating_sub(HOURLY_RETENTION_SECS);
        self.hourly.retain(|_, h| h.hour_start >= hour_cut);
    }

    fn insert_stored(&mut self, sample: ProbeSample) {
        self.update_hourly(&sample);
        self.samples.insert(sample.sample_id.clone(), sample);
    }

    fn update_hourly(&mut self, sample: &ProbeSample) {
        let hour_start = sample.observed_at.div_euclid(3600) * 3600;
        let key = HourKey {
            hour_start,
            node: sample.node,
            service: sample.service.clone(),
            path: sample.path.clone(),
        };
        let row = self.hourly.entry(key).or_insert_with(|| HourAggregate {
            hour_start,
            node: sample.node,
            service: sample.service.clone(),
            path: sample.path.clone(),
            ok: 0,
            fail: 0,
            latency_ms_sum: 0,
        });
        if sample.ok {
            row.ok = row.ok.saturating_add(1);
        } else {
            row.fail = row.fail.saturating_add(1);
        }
        row.latency_ms_sum = row
            .latency_ms_sum
            .saturating_add(u64::from(sample.latency_ms));
    }

    fn append_spool(&mut self, sample: &ProbeSample) -> Result<(), StoreError> {
        let Some(path) = self.spool_path.clone() else {
            return Err(StoreError::Io(io::Error::other(
                "database unavailable and no spool path",
            )));
        };
        let _lock = exclusive_lock(&spool_lock_path(&path))?;
        if self.spool_len >= MAX_SPOOL_SAMPLES {
            return Err(StoreError::SpoolFull);
        }
        let payload = encode_sample(sample);
        let line = format!("{} {payload}\n", sha256_hex(payload.as_bytes()));
        let mut file = open_nofollow_append(&path)?;
        file.write_all(line.as_bytes())?;
        file.sync_all()?;
        self.spool_ids.insert(sample.sample_id.clone());
        self.spool_len += 1;
        Ok(())
    }

    fn reload_spool_index(&mut self) -> Result<(), StoreError> {
        let Some(path) = self.spool_path.clone() else {
            return Ok(());
        };
        if !path.exists() {
            return Ok(());
        }
        let _lock = exclusive_lock(&spool_lock_path(&path))?;
        let file = open_nofollow(&path, false)?;
        let reader = BufReader::new(file);
        self.spool_ids.clear();
        self.spool_len = 0;
        for line in reader.lines() {
            let line = line?;
            if line.is_empty() {
                continue;
            }
            self.spool_len += 1;
            if let Ok(sample) = parse_spool_line(&line) {
                self.spool_ids.insert(sample.sample_id);
            }
        }
        Ok(())
    }
}

fn parse_spool_line(line: &str) -> Result<ProbeSample, StoreError> {
    let (hex, json) = line.split_once(' ').ok_or(StoreError::Checksum)?;
    if hex.len() != 64 {
        return Err(StoreError::Checksum);
    }
    let digest = sha256_hex(json.as_bytes());
    if digest != hex {
        return Err(StoreError::Checksum);
    }
    decode_sample(json)
}

fn encode_sample(sample: &ProbeSample) -> String {
    let mut out = String::from("{");
    push_str(&mut out, "sample_id", &sample.sample_id, true);
    push_str(&mut out, "observer", &sample.observer, false);
    push_str(&mut out, "node", sample.node.as_str(), false);
    push_str(&mut out, "service", &sample.service, false);
    push_str(&mut out, "path", &sample.path, false);
    push_i64(&mut out, "observed_at", sample.observed_at);
    push_bool(&mut out, "ok", sample.ok);
    push_u32(&mut out, "latency_ms", sample.latency_ms);
    match sample.epoch {
        Some(Epoch(n)) => push_u64(&mut out, "epoch", n),
        None => push_null(&mut out, "epoch"),
    }
    match sample.slot {
        Some(slot) => push_str(&mut out, "slot", slot.as_str(), false),
        None => push_null(&mut out, "slot"),
    }
    match sample.detail.as_deref() {
        Some(detail) => push_str(&mut out, "detail", detail, false),
        None => push_null(&mut out, "detail"),
    }
    out.push('}');
    out
}

fn push_str(out: &mut String, key: &str, value: &str, first: bool) {
    if !first {
        out.push(',');
    }
    out.push('"');
    out.push_str(key);
    out.push_str("\":");
    push_json_string(out, value);
}

fn push_null(out: &mut String, key: &str) {
    out.push(',');
    out.push('"');
    out.push_str(key);
    out.push_str("\":null");
}

fn push_bool(out: &mut String, key: &str, value: bool) {
    out.push(',');
    out.push('"');
    out.push_str(key);
    out.push_str(if value { "\":true" } else { "\":false" });
}

fn push_i64(out: &mut String, key: &str, value: i64) {
    out.push(',');
    out.push('"');
    out.push_str(key);
    out.push_str("\":");
    out.push_str(&value.to_string());
}

fn push_u32(out: &mut String, key: &str, value: u32) {
    out.push(',');
    out.push('"');
    out.push_str(key);
    out.push_str("\":");
    out.push_str(&value.to_string());
}

fn push_u64(out: &mut String, key: &str, value: u64) {
    out.push(',');
    out.push('"');
    out.push_str(key);
    out.push_str("\":");
    out.push_str(&value.to_string());
}

fn push_json_string(out: &mut String, value: &str) {
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let code = u32::from(c);
                out.push_str(&format!("\\u{code:04x}"));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

enum JsonVal {
    Null,
    Bool(bool),
    Number(i64),
    String(String),
}

fn decode_sample(json: &str) -> Result<ProbeSample, StoreError> {
    let fields = parse_object(json)?;
    let sample_id = take_string(&fields, "sample_id")?;
    let observer = take_string(&fields, "observer")?;
    let node = NodeId::from_str(&take_string(&fields, "node")?)
        .ok_or_else(|| StoreError::Json("unknown node".into()))?;
    let service = take_string(&fields, "service")?;
    let path = take_string(&fields, "path")?;
    let observed_at = take_i64(&fields, "observed_at")?;
    let ok = take_bool(&fields, "ok")?;
    let latency_ms = take_u32(&fields, "latency_ms")?;
    let epoch = take_optional_u64(&fields, "epoch")?.map(Epoch);
    let slot = match fields.get("slot") {
        None | Some(JsonVal::Null) => None,
        Some(JsonVal::String(s)) => {
            Some(SlotColor::from_str(s).ok_or_else(|| StoreError::Json("unknown slot".into()))?)
        }
        Some(_) => return Err(StoreError::Json("slot must be a string or null".into())),
    };
    let detail = match fields.get("detail") {
        None | Some(JsonVal::Null) => None,
        Some(JsonVal::String(s)) => Some(s.clone()),
        Some(_) => return Err(StoreError::Json("detail must be a string or null".into())),
    };
    Ok(ProbeSample {
        sample_id,
        observer,
        node,
        service,
        path,
        observed_at,
        ok,
        latency_ms,
        epoch,
        slot,
        detail,
    })
}

fn take_string(fields: &BTreeMap<String, JsonVal>, key: &str) -> Result<String, StoreError> {
    match fields.get(key) {
        Some(JsonVal::String(s)) => Ok(s.clone()),
        Some(_) => Err(StoreError::Json(format!("{key} must be a string"))),
        None => Err(StoreError::Json(format!("missing {key}"))),
    }
}

fn take_i64(fields: &BTreeMap<String, JsonVal>, key: &str) -> Result<i64, StoreError> {
    match fields.get(key) {
        Some(JsonVal::Number(n)) => Ok(*n),
        Some(_) => Err(StoreError::Json(format!("{key} must be a number"))),
        None => Err(StoreError::Json(format!("missing {key}"))),
    }
}

fn take_u32(fields: &BTreeMap<String, JsonVal>, key: &str) -> Result<u32, StoreError> {
    let n = take_i64(fields, key)?;
    u32::try_from(n).map_err(|_| StoreError::Json(format!("{key} out of u32 range")))
}

fn take_bool(fields: &BTreeMap<String, JsonVal>, key: &str) -> Result<bool, StoreError> {
    match fields.get(key) {
        Some(JsonVal::Bool(b)) => Ok(*b),
        Some(_) => Err(StoreError::Json(format!("{key} must be a bool"))),
        None => Err(StoreError::Json(format!("missing {key}"))),
    }
}

fn take_optional_u64(
    fields: &BTreeMap<String, JsonVal>,
    key: &str,
) -> Result<Option<u64>, StoreError> {
    match fields.get(key) {
        None | Some(JsonVal::Null) => Ok(None),
        Some(JsonVal::Number(n)) if *n >= 0 => Ok(Some(*n as u64)),
        Some(JsonVal::Number(_)) => Err(StoreError::Json(format!("{key} must be unsigned"))),
        Some(_) => Err(StoreError::Json(format!("{key} must be a number or null"))),
    }
}

fn parse_object(input: &str) -> Result<BTreeMap<String, JsonVal>, StoreError> {
    let mut p = Parser {
        bytes: input.as_bytes(),
        i: 0,
    };
    p.skip_ws();
    p.expect(b'{')?;
    let mut fields = BTreeMap::new();
    p.skip_ws();
    if p.peek() == Some(b'}') {
        p.i += 1;
        p.skip_ws();
        if p.i != p.bytes.len() {
            return Err(StoreError::Json("trailing json".into()));
        }
        return Ok(fields);
    }
    loop {
        p.skip_ws();
        let key = p.parse_string()?;
        p.skip_ws();
        p.expect(b':')?;
        p.skip_ws();
        let value = p.parse_value()?;
        if fields.insert(key.clone(), value).is_some() {
            return Err(StoreError::Json(format!("duplicate key {key}")));
        }
        p.skip_ws();
        match p.peek() {
            Some(b',') => {
                p.i += 1;
            }
            Some(b'}') => {
                p.i += 1;
                break;
            }
            _ => return Err(StoreError::Json("expected comma or object end".into())),
        }
    }
    p.skip_ws();
    if p.i != p.bytes.len() {
        return Err(StoreError::Json("trailing json".into()));
    }
    Ok(fields)
}

struct Parser<'a> {
    bytes: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.i).copied()
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.i += 1;
        }
    }

    fn expect(&mut self, b: u8) -> Result<(), StoreError> {
        if self.peek() == Some(b) {
            self.i += 1;
            Ok(())
        } else {
            Err(StoreError::Json(format!("expected {}", b as char)))
        }
    }

    fn parse_value(&mut self) -> Result<JsonVal, StoreError> {
        match self.peek() {
            Some(b'"') => Ok(JsonVal::String(self.parse_string()?)),
            Some(b't') => {
                self.parse_ident(b"true")?;
                Ok(JsonVal::Bool(true))
            }
            Some(b'f') => {
                self.parse_ident(b"false")?;
                Ok(JsonVal::Bool(false))
            }
            Some(b'n') => {
                self.parse_ident(b"null")?;
                Ok(JsonVal::Null)
            }
            Some(b'-' | b'0'..=b'9') => Ok(JsonVal::Number(self.parse_number()?)),
            _ => Err(StoreError::Json("expected json value".into())),
        }
    }

    fn parse_ident(&mut self, ident: &[u8]) -> Result<(), StoreError> {
        if self.bytes.get(self.i..self.i + ident.len()) == Some(ident) {
            self.i += ident.len();
            Ok(())
        } else {
            Err(StoreError::Json("invalid json ident".into()))
        }
    }

    fn parse_number(&mut self) -> Result<i64, StoreError> {
        let start = self.i;
        if self.peek() == Some(b'-') {
            self.i += 1;
        }
        let digits_at = self.i;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.i += 1;
        }
        if self.i == digits_at {
            return Err(StoreError::Json("invalid number".into()));
        }
        let s = std::str::from_utf8(&self.bytes[start..self.i])
            .map_err(|e| StoreError::Json(e.to_string()))?;
        s.parse::<i64>()
            .map_err(|e| StoreError::Json(e.to_string()))
    }

    fn parse_string(&mut self) -> Result<String, StoreError> {
        self.expect(b'"')?;
        let mut out = String::new();
        loop {
            match self.peek() {
                None => return Err(StoreError::Json("unterminated string".into())),
                Some(b'"') => {
                    self.i += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.i += 1;
                    match self.peek() {
                        Some(b'"') => out.push('"'),
                        Some(b'\\') => out.push('\\'),
                        Some(b'n') => out.push('\n'),
                        Some(b'r') => out.push('\r'),
                        Some(b't') => out.push('\t'),
                        Some(b'u') => {
                            self.i += 1;
                            let hex = self
                                .bytes
                                .get(self.i..self.i + 4)
                                .ok_or_else(|| StoreError::Json("short unicode escape".into()))?;
                            let hex = std::str::from_utf8(hex)
                                .map_err(|e| StoreError::Json(e.to_string()))?;
                            let code = u32::from_str_radix(hex, 16)
                                .map_err(|e| StoreError::Json(e.to_string()))?;
                            let ch = char::from_u32(code)
                                .ok_or_else(|| StoreError::Json("invalid unicode".into()))?;
                            out.push(ch);
                            self.i += 3;
                        }
                        _ => return Err(StoreError::Json("invalid escape".into())),
                    }
                    self.i += 1;
                }
                Some(b) => {
                    out.push(b as char);
                    self.i += 1;
                }
            }
        }
    }
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    to_hex(&sha256(bytes))
}

fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a_2f98,
        0x7137_4491,
        0xb5c0_fbcf,
        0xe9b5_dba5,
        0x3956_c25b,
        0x59f1_11f1,
        0x923f_82a4,
        0xab1c_5ed5,
        0xd807_aa98,
        0x1283_5b01,
        0x2431_85be,
        0x550c_7dc3,
        0x72be_5d74,
        0x80de_b1fe,
        0x9bdc_06a7,
        0xc19b_f174,
        0xe49b_69c1,
        0xefbe_4786,
        0x0fc1_9dc6,
        0x240c_a1cc,
        0x2de9_2c6f,
        0x4a74_84aa,
        0x5cb0_a9dc,
        0x76f9_88da,
        0x983e_5152,
        0xa831_c66d,
        0xb003_27c8,
        0xbf59_7fc7,
        0xc6e0_0bf3,
        0xd5a7_9147,
        0x06ca_6351,
        0x1429_2967,
        0x27b7_0a85,
        0x2e1b_2138,
        0x4d2c_6dfc,
        0x5338_0d13,
        0x650a_7354,
        0x766a_0abb,
        0x81c2_c92e,
        0x9272_2c85,
        0xa2bf_e8a1,
        0xa81a_664b,
        0xc24b_8b70,
        0xc76c_51a3,
        0xd192_e819,
        0xd699_0624,
        0xf40e_3585,
        0x106a_a070,
        0x19a4_c116,
        0x1e37_6c08,
        0x2748_774c,
        0x34b0_bcb5,
        0x391c_0cb3,
        0x4ed8_aa4a,
        0x5b9c_ca4f,
        0x682e_6ff3,
        0x748f_82ee,
        0x78a5_636f,
        0x84c8_7814,
        0x8cc7_0208,
        0x90be_fffa,
        0xa450_6ceb,
        0xbef9_a3f7,
        0xc671_78f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];
    let bit_len = (data.len() as u64).saturating_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in w.iter_mut().enumerate().take(16) {
            let o = i * 4;
            *word = u32::from_be_bytes([chunk[o], chunk[o + 1], chunk[o + 2], chunk[o + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut hh = h[7];
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, v) in h.iter().enumerate() {
        out[i * 4..(i + 1) * 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

struct FileLock {
    _file: File,
}

fn exclusive_lock(path: &Path) -> Result<FileLock, StoreError> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .mode(0o600)
        .custom_flags(O_NOFOLLOW)
        .open(path)?;
    // Exclusive Unix file lock on the spool lock file (libc flock(2)).
    let rc = unsafe { flock(file.as_raw_fd(), LOCK_EX) };
    if rc != 0 {
        return Err(StoreError::Io(io::Error::last_os_error()));
    }
    Ok(FileLock { _file: file })
}

fn open_nofollow(path: &Path, create: bool) -> Result<File, StoreError> {
    let mut opts = OpenOptions::new();
    opts.read(true).custom_flags(O_NOFOLLOW);
    if create {
        opts.create(true).write(true).mode(0o600);
    }
    Ok(opts.open(path)?)
}

fn open_nofollow_append(path: &Path) -> Result<File, StoreError> {
    Ok(OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .custom_flags(O_NOFOLLOW)
        .open(path)?)
}

unsafe extern "C" {
    fn flock(fd: i32, operation: i32) -> i32;
}
