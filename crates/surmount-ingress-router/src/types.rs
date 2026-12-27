//! Frozen ingress, failover, and spec section 3 types.
//!
//! Shared wire types are re-exported from `surmount-ha-contracts`. Do not
//! duplicate that catalog. This module adds Event, RouterError,
//! FailoverError, QuorumMode, and control types. Production quorum default
//! is `manual-fenced`. Do not invent a second contracts crate.
//!
//! All local structs reject unknown serde fields. Display never includes
//! private key bytes.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub use surmount_ha_contracts::{
    Epoch, FenceToken, HaPhase, NodeId, OnionDirectoryBundle, ProbeSample, QuorumCertificate,
    RouteEntry, RouteTable, SIGNED_ENVELOPE_DOMAIN, SIGNED_ENVELOPE_SCHEMA, SignedEnvelope,
    SlotColor,
};

/// sysexits.h `EX_CONFIG`. Missing or invalid config maps to this exit.
pub const EX_CONFIG: i32 = 78;

/// Ingress control socket path (spec 3).
pub const CONTROL_SOCK: &str = "/run/surmount-ingress/control.sock";

/// Durable DNS/onion switch journal (spec 5.2). File-backed `recover_pending`.
pub const SWITCH_JOURNAL_PATH: &str = "/var/lib/surmount/ingress/switch-journal.json";

/// Ingress durable state directory (journal and stable mTLS identity).
pub const INGRESS_STATE_DIR: &str = "/var/lib/surmount/ingress";

/// Stable rustls identity for this process. Not `/var/lib/surmount/secrets`.
pub const MTLS_IDENTITY_DIR: &str = "/var/lib/surmount/ingress/mtls";

/// Local HA DNS control socket (spec 5.2). Ingress submits `DnsUpdate` here.
pub const HA_DNS_CONTROL_SOCK: &str = "/run/surmount-ha-dns/control.sock";

/// Control socket group. Mode 0660.
pub const CONTROL_GROUP: &str = "surmount-ha-control";

/// Maximum newline-delimited JSON control message (spec 3).
pub const CONTROL_MAX_MESSAGE_BYTES: usize = 1024 * 1024;

/// Inter-node TLS ALPN (spec 3).
pub const INTERNODE_ALPN: &str = "surmount-ha/1";

/// Inter-node frame maximum (spec 3).
pub const INTERNODE_MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;

/// TCP port for pinned inter-node rustls. WireGuard stays on `LinkConfig.listen_port`.
pub const INTERNODE_TLS_PORT: u16 = 51872;

/// Public failover TTL advertised with DNS (spec 5.2).
pub const FAILOVER_TTL_SECONDS: u32 = 60;

/// Drain window after switch (spec 5.1 / 5.6). Exactly 60 seconds.
pub const DRAIN_SECONDS: u32 = 60;

/// surmount-1 must stay healthy this long before failback (spec 5.6).
pub const PRIMARY_FAILBACK_HEALTHY_SECONDS: u32 = 120;

/// Three consecutive failed probe rounds on both paths (spec 5.6).
pub const PRIMARY_DOWN_FAILED_ROUNDS: u32 = 3;

/// Lease TTL (spec 5.6).
pub const LEASE_TTL_SECONDS: u32 = 15;

/// Lease renew interval (spec 5.6).
pub const LEASE_RENEW_SECONDS: u32 = 5;

/// Writer stops accepting writes after this many seconds without renewal.
pub const WRITER_STOP_SECONDS: u32 = 10;

/// Catalog names that must never appear in the public onion directory.
pub const RESTRICTED_SERVICE_NAMES: &[&str] = &["management-admin", "replication", "probes"];

/// Ingress helpers on frozen `surmount-ha-contracts` types. Inherent impls on
/// those types are forbidden (orphan rule). Do not redefine the catalog.
pub trait NodeIdExt: Sized {
    const PRIMARY: NodeId;
    const SECONDARY: NodeId;
    fn parse(raw: &str) -> Result<NodeId, TypesError>;
    fn is_writer_candidate(self) -> bool;
}

impl NodeIdExt for NodeId {
    const PRIMARY: NodeId = NodeId::Surmount1;
    const SECONDARY: NodeId = NodeId::Surmount2;

