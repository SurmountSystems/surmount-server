//! Contract: `ok <dedupe_key>` only after the event is durably queued. A
//! failed queue write answers `err queue-io`, never ok, and every input line
//! gets exactly one answer even when the relay is down.

use std::fs;
use std::io;
use std::os::unix::net::UnixStream;
use std::time::Duration;

use surmount_bus_relay::event::MAX_LINE_BYTES;
use surmount_bus_relay::ingest::IngestStatus;
use surmount_bus_relay::relay::Relay;
use surmount_bus_relay::store::QueuedRecord;
use surmount_bus_relay::testing::{
    MockReceiver, TempDir, event_line, ingest_lines, relay_config, start_relay, test_key,
    title_route,
};
use surmount_bus_relay::time::unix_now_secs;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ok_arrives_with_queue_record_and_marker_on_disk() {
    let dir = TempDir::new("ack").expect("temp dir");
    // The receiver always fails and retries are a minute apart, so the queue
    // record cannot be delivered away before it is inspected.
    let receiver = MockReceiver::start(Vec::new(), 500).expect("receiver");
    let mut config = relay_config(
        &dir.path().join("state"),
        vec![title_route("Server", receiver.url("/hook"))],
        None,
    );
    config.retry_base_ms = 60_000;
    config.retry_cap_ms = 60_000;
    let socket = dir.path().join("ingest.sock");
    let relay = start_relay(config, test_key().expect("key"), &socket)
        .await
        .expect("relay");
    let line = event_line("sess-1", "Server", "turn-1", "plan_ready", unix_now_secs());
    let (replies, status) = ingest_lines(&socket, format!("{line}\n"))
        .await
        .expect("ingest");
    assert_eq!(replies, vec!["ok sess-1:turn-1:plan_ready"]);
    assert_eq!(status, IngestStatus::AllAnswered);

    let key = "sess-1:turn-1:plan_ready";
    let text = fs::read_to_string(relay.store().queue_path(key)).expect("queue record exists");
    let record: QueuedRecord = serde_json::from_str(&text).expect("queue record parses");
    assert_eq!(record.body, line);
    assert_eq!(record.dedupe_key, key);
    assert!(relay.store().seen_path(key).is_file());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn failed_queue_write_answers_err_not_ok() {
    let dir = TempDir::new("ack-fail").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let state = dir.path().join("state");
    let config = relay_config(
        &state,
        vec![title_route("Server", receiver.url("/hook"))],
        None,
    );
    let socket = dir.path().join("ingest.sock");
    let relay = start_relay(config, test_key().expect("key"), &socket)
        .await
        .expect("relay");
    // Replace queue/ with a regular file after resume: every queue write now
    // fails, as root too, which a permission bit would not guarantee. The
    // ingest socket must still be listening so this is a failed write
    // (`err queue-io`), not a dropped listener (`err relay-unavailable`).
    fs::remove_dir_all(state.join("queue")).expect("remove queue dir");
    fs::write(state.join("queue"), b"not a directory").expect("block queue dir");
    drop(
        UnixStream::connect(&socket)
            .expect("relay must still be listening so the queue write is what fails"),
    );

    let line = event_line("sess-1", "Server", "turn-1", "idle", unix_now_secs());
    let (replies, status) = ingest_lines(&socket, format!("{line}\n"))
        .await
        .expect("ingest");
    assert_eq!(replies, vec!["err queue-io"]);
    assert_eq!(status, IngestStatus::RelayUnavailable);
    assert!(!relay.store().seen_path("sess-1:turn-1:idle").exists());
    assert!(receiver.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn run_fails_when_resume_pending_fails() {
    let dir = TempDir::new("run-resume-fail").expect("temp dir");
    let state = dir.path().join("state");
    let config = relay_config(
        &state,
        vec![title_route("Server", "http://127.0.0.1:9/hook".to_string())],
        None,
    );
    let relay = Relay::new(config, test_key().expect("key")).expect("relay");
    fs::remove_dir_all(state.join("queue")).expect("remove queue dir");
    fs::write(state.join("queue"), b"not a directory").expect("block queue dir");
    let socket = dir.path().join("ingest.sock");
    let listener = tokio::net::UnixListener::bind(&socket).expect("bind");
    let err = tokio::time::timeout(Duration::from_secs(2), relay.run(listener, None))
        .await
        .expect("run must return, not serve, when resume_pending fails")
        .expect_err("run must return the resume_pending error");
    assert_eq!(err.kind(), io::ErrorKind::NotADirectory);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn relay_down_still_answers_every_line_once() {
    let dir = TempDir::new("ack-down").expect("temp dir");
    let socket = dir.path().join("missing.sock");
    let now = unix_now_secs();
    let first = event_line("sess-1", "Server", "turn-1", "idle", now);
    let last = event_line("sess-1", "Server", "turn-2", "idle", now);
    let long = "x".repeat(MAX_LINE_BYTES + 10);
    let input = format!("{first}\n{{bad\n\n{long}\n{last}");
    let (replies, status) = ingest_lines(&socket, input).await.expect("ingest");
    assert_eq!(
        replies,
        vec![
            "err relay-unavailable",
            "err bad-json",
            "err empty-line",
            "err too-long",
            "err relay-unavailable",
        ]
    );
    assert_eq!(status, IngestStatus::RelayUnavailable);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn schema_errors_alone_exit_clean() {
    let dir = TempDir::new("ack-schema").expect("temp dir");
    let socket = dir.path().join("missing.sock");
    let (replies, status) = ingest_lines(&socket, "{bad\n[1]\n".to_string())
        .await
        .expect("ingest");
    assert_eq!(replies, vec!["err bad-json", "err not-object"]);
    assert_eq!(status, IngestStatus::AllAnswered);
}
