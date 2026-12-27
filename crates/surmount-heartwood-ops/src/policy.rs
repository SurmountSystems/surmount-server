//! Heartwood transport and private-repo policy.
//!
//! rustls and mTLS live in the Heartwood fork. This crate encodes the
//! deployment policy those tests can check without duplicating the handshake.

use serde::{Deserialize, Serialize};

use crate::error::OpsError;

/// TLS ALPN and handshake identifier. Version 1 is rejected.
///
/// ALPN `SURMOUNT-RAD/2` is the handshake version (SECURE_PROTOCOL_VERSION = 2).
/// Gossip frame `PROTOCOL_VERSION` in the Heartwood fork stays 1 (`rad\x01`).
/// That integer mismatch is intentional: rustls ALPN carries v2; the gossip
/// frame stays 1 until a later lockstep bump of node announcements.
pub const REQUIRED_ALPN: &str = "SURMOUNT-RAD/2";

/// Handshake version carried as ALPN SURMOUNT-RAD/2. Not the gossip frame byte.
pub const SECURE_PROTOCOL_VERSION: u32 = 2;

/// Disclosed legacy protocol. Rejected. There is no downgrade path.
pub const LEGACY_PROTOCOL_VERSION: u32 = 1;

/// Deployment policy. `allowPrivateRepos` defaults to false.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransportPolicy {
    /// Nix option `surmount.heartwood.allowPrivateRepos`. Default false.
    #[serde(rename = "allowPrivateRepos", default)]
    pub allow_private_repos: bool,
    /// Built-in: this crate always requires SURMOUNT-RAD/2.
    #[serde(skip, default = "secure_true")]
    secure_protocol: bool,
}

fn secure_true() -> bool {
    true
}

impl Default for TransportPolicy {
    fn default() -> Self {
        Self {
            allow_private_repos: false,
            secure_protocol: true,
        }
    }
}

impl TransportPolicy {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn required_alpn(&self) -> &'static str {
        REQUIRED_ALPN
    }

    pub fn uses_secure_protocol(&self) -> bool {
        self.secure_protocol
    }

    /// Test-only: a build that still speaks protocol version 1 cannot seed private repos.
    #[cfg(test)]
    pub fn with_legacy_transport() -> Self {
        Self {
            allow_private_repos: true,
            secure_protocol: false,
        }
    }
}

/// Authenticated Node ID after mTLS (fork) plus allowlist membership.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerAuth {
    pub authenticated: bool,
    pub node_id: Option<String>,
    pub on_private_allowlist: bool,
    /// SOCKS/Tor path. Authorization does not relax over Tor.
    pub via_socks: bool,
}

impl PeerAuth {
    pub fn unauthenticated() -> Self {
        Self {
            authenticated: false,
            node_id: None,
            on_private_allowlist: false,
            via_socks: false,
        }
    }

    pub fn authenticated_allowlisted(node_id: impl Into<String>) -> Self {
        Self {
            authenticated: true,
            node_id: Some(node_id.into()),
            on_private_allowlist: true,
            via_socks: false,
        }
    }