    fn parse(raw: &str) -> Result<NodeId, TypesError> {
        match raw {
            "surmount-1" => Ok(NodeId::Surmount1),
            "surmount-2" => Ok(NodeId::Surmount2),
            "surmount-witness" => Ok(NodeId::Witness),
            other => Err(TypesError::UnknownNode {
                value: other.to_string(),
            }),
        }
    }

    fn is_writer_candidate(self) -> bool {
        matches!(self, NodeId::Surmount1 | NodeId::Surmount2)
    }
}

pub trait EpochExt {
    const ZERO: Epoch;
    fn next(self) -> Epoch;
}

impl EpochExt for Epoch {
    const ZERO: Epoch = Epoch(0);

    fn next(self) -> Epoch {
        Epoch(self.0.saturating_add(1))
    }
}

/// First slot is blue (spec 5.1). Do not impl Default on frozen SlotColor.
pub trait SlotColorExt {
    const DEFAULT_ACTIVE: SlotColor;
}

impl SlotColorExt for SlotColor {
    const DEFAULT_ACTIVE: SlotColor = SlotColor::Blue;
}

pub trait HaPhaseExt {
    fn is_writer_on(self, node: NodeId) -> bool;
}

impl HaPhaseExt for HaPhase {
    fn is_writer_on(self, node: NodeId) -> bool {
        match (self, node) {
            (
                HaPhase::StablePrimary | HaPhase::ReverseSync | HaPhase::Failback,
                NodeId::Surmount1,
            ) => true,
            (HaPhase::StableSecondary, NodeId::Surmount2) => true,
            _ => false,
        }
    }
}

pub trait RouteTableExt {
    fn new(generation: u64, epoch: Epoch, active_node: NodeId) -> Self;
    fn primary_idle() -> Self;
}

impl RouteTableExt for RouteTable {
    fn new(generation: u64, epoch: Epoch, active_node: NodeId) -> Self {
        Self {
            generation,
            epoch,
            active_node,
            routes: BTreeMap::new(),
        }
    }

    fn primary_idle() -> Self {
        Self::new(0, Epoch(0), NodeId::Surmount1)
    }
}

pub trait SignedEnvelopeExt {
    fn new_unsigned(
        key_id: String,
        node: NodeId,
        sequence: u64,
        epoch: Epoch,
        issued_at: i64,
        expires_at: i64,
        payload_type: String,
        payload: String,
    ) -> SignedEnvelope;
}

impl SignedEnvelopeExt for SignedEnvelope {
    fn new_unsigned(
        key_id: String,
        node: NodeId,
        sequence: u64,
        epoch: Epoch,
        issued_at: i64,
        expires_at: i64,
        payload_type: String,
        payload: String,
    ) -> SignedEnvelope {
        SignedEnvelope {
            schema: SIGNED_ENVELOPE_SCHEMA,
            key_id,
            node,
            sequence,
            epoch,
            issued_at,
            expires_at,
            payload_type,
            payload,
            signature: String::new(),
        }
    }
}

pub trait QuorumCertificateExt {
    fn vote_count(&self) -> usize;
}

impl QuorumCertificateExt for QuorumCertificate {
    fn vote_count(&self) -> usize {
        self.votes.len()
    }
}

/// Spec section 3 slot manifest. `commit` is a full signed Git commit id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlotManifest {
    pub service: String,
    pub node: NodeId,
    pub slot: SlotColor,
    pub commit: String,
    pub cpu_arch: String,
    pub store_path: String,
    pub schema_min: u32,
    pub schema_max: u32,
}

/// Spec section 3 sync position.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncPosition {
    pub timeline: u32,
    pub lsn: String,
    pub git_manifest_blake3: String,
    pub epoch: Epoch,
}

/// Spec section 3 onion endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OnionEndpoint {
    pub virtual_port: u16,
    pub protocol: String,
}

/// Spec section 3 onion record. `restricted` marks services that public
/// publication must exclude.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OnionRecord {
    pub node: NodeId,
    pub service: String,
    pub onion: String,
    pub endpoints: Vec<OnionEndpoint>,
    pub clearnet_hosts: Vec<String>,
    pub restricted: bool,
}

/// Spec section 3 node directory payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeDirectory {
    pub node: NodeId,
    pub records: Vec<OnionRecord>,
}

