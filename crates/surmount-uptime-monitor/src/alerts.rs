//! Dual-channel uptime alerts for mutual and external probe failures.
//!
//! Email and a signed HTTPS webhook fire concurrently. Incidents open after
//! three consecutive failures of the same (node, service, failure class) and
//! resolve after three consecutive successes. Repeated failures while an
//! incident is open do not create a second incident. Each channel retries
//! independently with exponential backoff. A 15-minute repeat interval
//! applies to an open incident. One recovery notification is sent per
//! incident per channel. When the HA database is down, the outbox stays
//! in this process (local durable outbox; the sample spool is store.rs).

use std::collections::BTreeMap;

use crate::store::{
    NodeId, PATH_DIRECT, PATH_EXTERNAL_CLEARNET, PATH_EXTERNAL_ONION, PATH_ONION, ProbeSample,
};

/// Consecutive failures required to open an incident.
pub const FAILURE_THRESHOLD: u32 = 3;
/// Consecutive successes required to resolve an incident.
pub const RECOVERY_THRESHOLD: u32 = 3;
/// Repeat notification interval for an open incident (seconds).
pub const REPEAT_INTERVAL_SECS: i64 = 15 * 60;
/// Cap on per-channel retry delay (seconds).
pub const BACKOFF_CAP_SECS: i64 = REPEAT_INTERVAL_SECS;

/// Alert delivery channel. Both run concurrently.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AlertChannel {
    Email,
    Webhook,
}

/// Kind of notification for one incident.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertKind {
    Open,
    Repeat,
    Recover,
}

/// One due send for a channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertDispatch {
    pub incident_id: String,
    pub channel: AlertChannel,
    pub kind: AlertKind,
    pub node: NodeId,
    pub service: String,
    pub failure_class: String,
    pub attempt: u32,
}

/// Dedup key: (node, service, failure class).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct IncidentKey {
    pub node: NodeId,
    pub service: String,
    pub failure_class: String,
}

