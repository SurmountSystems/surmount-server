//! Contract: schema v1 is enforced line by line; every refusal is a short
//! `err <reason>` token.

use serde_json::{Value, json};
use surmount_bus_relay::event::{
    DEDUPE_WINDOW_SECS, EventKind, MAX_LINE_BYTES, validate_bytes, validate_line,
};
use surmount_bus_relay::testing::event_line;
use surmount_bus_relay::time::{format_utc_ts, parse_utc_ts};

/// 2026-12-15T09:00:00Z
const NOW: i64 = 1_797_325_200;

fn good() -> Value {
    serde_json::from_str(&event_line("sess-1", "Server", "turn-7", "plan_ready", NOW))
        .expect("fixture is JSON")
}

fn with(field: &str, value: Value) -> Value {
    let mut event = good();
    event[field] = value;
    event
}

fn without(field: &str) -> Value {
    let mut event = good();
    event.as_object_mut().expect("object").remove(field);
    event
}

fn reason(line: &str) -> String {
    validate_line(line, NOW)
        .expect_err("line must be refused")
        .reason()
}

fn reason_of(value: &Value) -> String {
    reason(&value.to_string())
}

#[test]
fn valid_event_is_accepted_byte_for_byte() {
    let line = event_line("sess-1", "Server", "turn-7", "plan_ready", NOW);
    let event = validate_line(&line, NOW).expect("valid");
    assert_eq!(event.kind, EventKind::PlanReady);
    assert_eq!(event.session_id, "sess-1");
    assert_eq!(event.session_title, "Server");
    assert_eq!(event.turn_id, "turn-7");
    assert_eq!(event.dedupe_key, "sess-1:turn-7:plan_ready");
    assert_eq!(event.ts_unix, NOW);
    assert_eq!(event.raw, line);
}

#[test]
fn every_event_kind_is_accepted() {
    for kind in EventKind::ALL {
        let line = event_line("s", "Server", "t", kind.as_str(), NOW);
        assert_eq!(validate_line(&line, NOW).expect("valid").kind, kind);
    }
}

#[test]
fn optional_shapes_are_accepted() {
    for value in [
        with("pending_approval", json!(true)),
        with("pending_approval", json!({"tool": "shell"})),
        with("pending_approval", json!("approve edit")),
        with("plan_path", json!("plans/hb1.md")),
        with("prev_state", json!("")),
        without("plan_path"),
        without("pending_approval"),
    ] {
        validate_line(&value.to_string(), NOW).expect("accepted");
    }
}

#[test]
fn malformed_lines_are_refused_with_reasons() {
    assert_eq!(reason("{not json"), "bad-json");
    assert_eq!(reason("[1,2]"), "not-object");
    assert_eq!(reason_of(&with("v", json!(2))), "bad-version");
    assert_eq!(reason_of(&without("v")), "bad-version");
    assert_eq!(reason_of(&with("event", json!("bogus"))), "bad-event");
    assert_eq!(reason_of(&with("extra", json!(1))), "bad-schema");
    assert_eq!(reason_of(&without("state")), "bad-schema");
    assert_eq!(reason_of(&with("turn_id", json!(7))), "bad-schema");
    assert_eq!(
        reason_of(&with("session_id", json!(""))),
        "bad-field:session_id"
    );
    assert_eq!(
        reason_of(&with("session_id", json!("a:b"))),
        "bad-field:session_id"
    );
    assert_eq!(
        reason_of(&with("turn_id", json!("t 1"))),
        "bad-field:turn_id"
    );
    assert_eq!(
        reason_of(&with("session_title", json!(""))),
        "bad-field:session_title"
    );
    assert_eq!(
        reason_of(&with("session_title", json!("Ser\u{7}ver"))),
        "bad-field:session_title"
    );
    assert_eq!(reason_of(&with("state", json!("a\nb"))), "bad-field:state");
    assert_eq!(
        reason_of(&with("pending_approval", json!([1]))),
        "bad-field:pending_approval"
    );
    assert_eq!(
        reason_of(&with("dedupe_key", json!("sess-1:turn-8:plan_ready"))),
        "dedupe-mismatch"
    );
    assert_eq!(
        reason_of(&with("ts", json!("2026-12-15 09:00:00Z"))),
        "bad-ts"
    );
    assert_eq!(
        reason_of(&with("ts", json!("2026-12-15T09:00:00+00:00"))),
        "bad-ts"
    );
    assert_eq!(reason_of(&with("ts", json!(NOW))), "bad-schema");
}

#[test]
fn stale_and_future_timestamps_are_refused() {
    let stale = format_utc_ts(NOW - DEDUPE_WINDOW_SECS - 1);
    assert_eq!(reason_of(&with("ts", json!(stale))), "stale-ts");
    let edge = format_utc_ts(NOW - DEDUPE_WINDOW_SECS);
    validate_line(&with("ts", json!(edge)).to_string(), NOW).expect("window edge accepted");
    assert_eq!(
        reason_of(&with("ts", json!(format_utc_ts(NOW + 3_600)))),
        "future-ts"
    );
    validate_line(
        &with("ts", json!(format_utc_ts(NOW + 300))).to_string(),
        NOW,
    )
    .expect("five minutes of skew accepted");
}

#[test]
fn raw_bytes_framing() {
    assert_eq!(
        validate_bytes(b"", NOW).expect_err("empty").reason(),
        "empty-line"
    );
    assert_eq!(
        validate_bytes(b"\r\n", NOW).expect_err("empty").reason(),
        "empty-line"
    );
    assert_eq!(
        validate_bytes(&[0xff, 0xfe], NOW)
            .expect_err("utf8")
            .reason(),
        "not-utf8"
    );
    let long = vec![b' '; MAX_LINE_BYTES + 1];
    assert_eq!(
        validate_bytes(&long, NOW).expect_err("long").reason(),
        "too-long"
    );
    let line = event_line("sess-1", "Server", "turn-7", "idle", NOW);
    let event = validate_bytes(format!("{line}\r\n").as_bytes(), NOW).expect("CRLF accepted");
    assert_eq!(event.raw, line);
}

#[test]
fn utc_timestamp_vectors() {
    assert_eq!(parse_utc_ts("2026-12-15T09:00:00Z"), Some(1_797_325_200));
    assert_eq!(parse_utc_ts("2024-02-29T23:59:59.5Z"), Some(1_709_251_199));
    assert_eq!(parse_utc_ts("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(
        parse_utc_ts("2000-03-01T00:00:00.123456789Z"),
        Some(951_868_800)
    );
    assert_eq!(parse_utc_ts("2023-02-29T00:00:00Z"), None);
    assert_eq!(parse_utc_ts("2026-13-01T00:00:00Z"), None);
    assert_eq!(parse_utc_ts("2026-12-15T24:00:00Z"), None);
    assert_eq!(parse_utc_ts("2026-12-15T09:00:00.Z"), None);
    assert_eq!(parse_utc_ts("2026-12-15T09:00:00.1234567890Z"), None);
    assert_eq!(parse_utc_ts("2026-12-15T09:00:00z"), None);
    for unix in [0, 951_868_800, 1_709_251_199, 1_797_325_200] {
        assert_eq!(parse_utc_ts(&format_utc_ts(unix)), Some(unix));
    }
}
