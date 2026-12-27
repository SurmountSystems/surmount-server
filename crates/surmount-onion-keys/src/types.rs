//! Frozen types for `surmount-onion-keys`.
//!
//! Spec section 3 names (`SignedEnvelope`, `NodeId`, `Epoch`,
//! `OnionDirectoryBundle`, `QuorumCertificate`, envelope constants) are
//! re-exported from `surmount_ha_contracts`. Onion-only directory records
//! and L2-1B identity/config APIs stay here.
//! All structs reject unknown serde fields. Enums use the wire strings named
//! in the spec.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use surmount_ha_contracts::{
    Epoch, NodeId, OnionDirectoryBundle, QuorumCertificate, SIGNED_ENVELOPE_DOMAIN,
    SIGNED_ENVELOPE_SCHEMA, SignedEnvelope,
};

/// sysexits.h `EX_CONFIG`. Missing, corrupt, mismatched, or wrong-permission
/// identities, and missing expected identity config, map to this process exit.
pub const EX_CONFIG: i32 = 78;

/// Public directory publish interval (spec 4.5).
pub const DIRECTORY_PUBLISH_INTERVAL_SECONDS: u64 = 60;

/// Public directory record lifetime (spec 4.5).
pub const DIRECTORY_TTL_SECONDS: u64 = 180;

/// Catalog names that must never appear in the public onion directory.
pub const RESTRICTED_SERVICE_NAMES: &[&str] = &["management-admin", "replication", "probes"];

/// Identity generation mode from spec 4.1 / 4.4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IdentityMode {
    Bootstrap,
    Existing,
    MigrateLocal,
}

/// Public versus restricted-discovery onion (spec 4.1 `access`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ServiceAccess {
    Public,
    Restricted,
}

impl ServiceAccess {
    pub fn is_restricted(self) -> bool {
        matches!(self, Self::Restricted)
    }
}

/// Nested identity fields on a service key config.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IdentitySpec {
    pub mode: IdentityMode,
    /// Required for `existing` and `migrate-local`. Public v3 address only.
    #[serde(default)]
    pub expected_onion: Option<String>,
    #[serde(default)]
    pub legacy_nickname: Option<String>,
}

impl IdentitySpec {
    /// Trimmed expected onion, or `None` when unset or blank.
    pub fn expected_onion(&self) -> Option<&str> {
        self.expected_onion
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }
}

/// Frozen input to `ensure_identity` / `verify_identity` (1b-1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceKeyConfig {
    pub node: NodeId,
    pub service: String,
    pub nickname: String,
    pub access: ServiceAccess,
    pub identity: IdentitySpec,
    /// Durable Arti state directory. Must not be under `/run`.
    pub state_dir: PathBuf,
    #[serde(default)]
    pub public_directory: Option<PathBuf>,
    #[serde(default)]
    pub private_directory: Option<PathBuf>,
    /// Arti binary for `run` ExecStart. Path only; never a key.
    #[serde(default)]
    pub arti_bin: Option<PathBuf>,
    /// Extra Arti argv after the binary. Must not contain private key material.
    #[serde(default)]
    pub arti_args: Vec<String>,
    /// Restricted-discovery client nickname -> `descriptor:x25519:<public>`.
    #[serde(default)]
    pub authorized_clients: BTreeMap<String, String>,
    #[serde(default)]
    pub clearnet_hosts: Vec<String>,
    #[serde(default)]
    pub listeners: Vec<OnionListener>,
}

/// One onion virtual-port mapping from spec 4.1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OnionListener {
    pub virtual_port: u16,
    pub protocol: String,
    #[serde(default)]
    pub target_port: Option<u16>,
}

impl ServiceKeyConfig {
    pub fn from_json_slice(bytes: &[u8]) -> Result<Self, KeyError> {
        serde_json::from_slice(bytes).map_err(|e| KeyError::ConfigMissing {
            path: None,
            detail: format!("service key config JSON: {e}"),
        })
    }

    pub fn from_json_path(path: &Path) -> Result<Self, KeyError> {
        let bytes = std::fs::read(path).map_err(|e| KeyError::ConfigMissing {
            path: Some(path.to_path_buf()),
            detail: format!("read: {e}"),
        })?;
        let cfg = Self::from_json_slice(&bytes)?;
        cfg.check()?;
        Ok(cfg)
    }

