//! Contract: dedupe on dedupe_key for seven days, across relay restarts,
//! after delivery, and after a record goes dead. Replays get `dup`.

use std::fs;

use surmount_bus_relay::event::{DEDUPE_WINDOW_SECS, Event, validate_line};
use surmount_bus_relay::ingest::IngestStatus;
use surmount_bus_relay::store::{Admission, Store};
use surmount_bus_relay::testing::{
    MockReceiver, TempDir, event_line, ingest_lines, relay_config, start_relay, test_key,
    title_route,
};
use surmount_bus_relay::time::{unix_now_millis, unix_now_secs};

const WINDOW_MS: i64 = DEDUPE_WINDOW_SECS * 1_000;

fn event(turn: &str) -> Event {
    let now = unix_now_secs();
    validate_line(&event_line("sess-1", "Server", turn, "idle", now), now).expect("valid")
}

#[test]
fn replay_is_duplicate_across_restart_and_completion() {
    let dir = TempDir::new("dedupe").expect("temp dir");
    let first = event("turn-1");
    let store = Store::open(dir.path()).expect("open");
    let now = unix_now_millis();
    assert!(matches!(
        store.admit(&first, now).expect("admit"),
        Admission::Queued(_)
    ));
    assert_eq!(
        store.admit(&first, now).expect("replay"),
        Admission::Duplicate
    );
    drop(store);

    let reopened = Store::open(dir.path()).expect("reopen");
    assert_eq!(
        reopened.admit(&first, now).expect("after restart"),
        Admission::Duplicate
    );
    reopened.complete(&first.dedupe_key).expect("complete");
    assert!(!reopened.queue_path(&first.dedupe_key).exists());
    assert_eq!(
        reopened.admit(&first, now).expect("after delivery"),
        Admission::Duplicate
    );

    let second = event("turn-2");
    assert!(matches!(
        reopened.admit(&second, now).expect("new turn"),
        Admission::Queued(_)
    ));
}

#[test]
fn queued_record_alone_still_blocks_a_replay() {
    // Crash after the queue record but before the dedupe marker.
    let dir = TempDir::new("dedupe-crash").expect("temp dir");
    let store = Store::open(dir.path()).expect("open");
    let first = event("turn-1");
    let now = unix_now_millis();
    store.admit(&first, now).expect("admit");
    fs::remove_file(store.seen_path(&first.dedupe_key)).expect("drop marker");
    assert_eq!(
        store.admit(&first, now).expect("replay"),
        Admission::Duplicate
    );
}

#[test]
fn dead_record_blocks_a_replay() {
    let dir = TempDir::new("dedupe-dead").expect("temp dir");
    let store = Store::open(dir.path()).expect("open");
    let first = event("turn-1");
    let now = unix_now_millis();
    let Admission::Queued(record) = store.admit(&first, now).expect("admit") else {
        panic!("first admit must queue");
    };
    store.mark_dead(&record).expect("dead");
    assert!(store.dead_path(&first.dedupe_key).is_file());
    assert!(!store.queue_path(&first.dedupe_key).exists());
    fs::remove_file(store.seen_path(&first.dedupe_key)).expect("drop marker");
    assert_eq!(
        store.admit(&first, now).expect("replay"),
        Admission::Duplicate
    );
}

#[test]
fn marker_expires_after_seven_days_and_is_pruned() {
    let dir = TempDir::new("dedupe-window").expect("temp dir");
    let store = Store::open(dir.path()).expect("open");
    let first = event("turn-1");
    let t0 = unix_now_millis();
    store.admit(&first, t0).expect("admit");
    store.complete(&first.dedupe_key).expect("complete");
    assert_eq!(
        store.admit(&first, t0 + WINDOW_MS - 1).expect("inside"),
        Admission::Duplicate
    );
    assert_eq!(
        store.prune_seen(t0 + WINDOW_MS - 1).expect("prune early"),
        0
    );
    assert_eq!(store.prune_seen(t0 + WINDOW_MS).expect("prune"), 1);
    assert!(!store.seen_path(&first.dedupe_key).exists());
    assert!(matches!(
        store.admit(&first, t0 + WINDOW_MS).expect("after window"),
        Admission::Queued(_)
    ));
}

#[test]
fn stale_temp_files_are_removed_on_open() {
    let dir = TempDir::new("dedupe-tmp").expect("temp dir");
    drop(Store::open(dir.path()).expect("open"));
    let stale = dir.path().join("queue").join(".x.json.1.0.tmp");
    fs::write(&stale, b"partial").expect("write stale");
    drop(Store::open(dir.path()).expect("reopen"));
    assert!(!stale.exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn replay_over_the_socket_answers_dup() {
    let dir = TempDir::new("replay").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let config = relay_config(
        &dir.path().join("state"),
        vec![title_route("Server", receiver.url("/hook"))],
        None,
    );
    let socket = dir.path().join("ingest.sock");
    let relay = start_relay(config, test_key().expect("key"), &socket)
        .await
        .expect("relay");
    let now = unix_now_secs();
    let line = event_line("sess-1", "Server", "turn-1", "idle", now);
    let stale = event_line(
        "sess-1",
        "Server",
        "turn-0",
        "idle",
        now - DEDUPE_WINDOW_SECS - 60,
    );
    let (replies, status) = ingest_lines(&socket, format!("{line}\n{line}\n{stale}\n"))
        .await
        .expect("ingest");
    assert_eq!(
        replies,
        vec![
            "ok sess-1:turn-1:idle",
            "dup sess-1:turn-1:idle",
            "err stale-ts"
        ]
    );
    assert_eq!(status, IngestStatus::AllAnswered);
    // The relay enforces the same window itself, not only surmount-bus-ingest.
    assert_eq!(relay.admit_line(stale.as_bytes()).await, "err stale-ts");
    assert_eq!(
        relay.admit_line(line.as_bytes()).await,
        "dup sess-1:turn-1:idle"
    );
}
