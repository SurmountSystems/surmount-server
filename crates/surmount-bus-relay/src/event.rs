//! Bus event schema v1: one compact JSON object per line.
//!
//! Fields: `v` (1), `session_id`, `session_title`, `event`
//! (plan_ready | idle | pending_approval | session_end), `state`,
//! `prev_state`, `turn_id`, `plan_path`, `pending_approval`, `ts` (UTC
//! ISO 8601, `Z` only) and `dedupe_key` = `session_id:turn_id:event`.
//! Unknown fields are refused. The line itself is the webhook body, byte
//! for byte, so the signature covers exactly what grok-oss sent.

use std::fmt;

use serde::Deserialize;
use serde_json::Value;

use crate::time::parse_utc_ts;

pub const SCHEMA_VERSION: u64 = 1;
/// Longest accepted line, line ending excluded.
pub const MAX_LINE_BYTES: usize = 64 * 1024;
/// Longest accepted free-text field (title, state, plan path).
pub const MAX_TEXT_BYTES: usize = 4 * 1024;
/// Longest accepted id token (`session_id`, `turn_id`).
pub const MAX_TOKEN_BYTES: usize = 128;
/// Dedupe window. Also the oldest `ts` accepted, so a replay older than the
/// window cannot slip past a pruned dedupe marker.
pub const DEDUPE_WINDOW_SECS: i64 = 7 * 86_400;
/// Largest accepted lead of `ts` over the receiving clock.
pub const MAX_FUTURE_SKEW_SECS: i64 = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    PlanReady,
    Idle,
    PendingApproval,
    SessionEnd,
}

impl EventKind {
    pub const ALL: [EventKind; 4] = [
        EventKind::PlanReady,
        EventKind::Idle,
        EventKind::PendingApproval,
        EventKind::SessionEnd,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            EventKind::PlanReady => "plan_ready",
            EventKind::Idle => "idle",
            EventKind::PendingApproval => "pending_approval",
            EventKind::SessionEnd => "session_end",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == name)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    v: u64,
    session_id: String,
    session_title: String,
    event: EventKind,
    state: String,
    prev_state: String,
    turn_id: String,
    #[serde(default)]
    plan_path: Option<String>,
    #[serde(default)]
    pending_approval: Option<Value>,
    ts: String,
    dedupe_key: String,
}

/// A validated event. `raw` is the exact line (no line ending).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub session_id: String,
    pub session_title: String,
    pub kind: EventKind,
    pub turn_id: String,
    pub ts_unix: i64,
    pub dedupe_key: String,
    pub raw: String,
}

/// Why a line was refused. `reason()` is the token after `err `.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reject {
    Empty,
    TooLong,
    NotUtf8,
    BadJson,
    NotObject,
    BadVersion,
    BadEvent,
    BadSchema,
    BadField(&'static str),
    BadTs,
    StaleTs,
    FutureTs,
    DedupeMismatch,
}

impl Reject {
    pub fn reason(&self) -> String {
        match self {
            Reject::Empty => "empty-line".to_string(),
            Reject::TooLong => "too-long".to_string(),
            Reject::NotUtf8 => "not-utf8".to_string(),
            Reject::BadJson => "bad-json".to_string(),
            Reject::NotObject => "not-object".to_string(),
            Reject::BadVersion => "bad-version".to_string(),
            Reject::BadEvent => "bad-event".to_string(),
            Reject::BadSchema => "bad-schema".to_string(),
            Reject::BadField(name) => format!("bad-field:{name}"),
            Reject::BadTs => "bad-ts".to_string(),
            Reject::StaleTs => "stale-ts".to_string(),
            Reject::FutureTs => "future-ts".to_string(),
            Reject::DedupeMismatch => "dedupe-mismatch".to_string(),
        }
    }
}

impl fmt::Display for Reject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.reason())
    }
}

impl std::error::Error for Reject {}

fn check_token(name: &'static str, value: &str) -> Result<(), Reject> {
    let ok = !value.is_empty()
        && value.len() <= MAX_TOKEN_BYTES
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    if ok {
        Ok(())
    } else {
        Err(Reject::BadField(name))
    }
}

fn check_text(name: &'static str, value: &str, allow_empty: bool) -> Result<(), Reject> {
    let ok = (allow_empty || !value.is_empty())
        && value.len() <= MAX_TEXT_BYTES
        && !value.chars().any(char::is_control);
    if ok {
        Ok(())
    } else {
        Err(Reject::BadField(name))
    }
}

/// Validate one raw input line (a trailing LF or CRLF is dropped).
pub fn validate_bytes(line: &[u8], now_unix: i64) -> Result<Event, Reject> {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    if line.is_empty() {
        return Err(Reject::Empty);
    }
    if line.len() > MAX_LINE_BYTES {
        return Err(Reject::TooLong);
    }
    let text = std::str::from_utf8(line).map_err(|_| Reject::NotUtf8)?;
    validate_line(text, now_unix)
}

/// Validate one line of text with no line ending.
pub fn validate_line(line: &str, now_unix: i64) -> Result<Event, Reject> {
    if line.is_empty() {
        return Err(Reject::Empty);
    }
    if line.len() > MAX_LINE_BYTES {
        return Err(Reject::TooLong);
    }
    let value: Value = serde_json::from_str(line).map_err(|_| Reject::BadJson)?;
    let Some(object) = value.as_object() else {
        return Err(Reject::NotObject);
    };
    if object.get("v").and_then(Value::as_u64) != Some(SCHEMA_VERSION) {
        return Err(Reject::BadVersion);
    }
    match object.get("event").and_then(Value::as_str) {
        Some(name) if EventKind::parse(name).is_some() => {}
        _ => return Err(Reject::BadEvent),
    }
    let wire: Wire = serde_json::from_value(value).map_err(|_| Reject::BadSchema)?;
    if wire.v != SCHEMA_VERSION {
        return Err(Reject::BadVersion);
    }
    check_token("session_id", &wire.session_id)?;
    check_token("turn_id", &wire.turn_id)?;
    check_text("session_title", &wire.session_title, false)?;
    check_text("state", &wire.state, false)?;
    check_text("prev_state", &wire.prev_state, true)?;
    if let Some(path) = &wire.plan_path {
        check_text("plan_path", path, false)?;
    }
    match &wire.pending_approval {
        None | Some(Value::Bool(_)) | Some(Value::Object(_)) => {}
        Some(Value::String(text)) => check_text("pending_approval", text, true)?,
        Some(_) => return Err(Reject::BadField("pending_approval")),
    }
    let ts_unix = parse_utc_ts(&wire.ts).ok_or(Reject::BadTs)?;
    if ts_unix < now_unix - DEDUPE_WINDOW_SECS {
        return Err(Reject::StaleTs);
    }
    if ts_unix > now_unix + MAX_FUTURE_SKEW_SECS {
        return Err(Reject::FutureTs);
    }
    let expected = format!(
        "{}:{}:{}",
        wire.session_id,
        wire.turn_id,
        wire.event.as_str()
    );
    if wire.dedupe_key != expected {
        return Err(Reject::DedupeMismatch);
    }
    Ok(Event {
        session_id: wire.session_id,
        session_title: wire.session_title,
        kind: wire.event,
        turn_id: wire.turn_id,
        ts_unix,
        dedupe_key: wire.dedupe_key,
        raw: line.to_owned(),
    })
}
