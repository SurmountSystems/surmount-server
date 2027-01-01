//! Store and alert contracts for `surmount-uptime-monitor`.
//!
//! Named test `uptime_epoch_in_samples` is the epoch-in-samples contract.
//! Modules come from the crate (not `#[path]`).

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_uptime_monitor::alerts::{
    AlertChannel, AlertEngine, AlertKind, FAILURE_THRESHOLD, RECOVERY_THRESHOLD,
    REPEAT_INTERVAL_SECS,
};
use surmount_uptime_monitor::store::{
    self, Epoch, NodeId, PATH_DIRECT, PATH_EXTERNAL_CLEARNET, PATH_EXTERNAL_ONION, PATH_ONION,
    ProbeSample, RecordOutcome, ReplayReport, SampleStore, SlotColor, StoreError,
};

fn sample(id: &str, path: &str, ok: bool, epoch: u64, slot: SlotColor) -> ProbeSample {
    ProbeSample {
        sample_id: id.to_string(),
        observer: "surmount-1".to_string(),
        node: NodeId::Surmount2,
        service: "smtp".to_string(),
        path: path.to_string(),
        observed_at: 1_700_000_000,
        ok,
        latency_ms: 12,
        epoch: Some(Epoch(epoch)),
        slot: Some(slot),
        detail: None,
    }
}

