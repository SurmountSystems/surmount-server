//! In-memory DnsSwitcher test double. Product [`crate::HaDns`] stores
//! [`crate::HickoryAuthZone`], not this type.

use std::sync::Mutex;

use crate::types::{DnsApplyReport, DnsError, DnsState, DnsUpdate, Epoch};

pub trait DnsSwitcher {
    fn apply(&self, update: &DnsUpdate) -> Result<DnsApplyReport, DnsError>;
    fn read_current(&self) -> Result<DnsState, DnsError>;
}

struct Inner {
    zone: String,
    records: Vec<crate::types::DnsRecord>,
    epoch: Epoch,
}

pub struct InMemorySwitcher {
    inner: Mutex<Inner>,
}

impl InMemorySwitcher {
    pub fn new(zone: impl Into<String>) -> Self {
        Self {
            inner: Mutex::new(Inner {
                zone: zone.into(),
                records: Vec::new(),
                epoch: Epoch(0),
            }),
        }
    }

    pub fn with_records(zone: impl Into<String>, records: Vec<crate::types::DnsRecord>) -> Self {
        Self {
            inner: Mutex::new(Inner {
                zone: zone.into(),
                records,
                epoch: Epoch(0),
            }),
        }
    }

    /// Replace the zone with a full snapshot after local mutation.
    /// Merge `apply` only adds; DNS-01 cleanup must drop its own TXT value.
    pub fn commit_snapshot(
        &self,
        zone: &str,
        records: Vec<crate::types::DnsRecord>,
        epoch: Epoch,
    ) -> Result<DnsApplyReport, DnsError> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| DnsError::retry("ha-dns zone mutex poisoned"))?;
        if zone != inner.zone {
            return Err(DnsError::refuse(format!(
                "zone mismatch: expected {}, got {zone}",
                inner.zone
            )));
        }
        if epoch.0 < inner.epoch.0 {
            return Err(DnsError::refuse(format!(
                "stale epoch {} is behind observed {}",
                epoch.0, inner.epoch.0
            )));
        }
        inner.records = records;
        inner.epoch = epoch;
        Ok(DnsApplyReport {
            applied: true,
            epoch: inner.epoch,
            records: inner.records.clone(),
        })
    }
}

impl DnsSwitcher for InMemorySwitcher {
    fn apply(&self, update: &DnsUpdate) -> Result<DnsApplyReport, DnsError> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| DnsError::retry("ha-dns zone mutex poisoned"))?;
        if update.zone != inner.zone {
            return Err(DnsError::refuse(format!(
                "zone mismatch: expected {}, got {}",
                inner.zone, update.zone
            )));
        }
        if update.fence.epoch.0 < inner.epoch.0 {
            return Err(DnsError::refuse(format!(
                "stale epoch {} is behind observed {}",
                update.fence.epoch.0, inner.epoch.0
            )));
        }
        for record in &update.records {
            if !inner
                .records
                .iter()
                .any(|existing| existing.same_rr(record))
            {
                inner.records.push(record.clone());
            }
        }
        inner.epoch = update.fence.epoch;
        Ok(DnsApplyReport {
            applied: true,
            epoch: inner.epoch,
            records: inner.records.clone(),
        })
    }

    fn read_current(&self) -> Result<DnsState, DnsError> {
        let inner = self
            .inner
            .lock()
            .map_err(|_| DnsError::retry("ha-dns zone mutex poisoned"))?;
        Ok(DnsState {
            zone: inner.zone.clone(),
            records: inner.records.clone(),
            observed_epoch: Some(inner.epoch),
        })
    }
}
