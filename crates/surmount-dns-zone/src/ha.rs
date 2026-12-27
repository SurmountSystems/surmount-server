//! HA DNS adapters for per-host DNS-01 and DKIM public TXT.
//!
//! Types match frozen `surmount-ha-contracts` `src/dns.rs` (L2-0). That crate
//! is not a workspace member yet, so this module owns a local copy. Private
//! keys never belong in [`DnsRecord`] or [`DnsUpdate`].

use std::fmt;
use std::sync::Mutex;

/// Production HA nodes. Witness can serve the zone; it has no TLS/DKIM host keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NodeId {
    Surmount1,
    Surmount2,
    Witness,
}

impl NodeId {
    pub fn as_str(self) -> &'static str {
        match self {
            NodeId::Surmount1 => "surmount-1",
            NodeId::Surmount2 => "surmount-2",
            NodeId::Witness => "surmount-witness",
        }
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Epoch(pub u64);

impl fmt::Display for Epoch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SlotColor {
    Blue,
    Green,
}

impl SlotColor {
    pub fn as_str(self) -> &'static str {
        match self {
            SlotColor::Blue => "blue",
            SlotColor::Green => "green",
        }
    }
}

impl fmt::Display for SlotColor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FenceToken {
    pub epoch: Epoch,
    pub writer: NodeId,
    pub slot: SlotColor,
    pub lease_id: String,
}

/// Failover A/AAAA TTL from spec section 5.5.
pub const FAILOVER_TTL: u32 = 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DnsRecord {
    pub name: String,
    pub record_type: String,
    pub value: String,
    pub ttl: u32,
}

impl DnsRecord {
    pub fn new(
        name: impl Into<String>,
        record_type: impl Into<String>,
        value: impl Into<String>,
        ttl: u32,
    ) -> Self {
        Self {
            name: name.into(),
            record_type: record_type.into(),
            value: value.into(),
            ttl,
        }
    }

