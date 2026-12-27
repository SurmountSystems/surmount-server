//! Named contracts for mutual this-host probes and external peer probes.

use std::time::{Duration, SystemTime};

use surmount_uptime_monitor::schedule::{store_path, to_store_sample};
use surmount_uptime_monitor::store::{
    Epoch, NodeId, PATH_DIRECT, PATH_EXTERNAL_CLEARNET, PATH_EXTERNAL_ONION, PATH_ONION, SlotColor,
};
use surmount_uptime_monitor::{
    DEFAULT_INTERVAL_SECS, DIRECT_TIMEOUT, IntervalSecs, MAX_INTERVAL_SECS, MIN_INTERVAL_SECS,
    ONION_TIMEOUT, ProbeEndpoint, ProbeKind, ProbePath, ProbeRole, ProbeSet, ProbeTransport,
    Scheduler,
};

struct Scripted {
    clearnet_ok: bool,
    onion_ok: bool,
}

impl ProbeTransport for Scripted {
    fn check(&self, endpoint: &ProbeEndpoint) -> bool {
        match endpoint.kind.path() {
            ProbePath::Clearnet => self.clearnet_ok,
            ProbePath::Onion => self.onion_ok,
        }
    }
}

fn assert_timestamp_in_window(ts: SystemTime, before: SystemTime, after: SystemTime) {
    assert!(
        ts >= before && ts <= after,
        "sample timestamp {ts:?} not in {before:?} .. {after:?}"
    );
}

#[test]
fn uptime_mutual_clearnet_and_onion() {
    let set = ProbeSet::mutual(
        "https://this-host.example/health",
        "http://thishostaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion/health",
    );
    let kinds: Vec<ProbeKind> = set.endpoints().iter().map(|e| e.kind).collect();
    assert!(
        kinds.contains(&ProbeKind::MutualClearnet),
        "mutual set missing clearnet: {kinds:?}"
    );
    assert!(
        kinds.contains(&ProbeKind::MutualOnion),
        "mutual set missing onion: {kinds:?}"
    );
    assert!(
        kinds.iter().all(|kind| kind.role() == ProbeRole::Mutual),
        "mutual set mixed in external kinds: {kinds:?}"
    );
    assert_eq!(ProbeKind::MutualClearnet.path(), ProbePath::Clearnet);
    assert_eq!(ProbeKind::MutualOnion.path(), ProbePath::Onion);
    assert_eq!(ProbeKind::MutualClearnet.timeout(), DIRECT_TIMEOUT);
    assert_eq!(ProbeKind::MutualOnion.timeout(), ONION_TIMEOUT);
    assert_eq!(DIRECT_TIMEOUT, Duration::from_secs(3));
    assert_eq!(ONION_TIMEOUT, Duration::from_secs(8));

    let before = SystemTime::now();
    let samples = set.run(&Scripted {
        clearnet_ok: true,
        onion_ok: false,
    });
    let after = SystemTime::now();

    let clearnet = samples
        .iter()
        .find(|sample| sample.kind == ProbeKind::MutualClearnet)
        .expect("mutual clearnet sample");
    let onion = samples
        .iter()
        .find(|sample| sample.kind == ProbeKind::MutualOnion)
        .expect("mutual onion sample");
    assert!(clearnet.success, "mutual clearnet should record success");
    assert!(!onion.success, "mutual onion should record fail");
    assert_timestamp_in_window(clearnet.timestamp, before, after);
    assert_timestamp_in_window(onion.timestamp, before, after);
}

