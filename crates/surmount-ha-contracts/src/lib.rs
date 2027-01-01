//! Frozen shared HA contracts (spec section 3).
//!
//! Serializable types only. No dependency on other new crates. Private keys
//! never appear in these types.

mod signing;

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

pub use signing::TrustStore;

/// Spec section 3 signed-envelope domain string (length-prefixed field 0).
pub const SIGNED_ENVELOPE_DOMAIN: &str = "surmount-signed-envelope-v1";

/// Spec section 3 `SignedEnvelope.schema`.
pub const SIGNED_ENVELOPE_SCHEMA: u32 = 1;

/// HA node id. Wire strings: `surmount-1`, `surmount-2`, `surmount-witness`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum NodeId {
    #[serde(rename = "surmount-1")]
    Surmount1,
    #[serde(rename = "surmount-2")]
    Surmount2,
    #[serde(rename = "surmount-witness")]
    Witness,
}

impl NodeId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Surmount1 => "surmount-1",
            Self::Surmount2 => "surmount-2",
            Self::Witness => "surmount-witness",
        }
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Spec section 3 slot color. Wire: `blue` / `green`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotColor {
    Blue,
    Green,
}

impl SlotColor {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Blue => "blue",
            Self::Green => "green",
        }
    }
}

impl fmt::Display for SlotColor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Spec section 3 epoch newtype.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Epoch(pub u64);

impl fmt::Display for Epoch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Spec section 3 fence token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FenceToken {
    pub epoch: Epoch,
    pub writer: NodeId,
    pub slot: SlotColor,
    pub lease_id: String,
}

/// Spec section 3 HA phase. Wire: snake_case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HaPhase {
    /// surmount-1 active.
    StablePrimary,
    Preflight,
    VerifyingSync,
    Fencing,
    Switching,
    Draining,
    /// surmount-2 active.
    StableSecondary,
    ReverseSync,
    Failback,
    /// Local node may not write.
    Fenced,
    /// Safety check failed; no promotion.
    Blocked,
}

impl HaPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::StablePrimary => "stable_primary",
            Self::Preflight => "preflight",
            Self::VerifyingSync => "verifying_sync",
            Self::Fencing => "fencing",
            Self::Switching => "switching",
            Self::Draining => "draining",
            Self::StableSecondary => "stable_secondary",
            Self::ReverseSync => "reverse_sync",
            Self::Failback => "failback",
            Self::Fenced => "fenced",
            Self::Blocked => "blocked",
        }
    }
}

impl fmt::Display for HaPhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Spec section 3 route entry. Nested field type of [`RouteTable`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteEntry {
    pub service: String,
    pub active_node: NodeId,
    pub local_slot: SlotColor,
    pub epoch: Epoch,
    pub commit: String,
}

/// Spec section 3 route table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteTable {
    pub generation: u64,
    pub epoch: Epoch,
    pub active_node: NodeId,
    pub routes: BTreeMap<String, RouteEntry>,
}

/// Spec section 3 signed envelope. Payload is UTF-8 JSON; signature is
/// base64 Ed25519. Exact payload bytes are signed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedEnvelope {
    pub schema: u32,
    pub key_id: String,
    pub node: NodeId,
    pub sequence: u64,
    pub epoch: Epoch,
    pub issued_at: i64,
    pub expires_at: i64,
    pub payload_type: String,
    pub payload: String,
    pub signature: String,
}

/// Spec section 3 quorum certificate. Nested field type of
/// [`OnionDirectoryBundle`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuorumCertificate {
    pub epoch: Epoch,
    pub writer: NodeId,
    pub votes: Vec<SignedEnvelope>,
}

/// Spec section 3 onion directory bundle, plus the certificate field added
/// in the same section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OnionDirectoryBundle {
    pub nodes: Vec<SignedEnvelope>,
    pub routing: SignedEnvelope,
    pub certificate: QuorumCertificate,
}