    pub fn authenticated_not_allowlisted(node_id: impl Into<String>) -> Self {
        Self {
            authenticated: true,
            node_id: Some(node_id.into()),
            on_private_allowlist: false,
            via_socks: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Public,
    Private,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoRecord {
    pub rid: String,
    pub visibility: Visibility,
}

/// Object handle. Never contains pack bytes for a denied peer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedObject {
    pub rid: String,
    pub visibility: Visibility,
}

/// Reject plaintext, protocol version 1, and any ALPN other than SURMOUNT-RAD/2.
pub fn accept_transport(
    alpn: Option<&str>,
    protocol_version: u32,
    plaintext: bool,
) -> Result<(), OpsError> {
    if plaintext {
        return Err(OpsError::PlaintextRejected);
    }
    if protocol_version == LEGACY_PROTOCOL_VERSION {
        return Err(OpsError::LegacyProtocolRejected);
    }
    if protocol_version != SECURE_PROTOCOL_VERSION {
        return Err(OpsError::HandshakeFailed(format!(
            "unsupported protocol version {protocol_version}"
        )));
    }
    match alpn {
        Some(REQUIRED_ALPN) => Ok(()),
        Some(other) => Err(OpsError::HandshakeFailed(format!(
            "ALPN {other} is not {REQUIRED_ALPN}"
        ))),
        None => Err(OpsError::LegacyProtocolRejected),
    }
}

/// Private seeding requires the secure protocol and allowPrivateRepos.
pub fn private_seeding_permitted(policy: &TransportPolicy) -> Result<(), OpsError> {
    if !policy.secure_protocol {
        return Err(OpsError::LegacyProtocolRejected);
    }
    if !policy.allow_private_repos {
        return Err(OpsError::PrivateReposDisabled);
    }
    Ok(())
}

fn may_see_private(policy: &TransportPolicy, peer: &PeerAuth) -> Result<(), OpsError> {
    private_seeding_permitted(policy)?;
    if !peer.authenticated {
        return Err(OpsError::Unauthenticated);
    }
    if !peer.on_private_allowlist {
        return Err(OpsError::NotOnAllowlist);
    }
    Ok(())
}

/// Inventory visible to `peer`. Private RIDs are omitted unless authorized.
/// Unauthorized peers do not learn that private repositories exist.
pub fn inventory_for(
    policy: &TransportPolicy,
    peer: &PeerAuth,
    repos: &[RepoRecord],
) -> Vec<String> {
    let mut out = Vec::new();
    for repo in repos {
        match repo.visibility {
            Visibility::Public => out.push(repo.rid.clone()),
            Visibility::Private => {
                if may_see_private(policy, peer).is_ok() {
                    out.push(repo.rid.clone());
                }
            }
        }
    }
    out
}

/// Object fetch. Denied peers get an error and no object bytes.
pub fn object_for(
    policy: &TransportPolicy,
    peer: &PeerAuth,
    repo: &RepoRecord,
) -> Result<SeedObject, OpsError> {
    match repo.visibility {
        Visibility::Public => Ok(SeedObject {
            rid: repo.rid.clone(),
            visibility: Visibility::Public,
        }),
        Visibility::Private => {
            may_see_private(policy, peer)?;
            Ok(SeedObject {
                rid: repo.rid.clone(),
                visibility: Visibility::Private,
            })
        }
    }
}

/// Onion mapping must not point at control.sock or the Heartwood home.
pub fn control_socket_target_allowed(onion_target: &str) -> Result<(), OpsError> {
    let t = onion_target.to_ascii_lowercase();
    if t.contains("control.sock")
        || t.contains("/var/lib/surmount-heartwood")
        || (t.contains("surmount-heartwood") && t.contains("node/"))
    {
        return Err(OpsError::ControlSocketMustStayLocal);
    }
    Ok(())
}

/// Outbound peers go through SOCKS. Direct fallback is forbidden.
pub fn outbound_via_socks(socks_available: bool) -> Result<(), OpsError> {
    if socks_available {
        Ok(())
    } else {
        Err(OpsError::SocksUnavailable {
            detail: "no direct outbound fallback".to_string(),
        })
    }
}

pub fn refuse_direct_outbound() -> OpsError {
    OpsError::DirectOutboundForbidden
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_allow_private_repos_is_false() {
        let policy = TransportPolicy::default();
        assert!(!policy.allow_private_repos);
        let parsed: TransportPolicy = serde_json::from_str("{}").unwrap();
        assert!(!parsed.allow_private_repos);
    }

    #[test]
    fn rejects_plaintext_and_version_one() {
        assert!(matches!(
            accept_transport(Some(REQUIRED_ALPN), 2, true),
            Err(OpsError::PlaintextRejected)
        ));
        assert!(matches!(
            accept_transport(Some(REQUIRED_ALPN), 1, false),
            Err(OpsError::LegacyProtocolRejected)
        ));
        assert!(matches!(
            accept_transport(None, 2, false),
            Err(OpsError::LegacyProtocolRejected)
        ));
        assert!(accept_transport(Some(REQUIRED_ALPN), 2, false).is_ok());
    }

    #[test]
    fn legacy_transport_cannot_seed_private() {
        let policy = TransportPolicy::with_legacy_transport();
        assert!(matches!(
            private_seeding_permitted(&policy),
            Err(OpsError::LegacyProtocolRejected)
        ));
    }
}