#[test]
fn uptime_external_probes() {
    let set = ProbeSet::external(
        "https://peer.example/health",
        "http://peeraaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion/health",
    );
    let kinds: Vec<ProbeKind> = set.endpoints().iter().map(|e| e.kind).collect();
    assert!(
        kinds.contains(&ProbeKind::ExternalClearnet),
        "external set missing peer clearnet: {kinds:?}"
    );
    assert!(
        kinds.contains(&ProbeKind::ExternalOnion),
        "external set missing peer onion: {kinds:?}"
    );
    assert!(
        kinds.iter().all(|kind| kind.role() == ProbeRole::External),
        "external set mixed in mutual kinds: {kinds:?}"
    );
    assert_eq!(ProbeKind::ExternalClearnet.path(), ProbePath::Clearnet);
    assert_eq!(ProbeKind::ExternalOnion.path(), ProbePath::Onion);
    assert_eq!(ProbeKind::ExternalClearnet.timeout(), DIRECT_TIMEOUT);
    assert_eq!(ProbeKind::ExternalOnion.timeout(), ONION_TIMEOUT);

    let before = SystemTime::now();
    let samples = set.run(&Scripted {
        clearnet_ok: false,
        onion_ok: true,
    });
    let after = SystemTime::now();

    let clearnet = samples
        .iter()
        .find(|sample| sample.kind == ProbeKind::ExternalClearnet)
        .expect("external peer clearnet sample");
    let onion = samples
        .iter()
        .find(|sample| sample.kind == ProbeKind::ExternalOnion)
        .expect("external peer onion sample");
    assert!(
        !clearnet.success,
        "external peer clearnet should record fail"
    );
    assert!(onion.success, "external peer onion should record success");
    assert_timestamp_in_window(clearnet.timestamp, before, after);
    assert_timestamp_in_window(onion.timestamp, before, after);
}

/// Spec 10: both mutual paths run at the configured 10-15 second interval.
#[test]
fn uptime_probes_direct_and_restricted_onion() {
    assert_eq!(DEFAULT_INTERVAL_SECS, 10);
    assert_eq!(MIN_INTERVAL_SECS, 10);
    assert_eq!(MAX_INTERVAL_SECS, 15);
    for secs in MIN_INTERVAL_SECS..=MAX_INTERVAL_SECS {
        assert_eq!(
            IntervalSecs::new(secs).expect("interval in 10-15").secs(),
            secs
        );
    }
    assert!(IntervalSecs::new(MIN_INTERVAL_SECS - 1).is_err());
    assert!(IntervalSecs::new(MAX_INTERVAL_SECS + 1).is_err());
    let interval = IntervalSecs::new(DEFAULT_INTERVAL_SECS).expect("default interval 10");
    assert_eq!(interval.duration(), Duration::from_secs(10));

    assert_eq!(store_path(ProbeKind::MutualClearnet), PATH_DIRECT);
    assert_eq!(store_path(ProbeKind::MutualOnion), PATH_ONION);
    assert_eq!(ProbeKind::MutualClearnet.timeout(), DIRECT_TIMEOUT);
    assert_eq!(ProbeKind::MutualOnion.timeout(), ONION_TIMEOUT);

    let set = ProbeSet::mutual(
        "https://this-host.example/health",
        "http://thishostaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion/health",
    );
    let mut sched = Scheduler::new(set, interval, true);
    assert_eq!(sched.interval().secs(), DEFAULT_INTERVAL_SECS);
    assert!(sched.skip_overlapping());
    assert_eq!(sched.endpoints().len(), 2);
    assert!(
        sched
            .endpoints()
            .iter()
            .all(|e| e.kind.role() == ProbeRole::Mutual),
        "direct and restricted onion must stay mutual"
    );

    let before = SystemTime::now();
    let endpoints = sched.endpoints().to_vec();
    let samples = sched.tick(&Scripted {
        clearnet_ok: true,
        onion_ok: false,
    });
    let after = SystemTime::now();
    assert_eq!(samples.len(), 2);

    let direct = samples
        .iter()
        .find(|sample| sample.kind == ProbeKind::MutualClearnet)
        .expect("direct path sample");
    let onion = samples
        .iter()
        .find(|sample| sample.kind == ProbeKind::MutualOnion)
        .expect("restricted onion sample");
    assert!(direct.success, "direct path should record success");
    assert!(!onion.success, "restricted onion should record fail");
    assert_timestamp_in_window(direct.timestamp, before, after);
    assert_timestamp_in_window(onion.timestamp, before, after);

    let stored: Vec<_> = samples
        .iter()
        .zip(endpoints.iter())
        .map(|(tick, endpoint)| {
            to_store_sample(
                tick,
                endpoint,
                "surmount-1",
                NodeId::Surmount1,
                Epoch(4),
                SlotColor::Blue,
                false,
            )
        })
        .collect();
    assert!(
        stored
            .iter()
            .any(|s| s.path == PATH_DIRECT && s.ok && s.epoch == Some(Epoch(4))),
        "direct sample missing from store conversion: {stored:?}"
    );
    assert!(
        stored
            .iter()
            .any(|s| s.path == PATH_ONION && !s.ok && s.slot == Some(SlotColor::Blue)),
        "restricted onion sample missing from store conversion: {stored:?}"
    );

    for endpoint in sched.endpoints().to_vec() {
        sched.mark_running(&endpoint, true);
    }
    let skipped = sched.tick(&Scripted {
        clearnet_ok: true,
        onion_ok: true,
    });
    assert_eq!(skipped.len(), 2);
    assert!(
        skipped.iter().all(|sample| !sample.success),
        "overlapping direct/onion ticks must record timeout, not a stacked check"
    );
}

