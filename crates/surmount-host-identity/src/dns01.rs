//! DNS-01 TXT records. Add and remove by value so concurrent challenges stay.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::error::IdentityError;
use crate::types::Dns01TxtRecord;

/// Default ACME DNS-01 TTL (seconds).
pub const DNS01_TXT_TTL: u32 = 60;

/// In-memory set of TXT values for one challenge name.
///
/// Removing a value deletes only that value. A name-only delete would drop
/// the other host's concurrent DNS-01 challenge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Dns01TxtSet {
    pub name: String,
    values: Vec<String>,
}

impl Dns01TxtSet {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            values: Vec::new(),
        }
    }

    pub fn add(&mut self, value: impl Into<String>) {
        let value = value.into();
        if !self.values.iter().any(|v| v == &value) {
            self.values.push(value);
        }
    }

    /// Remove only this value. Other concurrent challenge values stay.
    pub fn remove_value(&mut self, value: &str) {
        self.values.retain(|v| v != value);
    }

    pub fn contains(&self, value: &str) -> bool {
        self.values.iter().any(|v| v == value)
    }

    pub fn values(&self) -> &[String] {
        &self.values
    }

    pub fn records(&self) -> Vec<Dns01TxtRecord> {
        self.values
            .iter()
            .map(|value| Dns01TxtRecord {
                name: self.name.clone(),
                value: value.clone(),
                ttl: DNS01_TXT_TTL,
            })
            .collect()
    }
}

/// Publisher interface for 2c-2 adapters. Implementations must add and
/// remove by value, never by name-only, and must never send private keys.
pub trait Dns01TxtPublisher {
    fn add_txt(&mut self, record: &Dns01TxtRecord) -> Result<(), IdentityError>;
    fn remove_txt_value(&mut self, name: &str, value: &str) -> Result<(), IdentityError>;
}

/// In-process DNS-01 zone covering every challenge name on this host.
///
/// [`Dns01TxtSet`] is one name. Generate issues several SANs, so tests and the
/// CLI use this map. Add and remove stay by value.
#[derive(Debug, Clone, Default)]
pub struct InMemoryDns01Zone {
    by_name: HashMap<String, Vec<String>>,
}

impl InMemoryDns01Zone {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn names(&self) -> Vec<String> {
        self.by_name.keys().cloned().collect()
    }

    pub fn values_for(&self, name: &str) -> &[String] {
        self.by_name.get(name).map(|v| v.as_slice()).unwrap_or(&[])
    }
}

impl Dns01TxtPublisher for InMemoryDns01Zone {
    fn add_txt(&mut self, record: &Dns01TxtRecord) -> Result<(), IdentityError> {
        let entry = self.by_name.entry(record.name.clone()).or_default();
        if !entry.iter().any(|v| v == &record.value) {
            entry.push(record.value.clone());
        }
        Ok(())
    }

    fn remove_txt_value(&mut self, name: &str, value: &str) -> Result<(), IdentityError> {
        if let Some(entry) = self.by_name.get_mut(name) {
            entry.retain(|v| v != value);
        }
        Ok(())
    }
}

impl Dns01TxtPublisher for Dns01TxtSet {
    fn add_txt(&mut self, record: &Dns01TxtRecord) -> Result<(), IdentityError> {
        if record.name != self.name {
            return Err(IdentityError::ConfigMissing {
                path: None,
                detail: format!(
                    "dns-01 name mismatch: expected {}, got {}",
                    self.name, record.name
                ),
            });
        }
        self.add(&record.value);
        Ok(())
    }

    fn remove_txt_value(&mut self, name: &str, value: &str) -> Result<(), IdentityError> {
        if name != self.name {
            return Err(IdentityError::ConfigMissing {
                path: None,
                detail: format!("dns-01 name mismatch: expected {}, got {name}", self.name),
            });
        }
        self.remove_value(value);
        Ok(())
    }
}

/// Challenge name for a DNS-01 hostname.
pub fn acme_challenge_name(hostname: &str) -> String {
    format!("_acme-challenge.{hostname}")
}

/// ACME key authorization `token.thumbprint`. Challenge values are public.
pub fn key_authorization(token: &str, account_thumbprint: &str) -> String {
    format!("{token}.{account_thumbprint}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn certs_concurrent_dns01_challenges_preserve_each_other() {
        let mut zone = Dns01TxtSet::new(acme_challenge_name("mail.surmount.systems"));
        zone.add("value-from-surmount-1");
        zone.add("value-from-surmount-2");
        zone.remove_value("value-from-surmount-1");
        assert!(
            zone.contains("value-from-surmount-2"),
            "removing host A's DNS-01 value must keep host B's concurrent value"
        );
        assert!(!zone.contains("value-from-surmount-1"));
        let json = serde_json::to_string(&zone.records()).expect("json");
        assert!(!crate::types::looks_like_private_key_material(&json));
    }
}
