//! Types aligned with frozen surmount-ha-contracts and dns-zone DnsSwitcher.
//!
//! This crate does not depend on those crates until L2-REG enrolls them.
//! Field names match the spec so a later swap is mechanical.

use std::fmt;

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

    pub fn from_host(host: &str) -> Option<Self> {
        match host {
            "surmount-1" => Some(NodeId::Surmount1),
            "surmount-2" => Some(NodeId::Surmount2),
            "surmount-witness" => Some(NodeId::Witness),
            _ => None,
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