/// Spec 10: external monitor records both public paths.
#[test]
fn uptime_external_checks_clearnet_and_onion() {
    let interval = IntervalSecs::new(DEFAULT_INTERVAL_SECS).expect("default interval 10");
    assert_eq!(interval.secs(), 10);
    assert!(interval.secs() >= MIN_INTERVAL_SECS && interval.secs() <= MAX_INTERVAL_SECS);

    assert_eq!(
        store_path(ProbeKind::ExternalClearnet),
        PATH_EXTERNAL_CLEARNET
    );
    assert_eq!(store_path(ProbeKind::ExternalOnion), PATH_EXTERNAL_ONION);
    assert_eq!(ProbeKind::ExternalClearnet.timeout(), DIRECT_TIMEOUT);
    assert_eq!(ProbeKind::ExternalOnion.timeout(), ONION_TIMEOUT);

    let set = ProbeSet::external(
        "https://peer.example/health",
        "http://peeraaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion/health",
    );
    let mut sched = Scheduler::new(set, interval, true);
    assert_eq!(sched.interval().secs(), DEFAULT_INTERVAL_SECS);
    assert_eq!(sched.endpoints().len(), 2);
    assert!(
        sched
            .endpoints()
            .iter()
            .all(|e| e.kind.role() == ProbeRole::External),
        "external set mixed in mutual kinds"
    );

    let before = SystemTime::now();
    let endpoints = sched.endpoints().to_vec();
    let samples = sched.tick(&Scripted {
        clearnet_ok: false,
        onion_ok: true,
    });
    let after = SystemTime::now();
    assert_eq!(samples.len(), 2);

    let clearnet = samples
        .iter()
        .find(|sample| sample.kind == ProbeKind::ExternalClearnet)
        .expect("external clearnet sample");
    let onion = samples
        .iter()
        .find(|sample| sample.kind == ProbeKind::ExternalOnion)
        .expect("external onion sample");
    assert!(
        !clearnet.success,
        "external public clearnet should record fail"
    );
    assert!(onion.success, "external public onion should record success");
    assert_timestamp_in_window(clearnet.timestamp, before, after);
    assert_timestamp_in_window(onion.timestamp, before, after);

    let stored: Vec<_> = samples
        .iter()
        .zip(endpoints.iter())
        .map(|(tick, endpoint)| {
            to_store_sample(
                tick,
                endpoint,
                "surmount-witness",
                NodeId::Witness,
                Epoch(2),
                SlotColor::Green,
                false,
            )
        })
        .collect();
    assert!(
        stored
            .iter()
            .any(|s| s.path == PATH_EXTERNAL_CLEARNET && !s.ok && s.observer == "surmount-witness"),
        "external clearnet missing from store conversion: {stored:?}"
    );
    assert!(
        stored
            .iter()
            .any(|s| s.path == PATH_EXTERNAL_ONION && s.ok && s.node == NodeId::Witness),
        "external onion missing from store conversion: {stored:?}"
    );

    let again = sched.tick(&Scripted {
        clearnet_ok: true,
        onion_ok: true,
    });
    assert_eq!(again.len(), 2);
    assert!(
        again.iter().all(|sample| sample.success),
        "second interval must run both public paths after the first tick completes"
    );
}