/// Spec section 3 routing directory payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoutingDirectory {
    pub active_node: NodeId,
    pub epoch: Epoch,
    pub generation: u64,
}

/// Spec section 3 per-service HA status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceHaStatus {
    pub service: String,
    pub node: NodeId,
    pub role: String,
    pub slot: SlotColor,
    pub epoch: Epoch,
    pub phase: HaPhase,
    pub replication_lag_bytes: Option<u64>,
    pub replication_lag_ms: Option<u64>,
    pub uptime_seconds: u64,
    pub availability_24h_ppm: Option<u32>,
    pub healthy: bool,
    pub stale: bool,
}

/// Spec section 3 HA status snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HaStatusSnapshot {
    pub generated_at: i64,
    pub active_node: NodeId,
    pub epoch: Epoch,
    pub phase: HaPhase,
    pub services: Vec<ServiceHaStatus>,
}

/// Spec section 3 control request. Newline-delimited JSON over Unix sockets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlRequest {
    pub request_id: String,
    pub command: ControlCommand,
}

/// Spec section 3 control response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlResponse {
    pub request_id: String,
    pub ok: bool,
    pub error: Option<String>,
    pub body: serde_json::Value,
}

/// Spec section 3 control command. Wire: snake_case variant names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlCommand {
    GetStatus,
    PrepareSlot {
        manifest: SlotManifest,
    },
    ActivateSlot {
        service: String,
        slot: SlotColor,
        expected_epoch: Epoch,
    },
    RollbackSlot {
        service: String,
        expected_epoch: Epoch,
    },
    ApplyFence {
        token: FenceToken,
    },
    Drain {
        service: Option<String>,
        seconds: u32,
    },
    Promote {
        target: NodeId,
        reason: String,
    },
    Failback,
}

/// Production quorum mode. Wire: `witness` / `manual-fenced`.
/// Default is `manual-fenced` until a witness host is named.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum QuorumMode {
    #[serde(rename = "witness")]
    Witness,
    #[serde(rename = "manual-fenced")]
    ManualFenced,
}

impl fmt::Display for QuorumMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl QuorumMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Witness => "witness",
            Self::ManualFenced => "manual-fenced",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, TypesError> {
        match raw {
            "witness" => Ok(Self::Witness),
            "manual-fenced" => Ok(Self::ManualFenced),
            other => Err(TypesError::UnknownQuorumMode {
                value: other.to_string(),
            }),
        }
    }

    /// Production default until a witness host is named.
    pub const DEFAULT: Self = Self::ManualFenced;
}

/// Who signed a quorum vote. Witness-capable: a named witness or the
/// pinned operator key in `manual-fenced` mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum QuorumVoter {
    #[serde(rename = "surmount-1")]
    Surmount1,
    #[serde(rename = "surmount-2")]
    Surmount2,
    #[serde(rename = "surmount-witness")]
    Witness,
    #[serde(rename = "operator")]
    Operator,
}

impl fmt::Display for QuorumVoter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl QuorumVoter {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Surmount1 => "surmount-1",
            Self::Surmount2 => "surmount-2",
            Self::Witness => "surmount-witness",
            Self::Operator => "operator",
        }
    }

    pub fn from_node(node: NodeId) -> Self {
        match node {
            NodeId::Surmount1 => Self::Surmount1,
            NodeId::Surmount2 => Self::Surmount2,
            NodeId::Witness => Self::Witness,
        }
    }
}

/// One lease vote payload (spec 5.6). Two of three nodes, or writer plus
/// operator in `manual-fenced` mode.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuorumVote {
    pub epoch: Epoch,
    pub writer: NodeId,
    pub voter: QuorumVoter,
    pub lease_id: String,
    pub issued_at: i64,
    pub expires_at: i64,
}

/// Writer lease (spec 5.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lease {
    pub epoch: Epoch,
    pub writer: NodeId,
    pub lease_id: String,
    pub ttl_seconds: u32,
    pub renew_seconds: u32,
}

impl Lease {
    pub fn new(epoch: Epoch, writer: NodeId, lease_id: String) -> Self {
        Self {
            epoch,
            writer,
            lease_id,
            ttl_seconds: LEASE_TTL_SECONDS,
            renew_seconds: LEASE_RENEW_SECONDS,
        }
    }
}

