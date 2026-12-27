//! Interval scheduler for mutual and external probes.
//!
//! Configured interval is 10–15 seconds. Direct timeout is 3 seconds. Onion
//! timeout is 8 seconds. Overlapping runs of the same probe are skipped and
//! recorded as a timeout rather than stacking a second check.

use std::collections::HashSet;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::probes::{ProbeEndpoint, ProbeKind, ProbeSample as ProbeTick, ProbeSet, ProbeTransport};
use crate::store::{
    Epoch, NodeId, PATH_DIRECT, PATH_EXTERNAL_CLEARNET, PATH_EXTERNAL_ONION, PATH_ONION,
    ProbeSample as StoreSample, SlotColor,
};

/// Inclusive lower bound for `interval_secs`.
pub const MIN_INTERVAL_SECS: u64 = 10;
/// Inclusive upper bound for `interval_secs`.
pub const MAX_INTERVAL_SECS: u64 = 15;
/// Default interval used by Nix `generatedConfig` and `MonitorConfig`.
pub const DEFAULT_INTERVAL_SECS: u64 = 10;

/// Validated 10–15 second probe interval.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IntervalSecs(u64);

impl IntervalSecs {
    pub fn new(secs: u64) -> Result<Self, IntervalError> {
        if (MIN_INTERVAL_SECS..=MAX_INTERVAL_SECS).contains(&secs) {
            Ok(Self(secs))
        } else {
            Err(IntervalError { secs })
        }
    }

    pub fn secs(self) -> u64 {
        self.0
    }

    pub fn duration(self) -> Duration {
        Duration::from_secs(self.0)
    }
}

/// `interval_secs` outside 10–15.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IntervalError {
    pub secs: u64,
}

impl std::fmt::Display for IntervalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "interval_secs {} is outside {MIN_INTERVAL_SECS}–{MAX_INTERVAL_SECS}",
            self.secs
        )
    }
}

impl std::error::Error for IntervalError {}

/// One scheduled probe set. In-flight keys skip a stacked tick.
pub struct Scheduler {
    set: ProbeSet,
    interval: IntervalSecs,
    skip_overlapping: bool,
    in_flight: HashSet<String>,
}

impl Scheduler {
    pub fn new(set: ProbeSet, interval: IntervalSecs, skip_overlapping: bool) -> Self {
        Self {
            set,
            interval,
            skip_overlapping,
            in_flight: HashSet::new(),
        }
    }

    pub fn interval(&self) -> IntervalSecs {
        self.interval
    }

    pub fn skip_overlapping(&self) -> bool {
        self.skip_overlapping
    }

    pub fn endpoints(&self) -> &[ProbeEndpoint] {
        self.set.endpoints()
    }

    /// Test hook: mark a probe as still running so the next tick times out.
    pub fn mark_running(&mut self, endpoint: &ProbeEndpoint, running: bool) {
        let key = endpoint_key(endpoint);
        if running {
            self.in_flight.insert(key);
        } else {
            self.in_flight.remove(&key);
        }
    }

    /// Run one interval. Overlapping probes record `success = false` (timeout).
    pub fn tick<T: ProbeTransport + ?Sized>(&mut self, transport: &T) -> Vec<ProbeTick> {
        let mut out = Vec::with_capacity(self.set.endpoints().len());
        for endpoint in self.set.endpoints() {
            let key = endpoint_key(endpoint);
            if self.skip_overlapping && self.in_flight.contains(&key) {
                out.push(ProbeTick {
                    kind: endpoint.kind,
                    timestamp: SystemTime::now(),
                    success: false,
                });
                continue;
            }
            self.in_flight.insert(key.clone());
            let success = transport.check(endpoint);
            self.in_flight.remove(&key);
            out.push(ProbeTick {
                kind: endpoint.kind,
                timestamp: SystemTime::now(),
                success,
            });
        }
        out
    }
}

fn endpoint_key(endpoint: &ProbeEndpoint) -> String {
    format!("{:?}:{}", endpoint.kind, endpoint.target)
}

/// Store path string for a probe kind (direct / onion / external-*).
pub fn store_path(kind: ProbeKind) -> &'static str {
    match kind {
        ProbeKind::MutualClearnet => PATH_DIRECT,
        ProbeKind::MutualOnion => PATH_ONION,
        ProbeKind::ExternalClearnet => PATH_EXTERNAL_CLEARNET,
        ProbeKind::ExternalOnion => PATH_EXTERNAL_ONION,
    }
}

/// Convert a scheduler tick into a store sample (epoch and slot required).
pub fn to_store_sample(
    tick: &ProbeTick,
    endpoint: &ProbeEndpoint,
    observer: &str,
    node: NodeId,
    epoch: Epoch,
    slot: SlotColor,
    timeout: bool,
) -> StoreSample {
    let observed_at = tick
        .timestamp
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let nanos = tick
        .timestamp
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let detail = if timeout {
        Some("timeout".to_string())
    } else {
        None
    };
    StoreSample {
        sample_id: format!("{observer}:{:?}:{nanos}", tick.kind),
        observer: observer.to_string(),
        node,
        service: service_from_target(&endpoint.target),
        path: store_path(tick.kind).to_string(),
        observed_at,
        ok: tick.success,
        latency_ms: 0,
        epoch: Some(epoch),
        slot: Some(slot),
        detail,
    }
}

fn service_from_target(target: &str) -> String {
    if target.contains("smtp") || target.contains(":25") || target.contains(":465") {
        "smtp".to_string()
    } else if target.contains("imap") || target.contains(":993") {
        "imap".to_string()
    } else if target.contains("sieve") || target.contains(":4190") {
        "managesieve".to_string()
    } else if target.contains("jmap") {
        "jmap".to_string()
    } else if target.contains("heartwood") || target.contains(":8776") {
        "heartwood".to_string()
    } else if target.contains("bolt") {
        "git-bolt".to_string()
    } else if target.contains("splora") {
        "splora".to_string()
    } else {
        "health".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::probes::ProbePath;

    struct AlwaysOk;

    impl ProbeTransport for AlwaysOk {
        fn check(&self, _endpoint: &ProbeEndpoint) -> bool {
            true
        }
    }

    #[test]
    fn interval_secs_accepts_10_through_15() {
        for secs in MIN_INTERVAL_SECS..=MAX_INTERVAL_SECS {
            assert_eq!(IntervalSecs::new(secs).unwrap().secs(), secs);
        }
        assert!(IntervalSecs::new(MIN_INTERVAL_SECS - 1).is_err());
        assert!(IntervalSecs::new(MAX_INTERVAL_SECS + 1).is_err());
        assert_eq!(DEFAULT_INTERVAL_SECS, 10);
    }

    #[test]
    fn overlapping_tick_records_timeout() {
        let set = ProbeSet::mutual(
            "https://this-host.example/health",
            "http://thishostaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion/health",
        );
        let mut sched = Scheduler::new(set, IntervalSecs::new(10).unwrap(), true);
        let first = sched.tick(&AlwaysOk);
        assert_eq!(first.len(), 2);
        assert!(first.iter().all(|s| s.success));
        for endpoint in sched.endpoints().to_vec() {
            sched.mark_running(&endpoint, true);
        }
        let skipped = sched.tick(&AlwaysOk);
        assert_eq!(skipped.len(), 2);
        assert!(skipped.iter().all(|s| !s.success));
        assert_eq!(store_path(ProbeKind::MutualClearnet), PATH_DIRECT);
        assert_eq!(store_path(ProbeKind::MutualOnion), PATH_ONION);
        assert_eq!(ProbeKind::MutualClearnet.path(), ProbePath::Clearnet);
    }
}
