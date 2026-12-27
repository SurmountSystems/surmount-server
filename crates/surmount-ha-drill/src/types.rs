//! HA drill types aligned with frozen surmount-ha-contracts names.
//!
//! This crate does not depend on surmount-ha-contracts until L2-0 enrolls
//! that crate in the workspace. Field names and serde spellings match the
//! spec so a later swap is mechanical.

use std::collections::BTreeMap;
use std::fmt;

/// Production HA nodes plus the drill router VM.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NodeId {
    Surmount1,
    Surmount2,
    Witness,
    Router,
}

impl NodeId {
    pub const PRODUCTION: [NodeId; 3] = [NodeId::Surmount1, NodeId::Surmount2, NodeId::Witness];

    pub fn as_str(self) -> &'static str {
        match self {
            NodeId::Surmount1 => "surmount-1",
            NodeId::Surmount2 => "surmount-2",
            NodeId::Witness => "surmount-witness",
            NodeId::Router => "router",
        }
    }

    pub fn is_writer_candidate(self) -> bool {
        matches!(self, NodeId::Surmount1 | NodeId::Surmount2)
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HaPhase {
    StablePrimary,
    Preflight,
    VerifyingSync,
    Fencing,
    Switching,
    Draining,
    StableSecondary,
    ReverseSync,
    Failback,
    Fenced,
}

impl HaPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            HaPhase::StablePrimary => "stable-primary",
            HaPhase::Preflight => "preflight",
            HaPhase::VerifyingSync => "verifying-sync",
            HaPhase::Fencing => "fencing",
            HaPhase::Switching => "switching",
            HaPhase::Draining => "draining",
            HaPhase::StableSecondary => "stable-secondary",
            HaPhase::ReverseSync => "reverse-sync",
            HaPhase::Failback => "failback",
            HaPhase::Fenced => "fenced",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GuestProc {
    Service,
    Arti,
    Ingress,
}

impl GuestProc {
    pub fn as_str(self) -> &'static str {
        match self {
            GuestProc::Service => "service",
            GuestProc::Arti => "arti",
            GuestProc::Ingress => "ingress",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    Http2,
    WebSocket,
    Smtp,
    Imap,
}

impl Protocol {
    pub fn as_str(self) -> &'static str {
        match self {
            Protocol::Http2 => "http2",
            Protocol::WebSocket => "websocket",
            Protocol::Smtp => "smtp",
            Protocol::Imap => "imap",
        }
    }

    pub fn drain_signal(self) -> &'static str {
        match self {
            Protocol::Http2 => "GOAWAY",
            Protocol::WebSocket => "close",
            Protocol::Smtp => "421",
            Protocol::Imap => "BYE",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackendKind {
    InProcess,
    Qemu,
}

impl BackendKind {
    pub fn as_str(self) -> &'static str {
        match self {
            BackendKind::InProcess => "in-process",
            BackendKind::Qemu => "qemu",
        }
    }

    /// QEMU only when SURMOUNT_HA_DRILL_QEMU=1. Missing VMs then fail closed.
    pub fn select() -> Self {
        match std::env::var("SURMOUNT_HA_DRILL_QEMU") {
            Ok(v) if v == "1" || v.eq_ignore_ascii_case("true") => BackendKind::Qemu,
            _ => BackendKind::InProcess,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyKind {
    Tls,
    Dkim,
    Onion,
    WireGuard,
    Directory,
}

impl KeyKind {
    pub fn as_str(self) -> &'static str {
        match self {
            KeyKind::Tls => "tls",
            KeyKind::Dkim => "dkim",
            KeyKind::Onion => "onion",
            KeyKind::WireGuard => "wireguard",
            KeyKind::Directory => "directory",
        }
    }

    pub fn all() -> [KeyKind; 5] {
        [
            KeyKind::Tls,
            KeyKind::Dkim,
            KeyKind::Onion,
            KeyKind::WireGuard,
            KeyKind::Directory,
        ]
    }
}

/// Splora JSON-RPC and related indexer ports. Never bound on an onion listener.
pub const SPLORA_RPC_PORTS: &[u16] = &[8332, 18332, 38332, 18443, 18721, 18722, 7040];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AckedWrite {
    pub id: u64,
    pub node: NodeId,
    pub epoch: Epoch,
    pub slot: SlotColor,
    pub at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitInterval {
    pub node: NodeId,
    pub slot: SlotColor,
    pub epoch: Epoch,
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FenceEvent {
    pub token: FenceToken,
    pub at_ms: u64,
    pub target: NodeId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromotionEvent {
    pub from: NodeId,
    pub to: NodeId,
    pub at_ms: u64,
    pub planned: bool,
    pub fence_epoch: Epoch,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyRecord {
    pub node: NodeId,
    pub kind: KeyKind,
    /// Public fingerprint exchanged between VMs.
    pub public_fingerprint: String,
    /// Private marker that must never leave the originating VM.
    pub private_marker: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferredArtifact {
    pub from: NodeId,
    pub to: NodeId,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnionListenerRecord {
    pub node: NodeId,
    pub service: String,
    pub onion_label: String,
    pub port: u16,
    pub protocol: String,
    pub restricted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrainSignal {
    pub protocol: Protocol,
    pub signal: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DrainRecord {
    pub new_connections_slot: Option<SlotColor>,
    pub drain_signals: Vec<DrainSignal>,
    pub remaining_closed_at_ms: Option<u64>,
    pub drain_deadline_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StaleEpochAttempt {
    pub node: NodeId,
    pub epoch: Epoch,
    pub rejected: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteOutcome {
    Acked,
    NotAcked,
    Rejected,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WriteAttempt {
    pub id: u64,
    pub node: NodeId,
    pub epoch: Epoch,
    pub outcome: WriteOutcome,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrillTrace {
    pub scenario: String,
    pub backend: BackendKind,
    pub acks: Vec<AckedWrite>,
    pub attempts: Vec<WriteAttempt>,
    pub wal_by_node: BTreeMap<NodeId, Vec<u64>>,
    pub commit_intervals: Vec<CommitInterval>,
    pub fence_events: Vec<FenceEvent>,
    pub promotions: Vec<PromotionEvent>,
    pub key_records: Vec<KeyRecord>,
    pub transferred_artifacts: Vec<TransferredArtifact>,
    pub onion_listeners: Vec<OnionListenerRecord>,
    pub drain: DrainRecord,
    pub stale_epoch_attempts: Vec<StaleEpochAttempt>,
    pub final_writer: NodeId,
    pub final_phase: HaPhase,
    pub dns_active: NodeId,
    pub directory_active: NodeId,
}

impl DrillTrace {
    pub fn replica_nodes(&self) -> Vec<NodeId> {
        self.wal_by_node.keys().copied().collect()
    }
}