/// Public identity of one quorum peer. No private keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuorumPeer {
    pub node: NodeId,
    pub overlay_address: String,
    pub ed25519_public: String,
    #[serde(default)]
    pub wireguard_public: Option<String>,
    /// Peer rustls certificate DER hex. Public only. Empty means no pin.
    #[serde(default)]
    pub mtls_cert: String,
}

/// Failover state-machine event (spec 5.6 / 9.2). Owned here; `failover.rs`
/// implements `FailoverController::handle(Event) -> Result<HaPhase, FailoverError>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Event {
    /// surmount-1 declared down after three consecutive failed probe rounds
    /// on both the encrypted link and the restricted probes onion.
    PrimaryDeclaredDown,
    /// Local blue/green deployment; host role unchanged.
    LocalBlueGreenDeploy,
    /// Target healthy, artifact and keys valid, quorum available.
    PreflightPassed,
    /// Target has all acknowledged data.
    SyncVerified,
    /// Old writer fenced and higher epoch committed.
    FenceCommitted,
    /// Ingress, DNS, and onion journal committed.
    SwitchCommitted,
    /// 60 seconds elapsed or old host confirmed dead.
    DrainComplete,
    /// surmount-1 healthy for 120 seconds.
    PrimaryHealthyForFailback,
    /// surmount-1 fully caught up.
    ReverseSyncComplete,
    /// Ingress switched back, epoch incremented.
    FailbackComplete,
    /// Safety check failed. Pre-fence -> Blocked; post-fence -> Fenced.
    SafetyCheckFailed { detail: String },
    /// Operator `promote` in `manual-fenced` mode. The fence-proof path is
    /// not serialized; it stays on the host that verified it.
    OperatorPromote { target: NodeId, reason: String },
}

/// `Router::replace` errors (spec 9.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum RouterError {
    GenerationMismatch { expected: u64, actual: u64 },
    StaleEpoch { table_epoch: u64, next_epoch: u64 },
    InvalidTable { detail: String },
}

impl fmt::Display for RouterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::GenerationMismatch { expected, actual } => write!(
                f,
                "route table generation mismatch: expected {expected}, actual {actual}"
            ),
            Self::StaleEpoch {
                table_epoch,
                next_epoch,
            } => write!(
                f,
                "stale route table epoch {next_epoch} (have {table_epoch})"
            ),
            Self::InvalidTable { detail } => write!(f, "invalid route table: {detail}"),
        }
    }
}

impl std::error::Error for RouterError {}

/// `FailoverController::handle` errors (spec 9.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum FailoverError {
    InvalidTransition { from: HaPhase, event: Event },
    QuorumUnavailable,
    UnsafePromotion { detail: String },
    FenceProofRequired,
    FenceProofInvalid { detail: String },
    WitnessUnnamed,
    StaleEpoch { current: u64, attempted: u64 },
}

impl fmt::Display for FailoverError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidTransition { from, event } => {
                write!(f, "invalid HA transition from {from} on {event:?}")
            }
            Self::QuorumUnavailable => f.write_str("quorum unavailable"),
            Self::UnsafePromotion { detail } => write!(f, "unsafe promotion: {detail}"),
            Self::FenceProofRequired => f.write_str(
                "manual-fenced mode requires surmount-ingress-router promote --fence-proof",
            ),
            Self::FenceProofInvalid { detail } => write!(f, "fence-proof invalid: {detail}"),
            Self::WitnessUnnamed => {
                f.write_str("quorum.mode=witness requires a named surmount-witness peer")
            }
            Self::StaleEpoch { current, attempted } => {
                write!(f, "stale epoch {attempted} (have {current})")
            }
        }
    }
}

impl std::error::Error for FailoverError {}

/// Parse and fixture errors. Display never includes private key bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypesError {
    UnknownNode { value: String },
    UnknownQuorumMode { value: String },
}

impl fmt::Display for TypesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownNode { value } => write!(
                f,
                "unknown node {value:?}; expected surmount-1, surmount-2, or surmount-witness"
            ),
            Self::UnknownQuorumMode { value } => write!(
                f,
                "unknown quorum mode {value:?}; expected witness or manual-fenced"
            ),
        }
    }
}