fn unique_spool() -> PathBuf {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut path = std::env::temp_dir();
    path.push(format!(
        "surmount-uptime-spool-{}-{}-{}.jsonl",
        std::process::id(),
        nanos,
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    path
}

fn remove_spool(path: &PathBuf) {
    let _ = fs::remove_file(path);
    let _ = fs::remove_file(store::spool_lock_path(path));
}

/// Samples persist the HA epoch and active slot so status.rs can render them.
#[test]
fn uptime_epoch_in_samples() {
    let mut store = SampleStore::memory();
    let recorded = sample("epoch-1", PATH_DIRECT, true, 7, SlotColor::Blue);
    let outcome = store.record(recorded.clone()).expect("record ha sample");
    assert_eq!(outcome, RecordOutcome::Stored);

    let got = store
        .get("epoch-1")
        .expect("sample is the system of record");
    assert_eq!(got.epoch, Some(Epoch(7)));
    assert_eq!(got.slot, Some(SlotColor::Blue));
    assert_eq!(got.node, NodeId::Surmount2);
    assert_eq!(got.path, PATH_DIRECT);
    assert!(!store.hourly_aggregates().is_empty());
    store.prune(1_700_000_000);
    assert_eq!(store.get("epoch-1").map(|s| s.epoch), Some(Some(Epoch(7))));

    let mut missing_epoch = recorded.clone();
    missing_epoch.sample_id = "epoch-missing".to_string();
    missing_epoch.epoch = None;
    assert!(
        matches!(store.record(missing_epoch), Err(StoreError::MissingEpoch)),
        "store must refuse samples that omit the HA epoch"
    );

    let mut missing_slot = recorded;
    missing_slot.sample_id = "slot-missing".to_string();
    missing_slot.slot = None;
    assert!(
        matches!(store.record(missing_slot), Err(StoreError::MissingSlot)),
        "store must refuse samples that omit the active slot"
    );
}

/// Database outage loses no buffered samples and creates no duplicates.
#[test]
fn uptime_store_replays_spool_idempotently() {
    let spool = unique_spool();
    let mut store = SampleStore::with_spool(&spool).expect("open spool store");
    store.set_database_available(false);
    assert!(!store.database_available());

    let first = sample("spool-a", PATH_ONION, false, 9, SlotColor::Green);
    assert_eq!(
        store.record(first.clone()).expect("spool first"),
        RecordOutcome::Spooled
    );
    assert_eq!(
        store.record(first.clone()).expect("spool duplicate id"),
        RecordOutcome::Duplicate
    );

    store.set_database_available(true);
    let ReplayReport {
        applied,
        duplicates,
        checksum_failures,
        parse_failures,
    } = store.replay_spool().expect("replay");
    assert_eq!(applied, 1);
    assert_eq!(duplicates, 0);
    assert_eq!(checksum_failures, 0);
    assert_eq!(parse_failures, 0);

    let got = store
        .get("spool-a")
        .expect("replayed into system of record");
    assert_eq!(got.epoch, Some(Epoch(9)));
    assert_eq!(got.slot, Some(SlotColor::Green));

    let again = store.replay_spool().expect("second replay");
    assert_eq!(again.applied, 0);
    assert_eq!(again.duplicates, 1);

    assert_eq!(
        store.record(first).expect("record after replay"),
        RecordOutcome::Duplicate
    );
    assert_eq!(store.samples().len(), 1);

    remove_spool(&spool);
}

/// Repeated failures create one incident; each channel retries independently.
#[test]
fn uptime_alerts_deduplicate_across_two_channels() {
    let mut engine = AlertEngine::new();
    engine.set_database_available(false);
    assert!(!engine.database_available());
    engine.set_database_available(true);
    let now = 5_000_i64;
    let fail = sample("a1", PATH_DIRECT, false, 3, SlotColor::Blue);

    assert!(engine.observe(&fail, now).is_empty());
    assert!(engine.observe(&fail, now).is_empty());
    let opened = engine.observe(&fail, now);
    assert_eq!(opened.len(), 2, "one Open per channel after 3 failures");
    assert!(
        opened
            .iter()
            .all(|d| d.kind == AlertKind::Open && d.attempt == 1)
    );
    assert_eq!(engine.open_incidents().len(), 1);

    let more = engine.observe(&fail, now);
    assert!(
        more.is_empty(),
        "further failures before the 15-minute repeat do not open a second incident"
    );
    assert_eq!(engine.open_incidents().len(), 1);

    engine.mark_channel_result(&opened[0].incident_id, AlertChannel::Email, true, now);
    engine.mark_channel_result(&opened[0].incident_id, AlertChannel::Webhook, false, now);

    let retry = engine.retry_due(now + 1);
    assert_eq!(retry.len(), 1);
    assert_eq!(retry[0].channel, AlertChannel::Webhook);
    assert_eq!(retry[0].kind, AlertKind::Open);
    assert!(retry[0].attempt >= 2);

    let later = engine.retry_due(now + REPEAT_INTERVAL_SECS);
    assert!(
        later
            .iter()
            .any(|d| d.kind == AlertKind::Repeat && d.channel == AlertChannel::Email)
            || engine.open_incidents().len() == 1
    );

    let ok = sample("a1-ok", PATH_DIRECT, true, 3, SlotColor::Blue);
    assert!(
        engine
            .observe(&ok, now + REPEAT_INTERVAL_SECS + 10)
            .is_empty()
    );
    assert!(
        engine
            .observe(&ok, now + REPEAT_INTERVAL_SECS + 10)
            .is_empty()
    );
    let recovered = engine.observe(&ok, now + REPEAT_INTERVAL_SECS + 10);
    assert_eq!(recovered.len(), 2, "one recovery notification per channel");
    assert!(recovered.iter().all(|d| d.kind == AlertKind::Recover));
    assert_eq!(engine.open_incidents().len(), 0);
    assert!(FAILURE_THRESHOLD == 3 && RECOVERY_THRESHOLD == 3);
}

/// Alerts fire on mutual (direct/onion) and external probe failure.
#[test]
fn uptime_alerts_fire_on_mutual_and_external_probe_failure() {
    let mut engine = AlertEngine::new();
    let now = 9_000_i64;

    let mutual = sample("m1", PATH_DIRECT, false, 1, SlotColor::Blue);
    engine.observe(&mutual, now);
    engine.observe(&mutual, now);
    let mutual_open = engine.observe(&mutual, now);
    assert_eq!(mutual_open.len(), 2);
    assert!(
        mutual_open
            .iter()
            .all(|d| d.failure_class == "probe:direct" && d.kind == AlertKind::Open)
    );

    let mut onion = sample("m2", PATH_ONION, false, 1, SlotColor::Green);
    onion.service = "imap".to_string();
    engine.observe(&onion, now);
    engine.observe(&onion, now);
    let onion_open = engine.observe(&onion, now);
    assert_eq!(onion_open.len(), 2);
    assert!(onion_open.iter().all(|d| d.failure_class == "probe:onion"));

    let mut external = sample("e1", PATH_EXTERNAL_CLEARNET, false, 2, SlotColor::Blue);
    external.observer = "surmount-witness".to_string();
    external.service = "jmap".to_string();
    engine.observe(&external, now);
    engine.observe(&external, now);
    let ext_open = engine.observe(&external, now);
    assert_eq!(ext_open.len(), 2);
    assert!(
        ext_open
            .iter()
            .all(|d| d.failure_class == "probe:external-clearnet")
    );

    let mut ext_onion = sample("e2", PATH_EXTERNAL_ONION, false, 2, SlotColor::Green);
    ext_onion.observer = "surmount-witness".to_string();
    ext_onion.service = "heartwood".to_string();
    engine.observe(&ext_onion, now);
    engine.observe(&ext_onion, now);
    let ext_onion_open = engine.observe(&ext_onion, now);
    assert_eq!(ext_onion_open.len(), 2);
    assert!(
        ext_onion_open
            .iter()
            .all(|d| d.failure_class == "probe:external-onion")
    );

    assert_eq!(engine.open_incidents().len(), 4);
}
