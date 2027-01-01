//! DNS and onion switch journal (spec 5.2).
//!
//! Failover TTL is 60 seconds. Stale-epoch updates are refused. The journal
//! persists pending DNS and onion publication so `recover_pending` resumes
//! an incomplete switch idempotently.

use std::fs;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::types::{
    Epoch, FAILOVER_TTL_SECONDS, FenceToken, HA_DNS_CONTROL_SOCK, NodeId, SlotColor,
};

/// Zone name used for runtime blue-green and failback DNS switches.
pub const DEFAULT_ZONE: &str = "surmount.systems";

/// Runtime DNS switch kinds the live service submits (not boot-only recover).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeDnsKind {
    Recover,
    BlueGreen {
        service: String,
        slot: SlotColor,
        epoch: Epoch,
        writer: NodeId,
    },
    Failback {
        epoch: Epoch,
        writer: NodeId,
        slot: SlotColor,
    },
}

/// TEST-NET-3 stand-ins matching ha-dns. Not provisioned host addresses.
pub fn stand_in_apex_a(node: NodeId) -> &'static str {
    match node {
        NodeId::Surmount1 => "203.0.113.10",
        NodeId::Surmount2 => "203.0.113.20",
        NodeId::Witness => "203.0.113.30",
    }
}

pub fn switch_update(
    zone: impl Into<String>,
    epoch: Epoch,
    writer: NodeId,
    slot: SlotColor,
    name: impl Into<String>,
    value: impl Into<String>,
) -> DnsUpdate {
    DnsUpdate {
        zone: zone.into(),
        fence: FenceToken {
            epoch,
            writer,
            slot,
            lease_id: format!("lease-{}", epoch.0),
        },
        records: vec![DnsRecord {
            name: name.into(),
            record_type: "A".to_string(),
            value: value.into(),
            ttl: FAILOVER_TTL_SECONDS,
        }],
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublicationKind {
    Dns,
    Onion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublicationStatus {
    Pending,
    Published,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SwitchJournalEntry {
    pub kind: PublicationKind,
    pub status: PublicationStatus,
    pub update: DnsUpdate,
    pub onion: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PersistedSwitchJournal {
    current_epoch: Epoch,
    active_node: NodeId,
    slot_ready: Option<(String, SlotColor, Epoch)>,
    last: Option<DnsState>,
    entries: Vec<SwitchJournalEntry>,
    published_onion: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DnsRecord {
    pub name: String,
    pub record_type: String,
    pub value: String,
    pub ttl: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DnsUpdate {
    pub zone: String,
    pub fence: FenceToken,
    pub records: Vec<DnsRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DnsState {
    pub zone: String,
    pub epoch: Epoch,
    pub active_node: NodeId,
    pub records: Vec<DnsRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DnsApplyReport {
    pub zone: String,
    pub epoch: Epoch,
    pub active_node: NodeId,
    pub applied: bool,
    pub waited_for_slot: bool,
}

/// Published DNS a reader consumes after `apply_dns` (file + HA DNS socket).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublishedDns {
    pub zone: String,
    pub epoch: Epoch,
    pub active_node: NodeId,
    pub records: Vec<DnsRecord>,
    #[serde(default)]
    pub onion: Option<String>,
    pub applied: bool,
}

pub struct DnsJournal {
    current_epoch: Epoch,
    active_node: NodeId,
    slot_ready: Option<(String, SlotColor, Epoch)>,
    last: Option<DnsState>,
    persist_path: Option<PathBuf>,
    entries: Vec<SwitchJournalEntry>,
    published_onion: Option<String>,
    consumed: Option<PublishedDns>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DnsError {
    StaleEpoch {
        current: u64,
        attempted: u64,
    },
    SlotNotReady {
        service: String,
        epoch: Epoch,
        slot: SlotColor,
    },
    InvalidTtl {
        got: u32,
    },
    EmptyUpdate,
    Journal {
        detail: String,
    },
}

impl std::fmt::Display for DnsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::StaleEpoch { current, attempted } => {
                write!(f, "stale DNS epoch {attempted} (have {current})")
            }
            Self::SlotNotReady {
                service,
                epoch,
                slot,
            } => write!(
                f,
                "slot for {service} is not ready at epoch {} ({slot:?})",
                epoch.0
            ),
            Self::InvalidTtl { got } => write!(f, "failover TTL {got} is not 60"),
            Self::EmptyUpdate => f.write_str("DNS update has no records"),
            Self::Journal { detail } => write!(f, "switch journal: {detail}"),
        }
    }
}

impl std::error::Error for DnsError {}

impl DnsJournal {
    pub fn new(current_epoch: Epoch) -> Self {
        Self {
            current_epoch,
            active_node: NodeId::Surmount1,
            slot_ready: None,
            last: None,
            persist_path: None,
            entries: Vec::new(),
            published_onion: None,
            consumed: None,
        }
    }

    /// Persist the journal at `path`. Crash before apply leaves pending entries.
    pub fn with_persist_path(current_epoch: Epoch, path: impl AsRef<Path>) -> Self {
        let mut journal = Self::new(current_epoch);
        journal.persist_path = Some(path.as_ref().to_path_buf());
        journal
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self, DnsError> {
        let path = path.as_ref().to_path_buf();
        let bytes = fs::read(&path).map_err(|e| DnsError::Journal {
            detail: e.to_string(),
        })?;
        let persisted: PersistedSwitchJournal =
            serde_json::from_slice(&bytes).map_err(|e| DnsError::Journal {
                detail: e.to_string(),
            })?;
        let published_path = Self::published_path(&path);
        let consumed = match Self::read_published(&published_path) {
            Ok(published) => Some(published),
            Err(_) => persisted.last.as_ref().map(|last| PublishedDns {
                zone: last.zone.clone(),
                epoch: last.epoch,
                active_node: last.active_node,
                records: last.records.clone(),
                onion: persisted.published_onion.clone(),
                applied: true,
            }),
        };
        Ok(Self {
            current_epoch: persisted.current_epoch,
            active_node: persisted.active_node,
            slot_ready: persisted.slot_ready,
            last: persisted.last,
            persist_path: Some(path),
            entries: persisted.entries,
            published_onion: persisted.published_onion,
            consumed,
        })
    }

    /// Open a durable journal, or start a new one at `path` when the file is missing.
    pub fn open_or_new(path: impl AsRef<Path>, current_epoch: Epoch) -> Result<Self, DnsError> {
        let path = path.as_ref();
        if path.exists() {
            Self::open(path)
        } else {
            Ok(Self::with_persist_path(current_epoch, path))
        }
    }

    pub fn persist_path(&self) -> Option<&Path> {
        self.persist_path.as_deref()
    }

    /// In-process reader of the last DNS `apply_dns` published.
    pub fn last_published(&self) -> Option<&PublishedDns> {
        self.consumed.as_ref()
    }

    /// Durable published-dns.json next to the switch journal.
    pub fn published_path(journal_path: impl AsRef<Path>) -> PathBuf {
        journal_path.as_ref().with_file_name("published-dns.json")
    }

    /// File reader of published DNS (`published-dns.json`).
    pub fn read_published(path: impl AsRef<Path>) -> Result<PublishedDns, DnsError> {
        let bytes = fs::read(path.as_ref()).map_err(|e| DnsError::Journal {
            detail: e.to_string(),
        })?;
        serde_json::from_slice(&bytes).map_err(|e| DnsError::Journal {
            detail: e.to_string(),
        })
    }

    pub fn current_epoch(&self) -> Epoch {
        self.current_epoch
    }

    pub fn mark_slot_ready(&mut self, service: impl Into<String>, slot: SlotColor, epoch: Epoch) {
        self.slot_ready = Some((service.into(), slot, epoch));
        let _ = self.flush();
    }

    pub fn last_state(&self) -> Option<&DnsState> {
        self.last.as_ref()
    }

    pub fn active_node(&self) -> NodeId {
        self.active_node
    }

    pub fn published_onion(&self) -> Option<&str> {
        self.published_onion.as_deref()
    }

    pub fn pending_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.status == PublicationStatus::Pending)
            .count()
    }

    /// Persist pending DNS (and optional onion) without applying. Models a crash.
    pub fn stage_incomplete(
        &mut self,
        update: DnsUpdate,
        onion: Option<String>,
    ) -> Result<(), DnsError> {
        self.validate_update(&update)?;
        self.entries.push(SwitchJournalEntry {
            kind: PublicationKind::Dns,
            status: PublicationStatus::Pending,
            update: update.clone(),
            onion: None,
        });
        if onion.is_some() {
            self.entries.push(SwitchJournalEntry {
                kind: PublicationKind::Onion,
                status: PublicationStatus::Pending,
                update,
                onion,
            });
        }
        self.flush()?;
        Ok(())
    }

    pub fn submit(&mut self, update: DnsUpdate) -> Result<DnsApplyReport, DnsError> {
        self.submit_switch(update, None)
    }

    /// Runtime DNS switch. Blue-green, failback, and recover_pending submit
    /// here; boot recover is the same path, not a separate write.
    pub fn submit_runtime(
        &mut self,
        kind: RuntimeDnsKind,
    ) -> Result<Vec<DnsApplyReport>, DnsError> {
        match kind {
            RuntimeDnsKind::Recover => self.recover_pending(),
            RuntimeDnsKind::BlueGreen {
                service,
                slot,
                epoch,
                writer,
            } => {
                self.mark_slot_ready(service, slot, epoch);
                let update = switch_update(
                    DEFAULT_ZONE,
                    epoch,
                    writer,
                    slot,
                    DEFAULT_ZONE,
                    stand_in_apex_a(writer),
                );
                self.submit(update).map(|report| vec![report])
            }
            RuntimeDnsKind::Failback {
                epoch,
                writer,
                slot,
            } => {
                self.mark_slot_ready(DEFAULT_ZONE, slot, epoch);
                let update = switch_update(
                    DEFAULT_ZONE,
                    epoch,
                    writer,
                    slot,
                    DEFAULT_ZONE,
                    stand_in_apex_a(writer),
                );
                self.submit(update).map(|report| vec![report])
            }
        }
    }

    pub fn submit_switch(
        &mut self,
        update: DnsUpdate,
        onion: Option<String>,
    ) -> Result<DnsApplyReport, DnsError> {
        self.stage_incomplete(update, onion)?;
        let reports = self.recover_pending()?;
        reports.into_iter().next().ok_or(DnsError::EmptyUpdate)
    }

    /// Resume incomplete DNS/onion publication. Not a no-op when pending exists.
    pub fn recover_pending(&mut self) -> Result<Vec<DnsApplyReport>, DnsError> {
        let pending_idx: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| entry.status == PublicationStatus::Pending)
            .map(|(i, _)| i)
            .collect();
        if pending_idx.is_empty() {
            return Ok(Vec::new());
        }
        let mut reports = Vec::new();
        for i in pending_idx {
            let entry = self.entries[i].clone();
            match entry.kind {
                PublicationKind::Dns => {
                    self.validate_update(&entry.update)?;
                    reports.push(self.apply_dns(entry.update));
                }
                PublicationKind::Onion => {
                    self.published_onion = entry.onion;
                    self.write_published()?;
                }
            }
            self.entries[i].status = PublicationStatus::Published;
            self.flush()?;
        }
        Ok(reports)
    }

    fn validate_update(&self, update: &DnsUpdate) -> Result<(), DnsError> {
        if update.records.is_empty() {
            return Err(DnsError::EmptyUpdate);
        }
        if update.fence.epoch < self.current_epoch {
            return Err(DnsError::StaleEpoch {
                current: self.current_epoch.0,
                attempted: update.fence.epoch.0,
            });
        }
        for rec in &update.records {
            if rec.ttl != FAILOVER_TTL_SECONDS {
                return Err(DnsError::InvalidTtl { got: rec.ttl });
            }
        }
        match &self.slot_ready {
            Some((_, slot, epoch))
                if *epoch == update.fence.epoch && *slot == update.fence.slot =>
            {
                Ok(())
            }
            Some((service, slot, epoch)) => Err(DnsError::SlotNotReady {
                service: service.clone(),
                epoch: *epoch,
                slot: *slot,
            }),
            None => Err(DnsError::SlotNotReady {
                service: update.zone.clone(),
                epoch: update.fence.epoch,
                slot: update.fence.slot,
            }),
        }
    }

    /// Apply DNS on the running path. Persists applied records and onion.
    pub fn apply_dns(&mut self, update: DnsUpdate) -> DnsApplyReport {
        self.current_epoch = update.fence.epoch;
        self.active_node = update.fence.writer;
        self.last = Some(DnsState {
            zone: update.zone.clone(),
            epoch: update.fence.epoch,
            active_node: update.fence.writer,
            records: update.records,
        });
        let report = DnsApplyReport {
            zone: update.zone,
            epoch: update.fence.epoch,
            active_node: update.fence.writer,
            applied: true,
            waited_for_slot: true,
        };
        let _ = self.flush();
        let _ = self.write_published();
        report
    }

    fn write_published(&mut self) -> Result<(), DnsError> {
        let Some(last) = &self.last else {
            return Ok(());
        };
        let published = PublishedDns {
            zone: last.zone.clone(),
            epoch: last.epoch,
            active_node: last.active_node,
            records: last.records.clone(),
            onion: self.published_onion.clone(),
            applied: true,
        };
        let Some(path) = &self.persist_path else {
            self.consumed = Some(published.clone());
            notify_ha_dns_reader(&published);
            return Ok(());
        };
        let dest = Self::published_path(path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| DnsError::Journal {
                detail: e.to_string(),
            })?;
        }
        let tmp = dest.with_extension("json.tmp");
        let bytes = serde_json::to_vec_pretty(&published).map_err(|e| DnsError::Journal {
            detail: e.to_string(),
        })?;
        fs::write(&tmp, &bytes).map_err(|e| DnsError::Journal {
            detail: e.to_string(),
        })?;
        fs::rename(&tmp, &dest).map_err(|e| DnsError::Journal {
            detail: e.to_string(),
        })?;
        let from_disk = Self::read_published(&dest)?;
        self.consumed = Some(from_disk.clone());
        notify_ha_dns_reader(&from_disk);
        Ok(())
    }

    fn flush(&self) -> Result<(), DnsError> {
        let Some(path) = &self.persist_path else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| DnsError::Journal {
                detail: e.to_string(),
            })?;
        }
        let persisted = PersistedSwitchJournal {
            current_epoch: self.current_epoch,
            active_node: self.active_node,
            slot_ready: self.slot_ready.clone(),
            last: self.last.clone(),
            entries: self.entries.clone(),
            published_onion: self.published_onion.clone(),
        };
        let bytes = serde_json::to_vec_pretty(&persisted).map_err(|e| DnsError::Journal {
            detail: e.to_string(),
        })?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, &bytes).map_err(|e| DnsError::Journal {
            detail: e.to_string(),
        })?;
        fs::rename(&tmp, path).map_err(|e| DnsError::Journal {
            detail: e.to_string(),
        })?;
        Ok(())
    }
}