    pub fn same_rr(&self, other: &Self) -> bool {
        self.name == other.name
            && self.record_type == other.record_type
            && self.value == other.value
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DnsUpdate {
    pub zone: String,
    pub fence: FenceToken,
    pub records: Vec<DnsRecord>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DnsState {
    pub zone: String,
    pub records: Vec<DnsRecord>,
    pub observed_epoch: Option<Epoch>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DnsApplyReport {
    pub applied: bool,
    pub epoch: Epoch,
    pub records: Vec<DnsRecord>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DnsError {
    pub message: String,
    pub retryable: bool,
}

impl fmt::Display for DnsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for DnsError {}

impl DnsError {
    pub fn refuse(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            retryable: false,
        }
    }

    pub fn retry(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            retryable: true,
        }
    }
}

/// Ingress / HA DNS switch. Namecheap and in-memory adapters implement this.
pub trait DnsSwitcher {
    fn apply(&self, update: &DnsUpdate) -> Result<DnsApplyReport, DnsError>;
    fn read_current(&self) -> Result<DnsState, DnsError>;
}

struct Inner {
    zone: String,
    records: Vec<DnsRecord>,
    epoch: Epoch,
}

/// Hermetic in-memory zone (fake HTTP / no live Namecheap).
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

    pub fn with_records(zone: impl Into<String>, records: Vec<DnsRecord>) -> Self {
        Self {
            inner: Mutex::new(Inner {
                zone: zone.into(),
                records,
                epoch: Epoch(0),
            }),
        }
    }
}

fn lock_inner(inner: &Mutex<Inner>) -> Result<std::sync::MutexGuard<'_, Inner>, DnsError> {
    inner
        .lock()
        .map_err(|_| DnsError::retry("dns-zone mutex poisoned"))
}

/// True when `text` looks like private key material. Public DKIM `p=` is not this.
pub fn looks_like_private_key_material(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("begin private")
        || lower.contains("begin rsa private")
        || lower.contains("begin openssh private")
        || lower.contains("begin openssl private")
        || lower.contains("begin ec private")
        || lower.contains("age-secret-key-1")
        || lower.contains("ed25519-expanded@spec.torproject.org")
        || lower.contains("dkim-private")
}

fn refuse_private_keys(update: &DnsUpdate) -> Result<(), DnsError> {
    for rec in &update.records {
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

/// Upsert one record. TXT is multi-value (name+type+value). Other types replace
/// by name+type so a second apply of the same A does not duplicate.
pub fn upsert_record(records: &mut Vec<DnsRecord>, rec: DnsRecord) {
    if rec.record_type.eq_ignore_ascii_case("TXT") {
        if records.iter().any(|e| e.same_rr(&rec)) {
            return;
        }
        records.push(rec);
        return;
    }
    if let Some(existing) = records
        .iter_mut()
        .find(|e| e.name == rec.name && e.record_type == rec.record_type)
    {
        *existing = rec;
        return;
    }
    records.push(rec);
}

/// Namecheap setHosts replaces the whole host set. Fake HTTP holds the
/// serialized pipe-format body. Never live Namecheap.
pub struct NamecheapFakeHttpSwitcher {
    inner: Mutex<Inner>,
}

impl NamecheapFakeHttpSwitcher {
    pub fn new(zone: impl Into<String>) -> Self {
        Self {
            inner: Mutex::new(Inner {
                zone: zone.into(),
                records: Vec::new(),
                epoch: Epoch(0),
            }),
        }
    }
}

fn serialize_hosts(records: &[DnsRecord]) -> String {
    records
        .iter()
        .map(|r| format!("{}|{}|{}|{}", r.name, r.record_type, r.value, r.ttl))
        .collect::<Vec<_>>()
        .join("\n")
}

fn parse_hosts(body: &str) -> Result<Vec<DnsRecord>, DnsError> {
    let mut out = Vec::new();
    for line in body.lines() {
        if line.is_empty() {
            continue;
        }
        let mut parts = line.splitn(4, '|');
        let name = parts
            .next()
            .ok_or_else(|| DnsError::retry("fake HTTP host set missing name"))?;
        let record_type = parts
            .next()
            .ok_or_else(|| DnsError::retry("fake HTTP host set missing type"))?;
        let value = parts
            .next()
            .ok_or_else(|| DnsError::retry("fake HTTP host set missing value"))?;
        let ttl = parts
            .next()
            .ok_or_else(|| DnsError::retry("fake HTTP host set missing ttl"))?
            .parse::<u32>()
            .map_err(|_| DnsError::retry("fake HTTP host set ttl"))?;
        out.push(DnsRecord::new(name, record_type, value, ttl));
    }
    Ok(out)
}

impl DnsSwitcher for NamecheapFakeHttpSwitcher {
    fn apply(&self, update: &DnsUpdate) -> Result<DnsApplyReport, DnsError> {
        refuse_private_keys(update)?;
        let mut inner = lock_inner(&self.inner)?;
        if !inner.zone.is_empty() && update.zone != inner.zone {
            return Err(DnsError::refuse(format!(
                "zone mismatch: switcher {} update {}",
                inner.zone, update.zone
            )));
        }
        if update.fence.epoch.0 < inner.epoch.0 {
            return Err(DnsError::refuse(format!(
                "stale epoch {} (have {})",
                update.fence.epoch, inner.epoch
            )));
        }
        // Fake HTTP GET of the current host set.
        let get_body = serialize_hosts(&inner.records);
        let mut current = parse_hosts(&get_body)?;
        for rec in update.records.iter().cloned() {
            upsert_record(&mut current, rec);
        }
        // Fake HTTP POST of the whole merged host set, then GET readback.
        let post_body = serialize_hosts(&current);
        inner.records = parse_hosts(&post_body)?;
        inner.epoch = update.fence.epoch;
        if inner.zone.is_empty() {
            inner.zone = update.zone.clone();
        }
        let records = parse_hosts(&serialize_hosts(&inner.records))?;
        Ok(DnsApplyReport {
            applied: true,
            epoch: inner.epoch,
            records,
        })
    }

    fn read_current(&self) -> Result<DnsState, DnsError> {
        let inner = lock_inner(&self.inner)?;
        Ok(DnsState {
            zone: inner.zone.clone(),
            records: inner.records.clone(),
            observed_epoch: Some(inner.epoch),
        })
    }
}

impl DnsSwitcher for InMemorySwitcher {
    fn apply(&self, update: &DnsUpdate) -> Result<DnsApplyReport, DnsError> {
        refuse_private_keys(update)?;
        let mut inner = lock_inner(&self.inner)?;
        if !inner.zone.is_empty() && update.zone != inner.zone {
            return Err(DnsError::refuse(format!(
                "zone mismatch: switcher {} update {}",
                inner.zone, update.zone
            )));
        }
        if update.fence.epoch.0 < inner.epoch.0 {
            return Err(DnsError::refuse(format!(
                "stale epoch {} (have {})",
                update.fence.epoch, inner.epoch
            )));
        }
        for rec in update.records.iter().cloned() {
            upsert_record(&mut inner.records, rec);
        }
        inner.epoch = update.fence.epoch;
        if inner.zone.is_empty() {
            inner.zone = update.zone.clone();
        }
        Ok(DnsApplyReport {
            applied: true,
            epoch: inner.epoch,
            records: inner.records.clone(),
        })
    }

    fn read_current(&self) -> Result<DnsState, DnsError> {
        let inner = lock_inner(&self.inner)?;
        Ok(DnsState {
            zone: inner.zone.clone(),
            records: inner.records.clone(),
            observed_epoch: Some(inner.epoch),
        })
    }
}

/// Ed25519 and RSA-4096 selector names this host may sign with.
pub fn dkim_selectors_for_host(host: &str) -> Result<[&'static str; 2], DnsError> {
    match host {
        "surmount-1" => Ok(["surmount-1-ed25519-1", "surmount-1-rsa-1"]),
        "surmount-2" => Ok(["surmount-2-ed25519-1", "surmount-2-rsa-1"]),
        other => Err(DnsError::refuse(format!(
            "no independent DKIM selectors for host {other}"
        ))),
    }
}

pub fn dkim_rr_name(selector: &str) -> String {
    format!("{selector}._domainkey")
}

pub fn dkim_public_txt(selector: &str, public_key_b64: &str) -> Result<String, DnsError> {
    if looks_like_private_key_material(public_key_b64) || looks_like_private_key_material(selector)
    {
        return Err(DnsError::refuse(
            "DKIM TXT must not contain private key material",
        ));
    }
    if selector.contains("ed25519") {
        Ok(format!("v=DKIM1; k=ed25519; p={public_key_b64}"))
    } else if selector.contains("rsa") {
        Ok(format!("v=DKIM1; k=rsa; p={public_key_b64}"))
    } else {
        Err(DnsError::refuse(format!(
            "selector {selector} is not an ed25519 or rsa host selector"
        )))
    }
}

/// Public DKIM TXT records for one host. Callers supply public key material only.
pub fn dkim_public_records(
    host: &str,
    ed25519_public_b64: &str,
    rsa_public_b64: &str,
) -> Result<Vec<DnsRecord>, DnsError> {
    let selectors = dkim_selectors_for_host(host)?;
    let ed = dkim_public_txt(selectors[0], ed25519_public_b64)?;
    let rsa = dkim_public_txt(selectors[1], rsa_public_b64)?;
    Ok(vec![
        DnsRecord::new(dkim_rr_name(selectors[0]), "TXT", ed, 1800),
        DnsRecord::new(dkim_rr_name(selectors[1]), "TXT", rsa, 1800),
    ])
}

#[cfg(test)]
fn test_fence(epoch: u64, writer: NodeId) -> FenceToken {
    FenceToken {
        epoch: Epoch(epoch),
        writer,
        slot: SlotColor::Blue,
        lease_id: "dns-zone-test-lease".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_txt_apply_is_idempotent(switcher: &dyn DnsSwitcher) {
        let mx = DnsRecord::new("@", "MX", "mail.surmount.systems.", 1800);
        let a = DnsRecord::new("@", "A", "203.0.113.10", FAILOVER_TTL);
        let txt = DnsRecord::new(
            "_acme-challenge.mail",
            "TXT",
            "synthetic-dns01-public-txt-aaaa",
            60,
        );
        let seed = DnsUpdate {
            zone: "surmount.systems".into(),
            fence: test_fence(1, NodeId::Surmount1),
            records: vec![mx.clone(), a.clone()],
        };
        switcher.apply(&seed).expect("seed unrelated records");
        let update = DnsUpdate {
            zone: "surmount.systems".into(),
            fence: test_fence(1, NodeId::Surmount1),
            records: vec![txt.clone()],
        };
        let first = switcher.apply(&update).expect("first apply");
        assert!(first.applied);
        let second = switcher.apply(&update).expect("second apply must not fail");
        assert!(second.applied);
        let state = switcher.read_current().expect("read");
        let matches: Vec<&DnsRecord> = state.records.iter().filter(|r| r.same_rr(&txt)).collect();
        assert_eq!(
            matches.len(),
            1,
            "applying the same desired TXT twice must not duplicate: {:?}",
            state.records
        );
        assert!(
            state.records.iter().any(|r| r.same_rr(&mx)),
            "unrelated MX must stay: {:?}",
            state.records
        );
        assert!(
            state.records.iter().any(|r| r.same_rr(&a)),
            "unrelated A must stay: {:?}",
            state.records
        );
        for rec in &state.records {
            assert!(
                !looks_like_private_key_material(&rec.value),
                "DNS payload must not contain private key bytes: {}",
                rec.value
            );
        }
        let stale = DnsUpdate {
            zone: "surmount.systems".into(),
            fence: test_fence(0, NodeId::Surmount2),
            records: vec![txt.clone()],
        };
        let err = switcher.apply(&stale).expect_err("stale epoch refused");
        assert!(err.message.contains("stale epoch"));
    }

    #[test]
    fn dns_update_is_idempotent() {
        assert_txt_apply_is_idempotent(&InMemorySwitcher::new("surmount.systems"));
        assert_txt_apply_is_idempotent(&NamecheapFakeHttpSwitcher::new("surmount.systems"));
    }

    #[test]
    fn dkim_selectors_independent() {
        let s1 = dkim_selectors_for_host("surmount-1").expect("s1");
        let s2 = dkim_selectors_for_host("surmount-2").expect("s2");
        assert_ne!(s1, s2);
        assert_eq!(s1[0], "surmount-1-ed25519-1");
        assert_eq!(s1[1], "surmount-1-rsa-1");
        assert_eq!(s2[0], "surmount-2-ed25519-1");
        assert_eq!(s2[1], "surmount-2-rsa-1");

        let recs1 = dkim_public_records(
            "surmount-1",
            "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
            "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEA-public-only",
        )
        .expect("dkim s1");
        let recs2 = dkim_public_records(
            "surmount-2",
            "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB=",
            "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEA-public-s2",
        )
        .expect("dkim s2");
        assert_eq!(recs1.len(), 2);
        assert_eq!(recs2.len(), 2);
        assert_ne!(recs1[0].name, recs2[0].name);
        assert_ne!(recs1[0].value, recs2[0].value);
        assert_ne!(recs1[1].name, recs2[1].name);

        let switcher = InMemorySwitcher::new("surmount.systems");
        let mut all = recs1.clone();
        all.extend(recs2.clone());
        let update = DnsUpdate {
            zone: "surmount.systems".into(),
            fence: test_fence(2, NodeId::Surmount1),
            records: all,
        };
        switcher.apply(&update).expect("publish dkim");
        switcher.apply(&update).expect("idempotent dkim");
        let state = switcher.read_current().expect("read");
        let txt: Vec<&DnsRecord> = state
            .records
            .iter()
            .filter(|r| r.record_type == "TXT")
            .collect();
        // Four public selector TXT values (two hosts, two algorithms). A
        // duplicating apply would make this eight after the second apply.
        let unique: std::collections::BTreeSet<(String, String)> = txt
            .iter()
            .map(|r| (r.name.clone(), r.value.clone()))
            .collect();
        assert_eq!(txt.len(), 4, "second apply must not duplicate DKIM TXT");
        assert_eq!(unique.len(), 4, "expected four distinct public DKIM TXT");
        for rec in &state.records {
            assert!(!looks_like_private_key_material(&rec.value));
            assert!(!looks_like_private_key_material(&rec.name));
            assert!(!rec.value.to_ascii_lowercase().contains("begin private"));
        }
        let refuse = DnsUpdate {
            zone: "surmount.systems".into(),
            fence: test_fence(3, NodeId::Surmount2),
            records: vec![DnsRecord::new(
                "evil._domainkey",
                "TXT",
                concat!(
                    "-----BEGIN ",
                    "PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----"
                ),
                1800,
            )],
        };
        let err = switcher.apply(&refuse).expect_err("private key refused");
        assert!(err.message.contains("private key"));
    }
}
