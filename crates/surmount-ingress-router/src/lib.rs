//! Blue/green ingress router and failover controller.
//!
//! surmount-1 is primary. surmount-2 is failover. Return to surmount-1 only
//! after it is healthy and fully caught up. Production quorum starts as
//! `manual-fenced` until a witness host is named.
//!
//! Frozen APIs owned by this crate (spec 9.2):
//! - `router.rs`: `Router::new(RouteTable) -> Router`, `Router::snapshot() ->
//!   Arc<RouteTable>`, `Router::replace(expected_generation, next) ->
//!   Result<(), RouterError>`
//! - `failover.rs`: `FailoverController::handle(Event) -> Result<HaPhase,
//!   FailoverError>`
//! - `types.rs`: `Event`, `RouterError`, `FailoverError`, plus spec section 3
//!   fixtures until `surmount-ha-contracts` exists
//!
//! Sibling modules are owned by L3 2a-1, 2a-2, and 2a-3. They are declared
//! here so the crate compiles once those files land. Dest-test of types and
//! config only passes `--cfg ingress_types_only` when those files are absent.

pub mod config;
pub mod types;

#[cfg(not(ingress_types_only))]
pub mod control;
#[cfg(not(ingress_types_only))]
pub mod dns;
#[cfg(not(ingress_types_only))]
pub mod drain;
#[cfg(not(ingress_types_only))]
pub mod failover;
#[cfg(not(ingress_types_only))]
pub mod fence;
#[cfg(not(ingress_types_only))]
pub mod http;
#[cfg(not(ingress_types_only))]
pub mod keys;
#[cfg(not(ingress_types_only))]
pub mod peer;
#[cfg(not(ingress_types_only))]
pub mod quorum;
#[cfg(not(ingress_types_only))]
pub mod router;
#[cfg(not(ingress_types_only))]
pub mod slots;
#[cfg(not(ingress_types_only))]
pub mod tcp;

pub use config::{
    ConfigError, IngressConfig, LinkConfig, LinkPeerConfig, ListenerConfig, QuorumConfig,
    ServiceConfig, ServiceKind,
};
pub use types::{
    CONTROL_GROUP, CONTROL_MAX_MESSAGE_BYTES, CONTROL_SOCK, ControlCommand, ControlRequest,
    ControlResponse, DRAIN_SECONDS, EX_CONFIG, Epoch, EpochExt, Event, FAILOVER_TTL_SECONDS,
    FailoverError, FenceToken, HaPhase, HaPhaseExt, HaStatusSnapshot, INTERNODE_ALPN,
    INTERNODE_MAX_FRAME_BYTES, INTERNODE_TLS_PORT, LEASE_RENEW_SECONDS, LEASE_TTL_SECONDS, Lease,
    NodeDirectory, NodeId, NodeIdExt, OnionDirectoryBundle, OnionEndpoint, OnionRecord,
    PRIMARY_DOWN_FAILED_ROUNDS, PRIMARY_FAILBACK_HEALTHY_SECONDS, ProbeSample, QuorumCertificate,
    QuorumMode, QuorumPeer, QuorumVote, QuorumVoter, RESTRICTED_SERVICE_NAMES, RouteEntry,
    RouteTable, RouteTableExt, RouterError, SIGNED_ENVELOPE_DOMAIN, SIGNED_ENVELOPE_SCHEMA,
    SWITCH_JOURNAL_PATH, ServiceHaStatus, SignedEnvelope, SlotColor, SlotColorExt, SlotManifest,
    SyncPosition, TypesError, WRITER_STOP_SECONDS, looks_like_private_key_material,
    read_fence_proof, service_is_restricted_by_name,
};