/// Open incident. Resolved incidents are dropped after recovery is enqueued.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Incident {
    pub key: IncidentKey,
    pub incident_id: String,
    pub opened_at: i64,
    pub last_notified_at: i64,
    pub resolved: bool,
    pub recovery_enqueued: bool,
    pub email_delivered: bool,
    pub webhook_delivered: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Consecutive {
    fails: u32,
    oks: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OutboxEntry {
    dispatch: AlertDispatch,
    next_attempt_at: i64,
    delivered: bool,
}

/// In-process alert engine. Tests inject `now` rather than sleeping.
pub struct AlertEngine {
    db_available: bool,
    consecutive: BTreeMap<IncidentKey, Consecutive>,
    incidents: BTreeMap<IncidentKey, Incident>,
    outbox: Vec<OutboxEntry>,
}

impl Default for AlertEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl AlertEngine {
    pub fn new() -> Self {
        Self {
            db_available: true,
            consecutive: BTreeMap::new(),
            incidents: BTreeMap::new(),
            outbox: Vec::new(),
        }
    }

    pub fn set_database_available(&mut self, available: bool) {
        self.db_available = available;
    }

    pub fn database_available(&self) -> bool {
        self.db_available
    }

    /// Observe one sample. Mutual and external probe failures feed incidents.
    pub fn observe(&mut self, sample: &ProbeSample, now: i64) -> Vec<AlertDispatch> {
        let Some(class) = failure_class_for_path(&sample.path) else {
            return Vec::new();
        };
        let key = IncidentKey {
            node: sample.node,
            service: sample.service.clone(),
            failure_class: class,
        };
        if sample.ok {
            self.observe_ok(key, now)
        } else {
            self.observe_fail(key, now)
        }
    }

    /// Mark a channel send result. Failure schedules an independent retry.
    pub fn mark_channel_result(
        &mut self,
        incident_id: &str,
        channel: AlertChannel,
        ok: bool,
        now: i64,
    ) {
        if ok {
            for incident in self.incidents.values_mut() {
                if incident.incident_id == incident_id {
                    match channel {
                        AlertChannel::Email => incident.email_delivered = true,
                        AlertChannel::Webhook => incident.webhook_delivered = true,
                    }
                    break;
                }
            }
        }
        for entry in &mut self.outbox {
            if entry.delivered {
                continue;
            }
            if entry.dispatch.incident_id != incident_id || entry.dispatch.channel != channel {
                continue;
            }
            if ok {
                entry.delivered = true;
            } else {
                let attempt = entry.dispatch.attempt.saturating_add(1);
                entry.dispatch.attempt = attempt;
                entry.next_attempt_at = now.saturating_add(backoff_secs(attempt));
            }
            break;
        }
        self.outbox.retain(|e| !e.delivered);
    }

    /// Due retries and 15-minute repeats for open incidents.
    pub fn retry_due(&mut self, now: i64) -> Vec<AlertDispatch> {
        self.enqueue_repeats(now);
        self.due(now)
    }

    pub fn open_incidents(&self) -> Vec<&Incident> {
        self.incidents.values().filter(|i| !i.resolved).collect()
    }

    fn observe_fail(&mut self, key: IncidentKey, now: i64) -> Vec<AlertDispatch> {
        let counters = self.consecutive.entry(key.clone()).or_default();
        counters.fails = counters.fails.saturating_add(1);
        counters.oks = 0;
        let fails = counters.fails;
        let already_open = self.incidents.get(&key).is_some_and(|i| !i.resolved);
        if fails >= FAILURE_THRESHOLD && !already_open {
            let incident_id = format!(
                "{}/{}/{}@{}",
                node_name(key.node),
                key.service,
                key.failure_class,
                now
            );
            self.incidents.insert(
                key.clone(),
                Incident {
                    key: key.clone(),
                    incident_id: incident_id.clone(),
                    opened_at: now,
                    last_notified_at: now,
                    resolved: false,
                    recovery_enqueued: false,
                    email_delivered: false,
                    webhook_delivered: false,
                },
            );
            return self.enqueue_kind(&key, &incident_id, AlertKind::Open, now);
        }
        Vec::new()
    }

    fn observe_ok(&mut self, key: IncidentKey, now: i64) -> Vec<AlertDispatch> {
        let counters = self.consecutive.entry(key.clone()).or_default();
        counters.oks = counters.oks.saturating_add(1);
        counters.fails = 0;
        let oks = counters.oks;
        if oks < RECOVERY_THRESHOLD {
            return Vec::new();
        }
        let recover_id = match self.incidents.get_mut(&key) {
            Some(incident) if !incident.resolved && !incident.recovery_enqueued => {
                incident.resolved = true;
                incident.recovery_enqueued = true;
                Some(incident.incident_id.clone())
            }
            _ => None,
        };
        let Some(incident_id) = recover_id else {
            return Vec::new();
        };
        self.drop_pending(&incident_id);
        let dispatched = self.enqueue_kind(&key, &incident_id, AlertKind::Recover, now);
        self.incidents
            .retain(|_, incident| !(incident.key == key && incident.recovery_enqueued));
        dispatched
    }

    fn enqueue_kind(
        &mut self,
        key: &IncidentKey,
        incident_id: &str,
        kind: AlertKind,
        now: i64,
    ) -> Vec<AlertDispatch> {
        let mut out = Vec::new();
        for channel in [AlertChannel::Email, AlertChannel::Webhook] {
            let dispatch = AlertDispatch {
                incident_id: incident_id.to_string(),
                channel,
                kind,
                node: key.node,
                service: key.service.clone(),
                failure_class: key.failure_class.clone(),
                attempt: 1,
            };
            self.outbox.push(OutboxEntry {
                dispatch: dispatch.clone(),
                next_attempt_at: now,
                delivered: false,
            });
            out.push(dispatch);
        }
        out
    }

    fn enqueue_repeats(&mut self, now: i64) {
        let mut due: Vec<(IncidentKey, String, bool, bool)> = Vec::new();
        for incident in self.incidents.values_mut() {
            if incident.resolved {
                continue;
            }
            if now.saturating_sub(incident.last_notified_at) < REPEAT_INTERVAL_SECS {
                continue;
            }
            incident.last_notified_at = now;
            due.push((
                incident.key.clone(),
                incident.incident_id.clone(),
                incident.email_delivered,
                incident.webhook_delivered,
            ));
        }
        for (key, incident_id, email_ok, webhook_ok) in due {
            if email_ok {
                self.push_channel(
                    &key,
                    &incident_id,
                    AlertChannel::Email,
                    AlertKind::Repeat,
                    now,
                );
            }
            if webhook_ok {
                self.push_channel(
                    &key,
                    &incident_id,
                    AlertChannel::Webhook,
                    AlertKind::Repeat,
                    now,
                );
            }
        }
    }

    fn push_channel(
        &mut self,
        key: &IncidentKey,
        incident_id: &str,
        channel: AlertChannel,
        kind: AlertKind,
        now: i64,
    ) {
        self.outbox.push(OutboxEntry {
            dispatch: AlertDispatch {
                incident_id: incident_id.to_string(),
                channel,
                kind,
                node: key.node,
                service: key.service.clone(),
                failure_class: key.failure_class.clone(),
                attempt: 1,
            },
            next_attempt_at: now,
            delivered: false,
        });
    }

    fn drop_pending(&mut self, incident_id: &str) {
        self.outbox.retain(|entry| {
            entry.dispatch.incident_id != incident_id || entry.dispatch.kind == AlertKind::Recover
        });
    }

    fn due(&self, now: i64) -> Vec<AlertDispatch> {
        self.outbox
            .iter()
            .filter(|entry| !entry.delivered && entry.next_attempt_at <= now)
            .map(|entry| entry.dispatch.clone())
            .collect()
    }
}

/// Failure class for mutual and external probe paths. Other paths are ignored.
pub fn failure_class_for_path(path: &str) -> Option<String> {
    match path {
        PATH_DIRECT | PATH_ONION | PATH_EXTERNAL_CLEARNET | PATH_EXTERNAL_ONION => {
            Some(format!("probe:{path}"))
        }
        _ => None,
    }
}

fn node_name(node: NodeId) -> &'static str {
    match node {
        NodeId::Surmount1 => "surmount-1",
        NodeId::Surmount2 => "surmount-2",
        NodeId::Witness => "surmount-witness",
    }
}

fn backoff_secs(attempt: u32) -> i64 {
    // `attempt` is the upcoming try (2, 3, ...). First retry waits 1 second.
    let exp = attempt.saturating_sub(2).min(9);
    let delay = 1_i64.checked_shl(exp).unwrap_or(BACKOFF_CAP_SECS);
    delay.min(BACKOFF_CAP_SECS)
}
