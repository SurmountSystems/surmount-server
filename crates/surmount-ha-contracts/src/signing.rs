//! Trust pins for signed envelopes. Private keys never live here.
//!
//! Spec section 3 names `TrustStore` and places it in this module. Sign and
//! verify stay out of this crate until `ed25519-dalek` is a workspace
//! dependency (no new crates.io pin here).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::NodeId;

/// Pinned directory-signing public keys (spec 4.1 `trustedDirectoryKeys`).
///
/// Values are base64 Ed25519 verifying keys. This type never holds a private
/// key. Manual-fenced votes also pin a separate operator public key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustStore {
    /// Node -> base64 Ed25519 public key.
    pub keys: BTreeMap<NodeId, String>,
    /// Separately pinned operator public key for manual-fenced mode.
    #[serde(default)]
    pub operator_key: Option<String>,
}

impl TrustStore {
    pub fn empty() -> Self {
        Self {
            keys: BTreeMap::new(),
            operator_key: None,
        }
    }

    pub fn public_key(&self, node: NodeId) -> Option<&str> {
        self.keys.get(&node).map(String::as_str)
    }
}