    pub fn is_restricted(&self) -> bool {
        self.access.is_restricted() || service_is_restricted_by_name(&self.service)
    }

    /// Fail closed when `existing` / `migrate-local` has no expected onion.
    pub fn require_expected_onion(&self) -> Result<&str, KeyError> {
        match self.identity.mode {
            IdentityMode::Bootstrap => {
                self.identity
                    .expected_onion()
                    .ok_or_else(|| KeyError::IdentityMissing {
                        service: self.service.clone(),
                        detail: "bootstrap may omit expected_onion until first init completes"
                            .to_string(),
                    })
            }
            IdentityMode::Existing | IdentityMode::MigrateLocal => self
                .identity
                .expected_onion()
                .ok_or_else(|| KeyError::IdentityMissing {
                    service: self.service.clone(),
                    detail: "identity.mode existing/migrate-local requires expected_onion"
                        .to_string(),
                }),
        }
    }

    pub fn check_state_dir(&self) -> Result<(), KeyError> {
        if self.state_dir.starts_with("/run") {
            return Err(KeyError::ConfigMissing {
                path: Some(self.state_dir.clone()),
                detail: "durable identity location must not be /run".to_string(),
            });
        }
        Ok(())
    }

    pub fn check_restricted_clients(&self) -> Result<(), KeyError> {
        if self.is_restricted() && self.authorized_clients.is_empty() {
            return Err(KeyError::RestrictedDiscoveryEmpty {
                service: self.service.clone(),
            });
        }
        Ok(())
    }

    pub fn check(&self) -> Result<(), KeyError> {
        self.check_state_dir()?;
        self.check_restricted_clients()?;
        if self.service.trim().is_empty() {
            return Err(KeyError::ConfigMissing {
                path: None,
                detail: "service name is empty".to_string(),
            });
        }
        match self.identity.mode {
            IdentityMode::Existing | IdentityMode::MigrateLocal => {
                self.require_expected_onion()?;
            }
            IdentityMode::Bootstrap => {}
        }
        Ok(())
    }
}

/// Public half of a generated or verified service identity. Never holds a
/// private key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicIdentity {
    pub node: NodeId,
    pub service: String,
    pub nickname: String,
    pub onion: String,
    /// When true, `publish_node` must omit this identity from the public bundle.
    pub restricted: bool,
    /// Lowercase hex SHA-256 of the signing public key (spec `key_id`).
    pub key_id: String,
    /// Base64 Ed25519 verifying key (public only).
    pub public_ed25519: String,
    #[serde(default)]
    pub endpoints: Vec<OnionEndpoint>,
    #[serde(default)]
    pub clearnet_hosts: Vec<String>,
}

impl PublicIdentity {
    pub fn as_onion_record(&self) -> OnionRecord {
        OnionRecord {
            node: self.node,
            service: self.service.clone(),
            onion: self.onion.clone(),
            endpoints: self.endpoints.clone(),
            clearnet_hosts: self.clearnet_hosts.clone(),
            restricted: self.restricted,
        }
    }
}

/// Set of public identities for one node. Restricted entries stay in the set
/// so private publication can use them; `public_identities` excludes them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicIdentitySet {
    pub node: NodeId,
    pub identities: Vec<PublicIdentity>,
}

impl PublicIdentitySet {
    pub fn new(node: NodeId) -> Self {
        Self {
            node,
            identities: Vec::new(),
        }
    }

    pub fn public_identities(&self) -> impl Iterator<Item = &PublicIdentity> {
        self.identities.iter().filter(|id| !id.restricted)
    }

    pub fn restricted_identities(&self) -> impl Iterator<Item = &PublicIdentity> {
        self.identities.iter().filter(|id| id.restricted)
    }

    pub fn public_records(&self) -> Vec<OnionRecord> {
        self.public_identities()
            .map(PublicIdentity::as_onion_record)
            .collect()
    }
}

/// Frozen input to `publish_node` / `merge_directory` (1b-2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DirectoryConfig {
    pub node: NodeId,
    pub public_directory: PathBuf,
    pub private_directory: PathBuf,
    /// Path to this node's directory-signing secret. Never logged.
    pub signing_key_path: PathBuf,
    pub signing_key_id: String,
    pub sequence: u64,
    pub epoch: Epoch,
    #[serde(default = "default_ttl")]
    pub ttl_seconds: u64,
    #[serde(default)]
    pub incoming_dir: Option<PathBuf>,
    #[serde(default)]
    pub certificate_path: Option<PathBuf>,
    #[serde(default)]
    pub trusted_keys: Vec<PinnedDirectoryKey>,
}

