//! Per-host ACME DNS-01 TXT. Concurrent challenges must coexist.

use crate::types::DnsRecord;

pub const ACME_CHALLENGE_HOST: &str = "_acme-challenge";

/// Add only this TXT value. Other hosts' concurrent challenges stay.
pub fn insert_challenge_txt(records: &mut Vec<DnsRecord>, _host: &str, value: &str) {
    if records
        .iter()
        .any(|r| r.name == ACME_CHALLENGE_HOST && r.record_type == "TXT" && r.value == value)
    {
        return;
    }
    records.push(DnsRecord::new(
        ACME_CHALLENGE_HOST,
        "TXT",
        value,
        crate::types::FAILOVER_TTL,
    ));
}

/// Remove only this TXT value. Other hosts' concurrent challenges stay.
pub fn remove_challenge_txt(records: &mut Vec<DnsRecord>, _host: &str, value: &str) {
    records
        .retain(|r| !(r.name == ACME_CHALLENGE_HOST && r.record_type == "TXT" && r.value == value));
}

pub fn challenge_values(records: &[DnsRecord]) -> Vec<&str> {
    records
        .iter()
        .filter(|r| r.name == ACME_CHALLENGE_HOST && r.record_type == "TXT")
        .map(|r| r.value.as_str())
        .collect()
}