/// Spec section 3 probe sample.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProbeSample {
    pub observer: String,
    pub node: NodeId,
    pub service: String,
    pub path: String,
    pub observed_at: i64,
    pub ok: bool,
    pub latency_ms: u32,
    pub epoch: Option<Epoch>,
    pub slot: Option<SlotColor>,
    pub detail: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Serialize;
    use serde::de::DeserializeOwned;

    fn roundtrip<T>(value: &T) -> T
    where
        T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        let json = serde_json::to_string(value).expect("serialize");
        let back: T = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(&back, value);
        back
    }

    fn sample_envelope(node: NodeId, sequence: u64) -> SignedEnvelope {
        SignedEnvelope {
            schema: SIGNED_ENVELOPE_SCHEMA,
            key_id: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_string(),
            node,
            sequence,
            epoch: Epoch(7),
            issued_at: 1_000,
            expires_at: 1_180,
            payload_type: "routing_directory".to_string(),
            payload: "{\"active_node\":\"surmount-1\",\"epoch\":7,\"generation\":1}".to_string(),
            signature: "Zg==".to_string(),
        }
    }

    fn sample_route_table() -> RouteTable {
        let mut routes = BTreeMap::new();
        routes.insert(
            "mail".to_string(),
            RouteEntry {
                service: "mail".to_string(),
                active_node: NodeId::Surmount1,
                local_slot: SlotColor::Blue,
                epoch: Epoch(7),
                commit: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_string(),
            },
        );
        RouteTable {
            generation: 3,
            epoch: Epoch(7),
            active_node: NodeId::Surmount1,
            routes,
        }
    }

    fn sample_bundle() -> OnionDirectoryBundle {
        let routing = sample_envelope(NodeId::Surmount1, 2);
        OnionDirectoryBundle {
            nodes: vec![sample_envelope(NodeId::Surmount1, 1)],
            routing: routing.clone(),
            certificate: QuorumCertificate {
                epoch: Epoch(7),
                writer: NodeId::Surmount1,
                votes: vec![routing],
            },
        }
    }

    fn sample_probe() -> ProbeSample {
        ProbeSample {
            observer: "surmount-witness".to_string(),
            node: NodeId::Surmount1,
            service: "mail".to_string(),
            path: "direct".to_string(),
            observed_at: 1_700_000_000,
            ok: true,
            latency_ms: 12,
            epoch: Some(Epoch(7)),
            slot: Some(SlotColor::Blue),
            detail: None,
        }
    }

    fn sample_trust() -> TrustStore {
        let mut keys = BTreeMap::new();
        keys.insert(NodeId::Surmount1, "AAAA".to_string());
        keys.insert(NodeId::Surmount2, "BBBB".to_string());
        TrustStore {
            keys,
            operator_key: Some("CCCC".to_string()),
        }
    }

    #[test]
    fn construct_each_frozen_type() {
        let _node = NodeId::Surmount1;
        let _slot = SlotColor::Green;
        let _epoch = Epoch(1);
        let _fence = FenceToken {
            epoch: Epoch(1),
            writer: NodeId::Surmount2,
            slot: SlotColor::Green,
            lease_id: "lease-1".to_string(),
        };
        let _phase = HaPhase::StablePrimary;
        let _table = sample_route_table();
        let _env = sample_envelope(NodeId::Witness, 9);
        let _bundle = sample_bundle();
        let _probe = sample_probe();
        let _trust = sample_trust();
    }

    #[test]
    fn shared_contracts_roundtrip() {
        assert_eq!(roundtrip(&NodeId::Surmount1), NodeId::Surmount1);
        assert_eq!(roundtrip(&NodeId::Surmount2), NodeId::Surmount2);
        assert_eq!(roundtrip(&NodeId::Witness), NodeId::Witness);
        assert_eq!(roundtrip(&SlotColor::Blue), SlotColor::Blue);
        assert_eq!(roundtrip(&SlotColor::Green), SlotColor::Green);
        assert_eq!(roundtrip(&Epoch(42)), Epoch(42));
        roundtrip(&FenceToken {
            epoch: Epoch(4),
            writer: NodeId::Surmount1,
            slot: SlotColor::Blue,
            lease_id: "abc".to_string(),
        });
        roundtrip(&HaPhase::StablePrimary);
        roundtrip(&HaPhase::Preflight);
        roundtrip(&HaPhase::VerifyingSync);
        roundtrip(&HaPhase::Fencing);
        roundtrip(&HaPhase::Switching);
        roundtrip(&HaPhase::Draining);
        roundtrip(&HaPhase::StableSecondary);
        roundtrip(&HaPhase::ReverseSync);
        roundtrip(&HaPhase::Failback);
        roundtrip(&HaPhase::Fenced);
        roundtrip(&HaPhase::Blocked);
        roundtrip(&sample_route_table());
        roundtrip(&sample_envelope(NodeId::Surmount2, 5));
        roundtrip(&sample_bundle());
        roundtrip(&sample_probe());
        roundtrip(&sample_trust());
        roundtrip(&TrustStore::empty());
    }

    #[test]
    fn node_id_and_phase_wire_strings() {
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
        assert_eq!(serde_json::to_string(&SlotColor::Blue).unwrap(), "\"blue\"");
        assert_eq!(
            serde_json::to_string(&HaPhase::StablePrimary).unwrap(),
            "\"stable_primary\""
        );
        assert_eq!(
            serde_json::to_string(&HaPhase::StableSecondary).unwrap(),
            "\"stable_secondary\""
        );
        assert_eq!(
            serde_json::to_string(&HaPhase::VerifyingSync).unwrap(),
            "\"verifying_sync\""
        );
    }

    #[test]
    fn structs_reject_unknown_fields() {
        let err = serde_json::from_str::<FenceToken>(
            r#"{"epoch":1,"writer":"surmount-1","slot":"blue","lease_id":"x","extra":true}"#,
        )
        .unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("unknown field") || msg.contains("extra"),
            "unexpected error: {msg}"
        );
    }
}
