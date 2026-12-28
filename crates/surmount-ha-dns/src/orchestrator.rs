//! Glue: per-host DNS-01 + DKIM public records on Hickory authoritative DNS.
//!
//! surmount-1 is the initial published NS/A target. surmount-2 is used only
//! after [`HaDns::failover`]. Host private keys never move.
//! Product [`HaDns`] stores [`HickoryAuthZone`], not the InMemorySwitcher test double.

use std::sync::Mutex;

use crate::dkim::{dkim_public_txt, dkim_rr_name, selectors_for_host};
use crate::dns01::{insert_challenge_txt, remove_challenge_txt};
use crate::hickory_auth::HickoryAuthZone;
use crate::identity::contains_private_pem;
use crate::switcher::DnsSwitcher;
use crate::types::{
    DnsApplyReport, DnsError, DnsRecord, DnsState, DnsUpdate, Epoch, FAILOVER_TTL, NodeId,
};

pub const DEFAULT_ZONE: &str = "surmount.systems";

/// TEST-NET-3 stand-ins for published apex A. Not provisioned host addresses.
const APEX_A_SURMOUNT_1: &str = "203.0.113.10";
const APEX_A_SURMOUNT_2: &str = "203.0.113.20";
const APEX_A_WITNESS: &str = "203.0.113.30";

pub struct HaDns {
    switcher: HickoryAuthZone,
    primary: NodeId,
    dns_target: Mutex<NodeId>,
}

impl HaDns {
    pub fn new() -> Self {
        let primary = NodeId::Surmount1;
        Self {
            switcher: HickoryAuthZone::with_records(DEFAULT_ZONE, target_records(primary)),
            primary,
            dns_target: Mutex::new(primary),
        }
    }

    /// Product switcher: Hickory authoritative zone that serves UDP TXT.
    pub fn zone(&self) -> &HickoryAuthZone {
        &self.switcher
    }

    /// Designated primary. Always surmount-1; failover does not rewrite it.
    pub fn primary(&self) -> NodeId {
        self.primary
    }

    /// Currently published NS/A target. surmount-1 until [`Self::failover`].
    pub fn dns_target(&self) -> NodeId {
        self.dns_target
            .lock()
            .map(|guard| *guard)
            .unwrap_or(self.primary)
    }

    /// Publish NS/A (and public DKIM TXT) for surmount-2. Private keys stay put.
    pub fn failover(&self) -> Result<DnsState, DnsError> {
        self.replace_published_target(NodeId::Surmount2)?;
        {
            let mut guard = self
                .dns_target
                .lock()
                .map_err(|_| DnsError::retry("ha-dns dns-target mutex poisoned"))?;
            *guard = NodeId::Surmount2;
        }
        self.publish_dkim(NodeId::Surmount2.as_str())
    }

    pub fn publish_dns01(&self, host: &str, value: &str) -> Result<DnsState, DnsError> {
        if contains_private_pem(host) || contains_private_pem(value) {
            return Err(DnsError::refuse(
                "HaDns must not copy a private key into DNS",
            ));
        }
        let mut state = self.switcher.read_current()?;
        insert_challenge_txt(&mut state.records, host, value);
        self.write_records(state.records, 1)
    }

    pub fn clear_dns01(&self, host: &str, value: &str) -> Result<DnsState, DnsError> {
        let mut state = self.switcher.read_current()?;
        remove_challenge_txt(&mut state.records, host, value);
        self.write_records(state.records, 1)
    }

    pub fn publish_dkim(&self, host: &str) -> Result<DnsState, DnsError> {
        let mut state = self.switcher.read_current()?;
        for selector in selectors_for_host(host) {
            let record = DnsRecord::new(
                dkim_rr_name(&selector),
                "TXT",
                dkim_public_txt(&selector),
                FAILOVER_TTL,
            );
            if !state
                .records
                .iter()
                .any(|existing| existing.same_rr(&record))
            {
                state.records.push(record);
            }
        }
        self.write_records(state.records, 1)
    }

    pub fn apply(&self, update: &DnsUpdate) -> Result<DnsApplyReport, DnsError> {
        self.switcher.apply(update)
    }

    pub fn read_current(&self) -> Result<DnsState, DnsError> {
        self.switcher.read_current()
    }

    fn write_records(&self, records: Vec<DnsRecord>, min_epoch: u64) -> Result<DnsState, DnsError> {
        for record in &records {
            refuse_private_record(record)?;
        }
        let observed = self
            .switcher
            .read_current()?
            .observed_epoch
            .map(|epoch| epoch.0)
            .unwrap_or(0);
        let epoch = Epoch(observed.max(min_epoch));
        let report = self
            .switcher
            .commit_snapshot(DEFAULT_ZONE, records, epoch)?;
        Ok(DnsState {
            zone: DEFAULT_ZONE.to_string(),
            records: report.records,
            observed_epoch: Some(report.epoch),
        })
    }

    fn replace_published_target(&self, node: NodeId) -> Result<DnsState, DnsError> {
        let mut state = self.switcher.read_current()?;
        strip_failover_targets(&mut state.records);
        for record in target_records(node) {
            refuse_private_record(&record)?;
            state.records.push(record);
        }
        for record in &state.records {
            refuse_private_record(record)?;
        }
        self.write_records(state.records, 1)
    }
}

impl Default for HaDns {
    fn default() -> Self {
        Self::new()
    }
}

fn ns_for(node: NodeId) -> String {
    format!("{}.{}.", node.as_str(), DEFAULT_ZONE)
}

fn a_for(node: NodeId) -> &'static str {
    match node {
        NodeId::Surmount1 => APEX_A_SURMOUNT_1,
        NodeId::Surmount2 => APEX_A_SURMOUNT_2,
        NodeId::Witness => APEX_A_WITNESS,
    }
}

fn target_records(node: NodeId) -> Vec<DnsRecord> {
    vec![
        DnsRecord::new("@", "NS", ns_for(node), FAILOVER_TTL),
        DnsRecord::new("@", "A", a_for(node), FAILOVER_TTL),
    ]
}

fn strip_failover_targets(records: &mut Vec<DnsRecord>) {
    records.retain(|r| !(r.name == "@" && (r.record_type == "NS" || r.record_type == "A")));
}

fn refuse_private_record(record: &DnsRecord) -> Result<(), DnsError> {
    if contains_private_pem(&record.name) || contains_private_pem(&record.value) {
        return Err(DnsError::refuse(
            "HaDns must not copy a private key into DNS",
        ));
    }
    Ok(())
}
