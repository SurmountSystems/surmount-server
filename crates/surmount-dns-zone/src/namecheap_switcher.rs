//! Namecheap XML [`DnsSwitcher`](crate::ha::DnsSwitcher). getHosts then setHosts.
//!
//! Wraps the live XML client in `surmount-acme-namecheap`. That client has no
//! URL argument; [`NamecheapDnsSwitcher::api_base`] is applied via
//! `SURMOUNT_DNS_ZONE_NAMECHEAP_API_BASE` under a process lock. Never log ApiKey.
//!
//! See [getHosts](https://www.namecheap.com/support/api/methods/domains-dns/get-hosts/)
//! and [setHosts](https://www.namecheap.com/support/api/methods/domains-dns/set-hosts/)
//! (accessed: 2026-09-07).

use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::Mutex;

use crate::ha::{
    DnsApplyReport, DnsError, DnsRecord, DnsState, DnsSwitcher, DnsUpdate, Epoch,
    looks_like_private_key_material, upsert_record,
};

const LIVE_PREFIX: &str = "dns-zone-namecheap";
const API_BASE_ENV: &str = "SURMOUNT_DNS_ZONE_NAMECHEAP_API_BASE";

static LIVE_API_BASE_LOCK: Mutex<()> = Mutex::new(());

/// Product Namecheap XML adapter. ClientIp is laptop egress, not the VPS.
pub struct NamecheapDnsSwitcher {
    pub api_base: String,
    pub api_user: String,
    api_key: String,
    /// ClientIp is who calls the API (laptop egress), not the VPS.
    pub client_ip: String,
    pub sld: String,
    pub tld: String,
    epoch: Mutex<Epoch>,
}

impl fmt::Debug for NamecheapDnsSwitcher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NamecheapDnsSwitcher")
            .field("api_base", &self.api_base)
            .field("api_user", &self.api_user)
            .field("api_key", &"<redacted>")
            .field("client_ip", &self.client_ip)
            .field("sld", &self.sld)
            .field("tld", &self.tld)
            .finish()
    }
}

impl NamecheapDnsSwitcher {
    pub fn new(
        api_base: impl Into<String>,
        api_user: impl Into<String>,
        api_key: impl Into<String>,
        client_ip: impl Into<String>,
        sld: impl Into<String>,
        tld: impl Into<String>,
    ) -> Self {
        Self {
            api_base: api_base.into(),
            api_user: api_user.into(),
            api_key: api_key.into(),
            client_ip: client_ip.into(),
            sld: sld.into(),
            tld: tld.into(),
            epoch: Mutex::new(Epoch(0)),
        }
    }

    pub fn zone_name(&self) -> String {
        format!("{}.{}", self.sld, self.tld)
    }

    fn acme_credentials(&self) -> surmount_acme_namecheap::cred::Credentials {
        surmount_acme_namecheap::cred::Credentials {
            api_user: self.api_user.clone(),
            api_key: self.api_key.clone(),
            user_name: self.api_user.clone(),
            client_ip: self.client_ip.clone(),
            sld: self.sld.clone(),
            tld: self.tld.clone(),
            settle_secs: 0,
            txt_ttl: 60,
            path: PathBuf::from("/nonexistent-surmount-dns-zone-namecheap.env"),
        }
    }

    fn with_live_client<T, F>(&self, f: F) -> Result<T, DnsError>
    where
        F: FnOnce(&surmount_acme_namecheap::cred::Credentials) -> Result<T, anyhow::Error>,
    {
        if self.api_base.trim().is_empty() {
            return Err(DnsError::refuse("Namecheap API base URL is required"));
        }
        if self.sld.trim().is_empty() || self.tld.trim().is_empty() {
            return Err(DnsError::refuse("Namecheap SLD and TLD are required"));
        }
        let _lock = LIVE_API_BASE_LOCK
            .lock()
            .map_err(|_| DnsError::retry("Namecheap API base mutex poisoned"))?;
        let prev = std::env::var(API_BASE_ENV).ok();
        let _restore = EnvRestore {
            key: API_BASE_ENV,
            prev,
        };
        // SAFETY: LIVE_API_BASE_LOCK serializes this process-global env key.
        // The live XML client has no URL argument (acme-namecheap is read-only).
        unsafe {
            std::env::set_var(API_BASE_ENV, &self.api_base);
        }
        let cred = self.acme_credentials();
        f(&cred).map_err(map_live_err)
    }
}

struct EnvRestore {
    key: &'static str,
    prev: Option<String>,
}

impl Drop for EnvRestore {
    fn drop(&mut self) {
        // SAFETY: paired with with_live_client; LIVE_API_BASE_LOCK is still held.
        unsafe {
            match self.prev.as_ref() {
                Some(v) => std::env::set_var(self.key, v),
                None => std::env::remove_var(self.key),
            }
        }
    }
}