fn default_ttl() -> u64 {
    DIRECTORY_TTL_SECONDS
}

impl DirectoryConfig {
    pub fn from_json_slice(bytes: &[u8]) -> Result<Self, KeyError> {
        serde_json::from_slice(bytes).map_err(|e| KeyError::ConfigMissing {
            path: None,
            detail: format!("directory config JSON: {e}"),
        })
    }

    pub fn from_json_path(path: &Path) -> Result<Self, KeyError> {
        let bytes = std::fs::read(path).map_err(|e| KeyError::ConfigMissing {
            path: Some(path.to_path_buf()),
            detail: format!("read: {e}"),
        })?;
        Self::from_json_slice(&bytes)
    }
}

/// Public directory-signing key pin (no private material).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PinnedDirectoryKey {
    pub node: NodeId,
    pub key_id: String,
    pub public_ed25519: String,
}

/// Restricted-discovery client key config (1b-2 `client_auth.rs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClientAuthConfig {
    pub node: NodeId,
    pub client_name: String,
    pub state_dir: PathBuf,
    pub identity: IdentitySpec,
}

impl ClientAuthConfig {
    pub fn from_json_path(path: &Path) -> Result<Self, KeyError> {
        let bytes = std::fs::read(path).map_err(|e| KeyError::ConfigMissing {
            path: Some(path.to_path_buf()),
            detail: format!("read: {e}"),
        })?;
        serde_json::from_slice(&bytes).map_err(|e| KeyError::ConfigMissing {
            path: Some(path.to_path_buf()),
            detail: format!("client auth config JSON: {e}"),
        })
    }
}

/// Public client discovery key only (`descriptor:x25519:...`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClientPublicKey {
    pub client_name: String,
    pub descriptor_x25519: String,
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

/// Fail-closed key and config errors. Display never includes private key bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyError {
    ConfigMissing {
        path: Option<PathBuf>,
        detail: String,
    },
    IdentityMissing {
        service: String,
        detail: String,
    },
    IdentityCorrupt {
        service: String,
        detail: String,
    },
    IdentityMismatch {
        service: String,
        expected: String,
        actual: String,
    },
    WrongPermission {
        path: PathBuf,
        detail: String,
    },
    RestrictedDiscoveryEmpty {
        service: String,
    },
    DirectoryVerify {
        detail: String,
    },
    Io {
        path: Option<PathBuf>,
        detail: String,
    },
    Crypto {
        detail: String,
    },
    Forbidden {
        detail: String,
    },
}

impl KeyError {
    pub fn is_fail_closed_config(&self) -> bool {
        matches!(
            self,
            Self::ConfigMissing { .. }
                | Self::IdentityMissing { .. }
                | Self::IdentityCorrupt { .. }
                | Self::IdentityMismatch { .. }
                | Self::WrongPermission { .. }
                | Self::RestrictedDiscoveryEmpty { .. }
        )
    }

    /// Process exit code. Fail-closed config/identity misses are 78.
    pub fn exit_code(&self) -> i32 {
        if self.is_fail_closed_config() {
            EX_CONFIG
        } else {
            1
        }
    }
}

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ConfigMissing { path, detail } => match path {
                Some(p) => write!(f, "config missing at {}: {detail}", p.display()),
                None => write!(f, "config missing: {detail}"),
            },
            Self::IdentityMissing { service, detail } => {
                write!(f, "missing expected identity for {service}: {detail}")
            }
            Self::IdentityCorrupt { service, detail } => {
                write!(f, "corrupt identity for {service}: {detail}")
            }
            Self::IdentityMismatch {
                service,
                expected,
                actual,
            } => write!(
                f,
                "identity mismatch for {service}: expected {expected}, actual {actual}"
            ),
            Self::WrongPermission { path, detail } => {
                write!(f, "wrong permission on {}: {detail}", path.display())
            }
            Self::RestrictedDiscoveryEmpty { service } => {
                write!(
                    f,
                    "restricted service {service} has an empty authorized-client set"
                )
            }
            Self::DirectoryVerify { detail } => write!(f, "directory verify: {detail}"),
            Self::Io { path, detail } => match path {
                Some(p) => write!(f, "io {}: {detail}", p.display()),
                None => write!(f, "io: {detail}"),
            },
            Self::Crypto { detail } => write!(f, "crypto: {detail}"),
            Self::Forbidden { detail } => write!(f, "forbidden: {detail}"),
        }
    }
}