/// Live HA DNS reader (`HA_DNS_CONTROL_SOCK`). Missing socket is not an error.
fn notify_ha_dns_reader(published: &PublishedDns) {
    let sock = Path::new(HA_DNS_CONTROL_SOCK);
    if !sock.exists() {
        return;
    }
    let Ok(stream) = UnixStream::connect(sock) else {
        return;
    };
    let _ = stream.set_nonblocking(true);
    let Ok(mut bytes) = serde_json::to_vec(published) else {
        return;
    };
    bytes.push(b'\n');
    let mut stream = stream;
    let _ = stream.write_all(&bytes);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn failover_update(epoch: Epoch, writer: NodeId, slot: SlotColor) -> DnsUpdate {
        DnsUpdate {
            zone: "surmount.systems".to_string(),
            fence: FenceToken {
                epoch,
                writer,
                slot,
                lease_id: "lease-1".to_string(),
            },
            records: vec![DnsRecord {
                name: "surmount.systems".to_string(),
                record_type: "A".to_string(),
                value: "203.0.113.10".to_string(),
                ttl: FAILOVER_TTL_SECONDS,
            }],
        }
    }

    #[test]
    fn dns_update_waits_for_new_slot_ready() {
        let mut journal = DnsJournal::new(Epoch(1));
        let update = failover_update(Epoch(2), NodeId::Surmount2, SlotColor::Green);
        let err = journal
            .submit(update.clone())
            .expect_err("must wait for slot");
        assert_eq!(
            err,
            DnsError::SlotNotReady {
                service: "surmount.systems".to_string(),
                epoch: Epoch(2),
                slot: SlotColor::Green,
            }
        );

        journal.mark_slot_ready("management-ui", SlotColor::Green, Epoch(2));
        let report = journal.submit(update).expect("slot ready");
        assert!(report.applied);
        assert!(report.waited_for_slot);
        assert_eq!(report.epoch, Epoch(2));
        assert_eq!(report.active_node, NodeId::Surmount2);
        assert_eq!(journal.active_node(), NodeId::Surmount2);
        assert_eq!(journal.last_state().map(|s| s.epoch), Some(Epoch(2)));

        let stale = failover_update(Epoch(1), NodeId::Surmount1, SlotColor::Blue);
        journal.mark_slot_ready("management-ui", SlotColor::Blue, Epoch(1));
        let err = journal.submit(stale).expect_err("stale epoch");
        assert_eq!(
            err,
            DnsError::StaleEpoch {
                current: 2,
                attempted: 1
            }
        );
    }

    #[test]
    fn ingress_switch_journal_recovers_partial_dns_failure() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("surmount-ingress-switch-journal-{nanos}"));
        fs::create_dir_all(&dir).expect("temp journal dir");
        let path = dir.join("switch-journal.json");

        let mut journal = DnsJournal::with_persist_path(Epoch(1), &path);
        journal.mark_slot_ready("management-ui", SlotColor::Green, Epoch(2));
        let update = failover_update(Epoch(2), NodeId::Surmount2, SlotColor::Green);
        journal
            .stage_incomplete(update, Some("testonionaddress.onion".to_string()))
            .expect("persist pending dns and onion");
        assert!(journal.last_state().is_none());
        assert_eq!(journal.active_node(), NodeId::Surmount1);
        assert_eq!(journal.pending_count(), 2);
        drop(journal);

        let mut recovered = DnsJournal::open(&path).expect("reopen switch journal");
        assert!(recovered.last_state().is_none());
        assert_eq!(recovered.published_onion(), None);
        let reports = recovered
            .recover_pending()
            .expect("resume incomplete DNS/onion publication");
        assert_eq!(reports.len(), 1);
        assert!(reports[0].applied);
        assert_eq!(reports[0].epoch, Epoch(2));
        assert_eq!(reports[0].active_node, NodeId::Surmount2);
        assert_eq!(recovered.active_node(), NodeId::Surmount2);
        assert_eq!(recovered.published_onion(), Some("testonionaddress.onion"));
        assert_eq!(recovered.pending_count(), 0);

        let again = recovered.recover_pending().expect("idempotent recover");
        assert!(again.is_empty());
        assert_eq!(recovered.active_node(), NodeId::Surmount2);
        assert_eq!(recovered.published_onion(), Some("testonionaddress.onion"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_dns_publishes_for_in_process_and_file_readers() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("surmount-published-dns-{nanos}"));
        fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("switch-journal.json");
        let mut journal = DnsJournal::with_persist_path(Epoch(1), &path);
        let reports = journal
            .submit_runtime(RuntimeDnsKind::BlueGreen {
                service: "management-ui".to_string(),
                slot: SlotColor::Green,
                epoch: Epoch(2),
                writer: NodeId::Surmount2,
            })
            .expect("runtime blue-green submit");
        assert_eq!(reports.len(), 1);
        assert!(reports[0].applied);
        let published = journal
            .last_published()
            .expect("in-process reader consumes published dns");
        assert!(published.applied);
        assert_eq!(published.active_node, NodeId::Surmount2);
        assert_eq!(published.epoch, Epoch(2));
        let from_disk = DnsJournal::read_published(DnsJournal::published_path(&path))
            .expect("file reader consumes published-dns.json");
        assert_eq!(from_disk, published.clone());
        let reopened = DnsJournal::open(&path).expect("open consumes published-dns.json");
        assert_eq!(reopened.last_published().cloned(), Some(from_disk.clone()));

        let failback = journal
            .submit_runtime(RuntimeDnsKind::Failback {
                epoch: Epoch(3),
                writer: NodeId::Surmount1,
                slot: SlotColor::Blue,
            })
            .expect("runtime failback submit");
        assert_eq!(failback[0].active_node, NodeId::Surmount1);
        assert_eq!(
            journal.last_published().map(|p| p.active_node),
            Some(NodeId::Surmount1)
        );
        let recovered = journal
            .submit_runtime(RuntimeDnsKind::Recover)
            .expect("runtime recover_pending submit");
        assert!(recovered.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }
}