fn map_live_err(err: anyhow::Error) -> DnsError {
    let message = err.to_string();
    let low = message.to_ascii_lowercase();
    if low.contains("wipe")
        || low.contains("blocked")
        || low.contains("missing emailtype")
        || low.contains("private key")
        || low.contains("credentials rejected")
        || low.contains("api base url is required")
    {
        DnsError::refuse(message)
    } else {
        DnsError::retry(message)
    }
}

fn refuse_private_keys(records: &[DnsRecord]) -> Result<(), DnsError> {
    for rec in records {
        if looks_like_private_key_material(&rec.name)
            || looks_like_private_key_material(&rec.value)
            || looks_like_private_key_material(&rec.record_type)
        {
            return Err(DnsError::refuse(
                "DNS update must not contain private key material",
            ));
        }
    }
    Ok(())
}

fn to_dns_record(r: &surmount_acme_namecheap::zone::Record) -> DnsRecord {
    DnsRecord::new(
        r.name.as_str(),
        r.r#type.as_str(),
        r.address.as_str(),
        r.ttl.parse().unwrap_or(1800),
    )
}

fn to_acme_record(rec: &DnsRecord, mx_pref: &str) -> surmount_acme_namecheap::zone::Record {
    surmount_acme_namecheap::zone::Record {
        name: rec.name.clone(),
        r#type: rec.record_type.clone(),
        address: rec.value.clone(),
        mx_pref: mx_pref.to_string(),
        ttl: rec.ttl.to_string(),
    }
}

fn lock_epoch(epoch: &Mutex<Epoch>) -> Result<std::sync::MutexGuard<'_, Epoch>, DnsError> {
    epoch
        .lock()
        .map_err(|_| DnsError::retry("NamecheapDnsSwitcher epoch mutex poisoned"))
}

impl DnsSwitcher for NamecheapDnsSwitcher {
    fn apply(&self, update: &DnsUpdate) -> Result<DnsApplyReport, DnsError> {
        refuse_private_keys(&update.records)?;
        let zone = self.zone_name();
        if update.zone != zone {
            return Err(DnsError::refuse(format!(
                "zone mismatch: switcher {zone} update {}",
                update.zone
            )));
        }
        let mut epoch = lock_epoch(&self.epoch)?;
        if update.fence.epoch.0 < epoch.0 {
            return Err(DnsError::refuse(format!(
                "stale epoch {} (have {})",
                update.fence.epoch, *epoch
            )));
        }
        let merged = self.with_live_client(|cred| {
            let hosts =
                surmount_acme_namecheap::hook::live::get_hosts_with_prefix(cred, LIVE_PREFIX)?;
            let email_type = hosts.email_type;
            let mut prefs: HashMap<(String, String, String), String> = HashMap::new();
            let mut current: Vec<DnsRecord> = Vec::new();
            for r in &hosts.records {
                prefs.insert(
                    (r.name.clone(), r.r#type.clone(), r.address.clone()),
                    r.mx_pref.clone(),
                );
                current.push(to_dns_record(r));
            }
            current.retain(|r| {
                !looks_like_private_key_material(&r.name)
                    && !looks_like_private_key_material(&r.value)
                    && !looks_like_private_key_material(&r.record_type)
            });
            for rec in update.records.iter().cloned() {
                upsert_record(&mut current, rec);
            }
            refuse_private_keys(&current).map_err(|e| anyhow::anyhow!("{e}"))?;
            let records: Vec<surmount_acme_namecheap::zone::Record> = current
                .iter()
                .map(|rec| {
                    let key = (rec.name.clone(), rec.record_type.clone(), rec.value.clone());
                    let mx = prefs.get(&key).cloned().unwrap_or_else(|| "10".into());
                    to_acme_record(rec, &mx)
                })
                .collect();
            surmount_acme_namecheap::hook::live::set_hosts_with_prefix(
                cred,
                &surmount_acme_namecheap::hook::live::Hosts {
                    records,
                    email_type,
                },
                LIVE_PREFIX,
            )?;
            Ok(current)
        })?;
        *epoch = update.fence.epoch;
        Ok(DnsApplyReport {
            applied: true,
            epoch: *epoch,
            records: merged,
        })
    }

    fn read_current(&self) -> Result<DnsState, DnsError> {
        let epoch = lock_epoch(&self.epoch)?;
        let zone = self.zone_name();
        let records = self.with_live_client(|cred| {
            let hosts =
                surmount_acme_namecheap::hook::live::get_hosts_with_prefix(cred, LIVE_PREFIX)?;
            Ok(hosts.records.iter().map(to_dns_record).collect::<Vec<_>>())
        })?;
        Ok(DnsState {
            zone,
            records,
            observed_epoch: Some(*epoch),
        })
    }
}