impl std::error::Error for KeyError {}

/// Catalog helper so `publish_node` can exclude restricted services by name
/// even when a record forgot the `restricted` flag.
pub fn service_is_restricted_by_name(name: &str) -> bool {
    RESTRICTED_SERVICE_NAMES.contains(&name)
}

/// True when `text` looks like private key material. CLI tests use this.
pub fn looks_like_private_key_material(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("begin openssh private")
        || lower.contains("ed25519-expanded@spec.torproject.org")
        || lower.contains("begin private")
        || lower.contains("age-secret-key-1")
        || lower.contains("ks_hs_id.ed25519_expanded_private")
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
    fn signed_envelope_roundtrip() {
        let env = sample_envelope();
        let json = serde_json::to_string(&env).expect("serialize");
        let back: SignedEnvelope = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(env, back);
        assert_eq!(back.schema, SIGNED_ENVELOPE_SCHEMA);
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
    fn public_identity_set_public_identities_omit_restricted() {
        let mut set = PublicIdentitySet::new(NodeId::Surmount1);
        set.identities.push(PublicIdentity {
            node: NodeId::Surmount1,
            service: "directory".to_string(),
            nickname: "directory".to_string(),
            onion: "publicexample.onion".to_string(),
            restricted: false,
            key_id: "aa".into(),
            public_ed25519: "AA".into(),
            endpoints: vec![],
            clearnet_hosts: vec![],
        });
        set.identities.push(PublicIdentity {
            node: NodeId::Surmount1,
            service: "management-admin".to_string(),
            nickname: "management-admin".to_string(),
            onion: "adminexample.onion".to_string(),
            restricted: true,
            key_id: "bb".into(),
            public_ed25519: "BB".into(),
            endpoints: vec![],
            clearnet_hosts: vec![],
        });
        let public: Vec<_> = set
            .public_identities()
            .map(|i| i.service.as_str())
            .collect();
        assert_eq!(public, vec!["directory"]);
        let recs = set.public_records();
        assert_eq!(recs.len(), 1);
        assert!(!recs[0].restricted);
        assert!(service_is_restricted_by_name("replication"));
        assert!(service_is_restricted_by_name("probes"));
        assert!(!service_is_restricted_by_name("directory"));
    }

    #[test]
    fn key_error_identity_miss_is_ex_config() {
        let err = KeyError::IdentityMissing {
            service: "mail-smtp".to_string(),
            detail: "no identity file".to_string(),
        };
        assert_eq!(err.exit_code(), EX_CONFIG);
        assert!(err.is_fail_closed_config());
        let text = err.to_string();
        assert!(!looks_like_private_key_material(&text));
    }

    #[test]
    fn service_key_config_existing_requires_expected_onion() {
        let cfg = ServiceKeyConfig {
            node: NodeId::Surmount2,
            service: "mail-smtp".to_string(),
            nickname: "mail-smtp".to_string(),
            access: ServiceAccess::Public,
            identity: IdentitySpec {
                mode: IdentityMode::Existing,
                expected_onion: None,
                legacy_nickname: None,
            },
            state_dir: PathBuf::from("/var/lib/surmount/secrets/arti-services/mail-smtp/state"),
            public_directory: None,
            private_directory: None,
            arti_bin: None,
            arti_args: vec![],
            authorized_clients: BTreeMap::new(),
            clearnet_hosts: vec![],
            listeners: vec![],
        };
        let err = cfg.require_expected_onion().unwrap_err();
        assert_eq!(err.exit_code(), EX_CONFIG);
        let run = ServiceKeyConfig {
            state_dir: PathBuf::from("/run/arti/mail-smtp"),
            identity: IdentitySpec {
                mode: IdentityMode::Bootstrap,
                expected_onion: None,
                legacy_nickname: None,
            },
            ..cfg
        };
        assert_eq!(run.check_state_dir().unwrap_err().exit_code(), EX_CONFIG);
    }
}