impl std::error::Error for TypesError {}

/// Catalog helper so public publication can exclude restricted services.
pub fn service_is_restricted_by_name(name: &str) -> bool {
    RESTRICTED_SERVICE_NAMES.contains(&name)
}

/// True when `text` looks like private key material. CLI and tests use this.
pub fn looks_like_private_key_material(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("begin openssh private")
        || lower.contains("begin private")
        || lower.contains("begin wireguard")
        || lower.contains("age-secret-key-1")
        || lower.contains("ed25519-expanded@spec.torproject.org")
        || lower.contains("-----begin") && lower.contains("private key")
}

/// Read a fence-proof file. Rejects content that looks like a private key.
pub fn read_fence_proof(path: &Path) -> Result<String, FailoverError> {
    let text = std::fs::read_to_string(path).map_err(|e| FailoverError::FenceProofInvalid {
        detail: format!("read {}: {e}", path.display()),
    })?;
    if looks_like_private_key_material(&text) {
        return Err(FailoverError::FenceProofInvalid {
            detail: "fence-proof file looks like private key material".to_string(),
        });
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(FailoverError::FenceProofInvalid {
            detail: "fence-proof file is empty".to_string(),
        });
    }
    Ok(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_envelope() -> SignedEnvelope {
        SignedEnvelope {
            schema: 1,
            key_id: "ab".repeat(32),
            node: NodeId::Surmount1,
            sequence: 3,
            epoch: Epoch(9),
            issued_at: 1_700_000_000,
            expires_at: 1_700_000_180,
            payload_type: "node_directory".to_string(),
            payload: "{\"node\":\"surmount-1\",\"records\":[]}".to_string(),
            signature: "AAAA".to_string(),
        }
    }

    #[test]
    fn node_id_serde_wire_names() {
        assert_eq!(
            serde_json::to_string(&NodeId::Surmount1).unwrap(),
            "\"surmount-1\""
        );
        assert_eq!(
            serde_json::to_string(&NodeId::Surmount2).unwrap(),
            "\"surmount-2\""
        );
        assert_eq!(
            serde_json::to_string(&NodeId::Witness).unwrap(),
            "\"surmount-witness\""
        );
    }

    #[test]
    fn quorum_mode_default_is_manual_fenced() {
        assert_eq!(QuorumMode::DEFAULT, QuorumMode::ManualFenced);
        assert_eq!(
            serde_json::to_string(&QuorumMode::ManualFenced).unwrap(),
            "\"manual-fenced\""
        );
        assert_eq!(
            serde_json::to_string(&QuorumMode::Witness).unwrap(),
            "\"witness\""
        );
    }

    #[test]
    fn ha_phase_serde_snake_case() {
        assert_eq!(
            serde_json::to_string(&HaPhase::StablePrimary).unwrap(),
            "\"stable_primary\""
        );
        assert_eq!(
            serde_json::to_string(&HaPhase::StableSecondary).unwrap(),
            "\"stable_secondary\""
        );
        assert!(HaPhase::StablePrimary.is_writer_on(NodeId::Surmount1));
        assert!(!HaPhase::StablePrimary.is_writer_on(NodeId::Surmount2));
    }

    #[test]
    fn slot_color_serde() {
        assert_eq!(serde_json::to_string(&SlotColor::Blue).unwrap(), "\"blue\"");
        assert_eq!(
            serde_json::to_string(&SlotColor::Green).unwrap(),
            "\"green\""
        );
    }

    #[test]
    fn epoch_transparent() {
        let e = Epoch(7);
        assert_eq!(serde_json::to_string(&e).unwrap(), "7");
        assert_eq!(e.next(), Epoch(8));
    }

    #[test]
    fn route_table_prefers_surmount_1() {
        let table = RouteTable::primary_idle();
        assert_eq!(table.active_node, NodeId::Surmount1);
        assert_eq!(table.epoch, Epoch::ZERO);
        assert_eq!(table.generation, 0);
    }

    #[test]
    fn route_table_rejects_unknown_field() {
        let json = r#"{
            "generation": 1,
            "epoch": 1,
            "active_node": "surmount-1",
            "routes": {},
            "extra": true
        }"#;
        let err = serde_json::from_str::<RouteTable>(json).unwrap_err();
        assert!(err.to_string().contains("unknown field"));
    }

    #[test]
    fn signed_envelope_rejects_unknown_field() {
        let json = r#"{
            "schema": 1,
            "key_id": "aa",
            "node": "surmount-1",
            "sequence": 1,
            "epoch": 1,
            "issued_at": 1,
            "expires_at": 2,
            "payload_type": "node_directory",
            "payload": "{}",
            "signature": "AA",
            "extra": true
        }"#;
        let err = serde_json::from_str::<SignedEnvelope>(json).unwrap_err();
        assert!(err.to_string().contains("unknown field"));
    }

    #[test]
    fn signed_envelope_roundtrip() {
        let env = sample_envelope();
        let json = serde_json::to_string(&env).expect("serialize");
        let back: SignedEnvelope = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(env, back);
        assert_eq!(back.schema, SIGNED_ENVELOPE_SCHEMA);
    }

    #[test]
    fn onion_directory_bundle_includes_certificate() {
        let cert = QuorumCertificate {
            epoch: Epoch(1),
            writer: NodeId::Surmount1,
            votes: vec![sample_envelope(), sample_envelope()],
        };
        assert_eq!(cert.vote_count(), 2);
        let bundle = OnionDirectoryBundle {
            nodes: vec![sample_envelope()],
            routing: sample_envelope(),
            certificate: cert,
        };
        let json = serde_json::to_string(&bundle).unwrap();
        let back: OnionDirectoryBundle = serde_json::from_str(&json).unwrap();
        assert_eq!(back.certificate.writer, NodeId::Surmount1);
    }

    #[test]
    fn event_serde_roundtrip() {
        let ev = Event::OperatorPromote {
            target: NodeId::Surmount2,
            reason: "primary powered off".to_string(),
        };
        let json = serde_json::to_string(&ev).unwrap();
        let back: Event = serde_json::from_str(&json).unwrap();
        assert_eq!(ev, back);
        assert!(json.contains("operator_promote"));
    }

    #[test]
    fn router_error_generation_mismatch_display() {
        let err = RouterError::GenerationMismatch {
            expected: 3,
            actual: 4,
        };
        let text = err.to_string();
        assert!(text.contains("3"));
        assert!(text.contains("4"));
        assert!(!looks_like_private_key_material(&text));
    }

    #[test]
    fn failover_error_fence_proof_required_names_cli() {
        let text = FailoverError::FenceProofRequired.to_string();
        assert!(text.contains("promote --fence-proof"));
    }

    #[test]
    fn quorum_voter_includes_operator_and_witness() {
        assert_eq!(
            serde_json::to_string(&QuorumVoter::Witness).unwrap(),
            "\"surmount-witness\""
        );
        assert_eq!(
            serde_json::to_string(&QuorumVoter::Operator).unwrap(),
            "\"operator\""
        );
    }

    #[test]
    fn lease_constants_match_spec() {
        assert_eq!(LEASE_TTL_SECONDS, 15);
        assert_eq!(LEASE_RENEW_SECONDS, 5);
        assert_eq!(WRITER_STOP_SECONDS, 10);
        assert_eq!(DRAIN_SECONDS, 60);
        let lease = Lease::new(Epoch(1), NodeId::Surmount1, "lease-1".to_string());
        assert_eq!(lease.ttl_seconds, 15);
    }

    #[test]
    fn control_command_promote_roundtrip() {
        let cmd = ControlCommand::Promote {
            target: NodeId::Surmount2,
            reason: "fence".to_string(),
        };
        let req = ControlRequest {
            request_id: "r1".to_string(),
            command: cmd,
        };
        let json = serde_json::to_string(&req).unwrap();
        let back: ControlRequest = serde_json::from_str(&json).unwrap();
        assert_eq!(back.request_id, "r1");
    }

    #[test]
    fn looks_like_private_key_material_detects_pem() {
        assert!(looks_like_private_key_material(concat!(
            "-----BEGIN ",
            "PRIVATE KEY-----\nAAAA\n-----END ",
            "PRIVATE KEY-----"
        )));
        assert!(!looks_like_private_key_material(
            "operator fence-proof: surmount-1 powered off"
        ));
    }
}
