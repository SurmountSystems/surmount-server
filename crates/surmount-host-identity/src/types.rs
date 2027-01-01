//! Public types. Private keys are not serializable and are not in this module.

use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::IdentityError;

/// HA node id. Wire strings match spec section 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum NodeId {
    #[serde(rename = "surmount-1")]
    Surmount1,
    #[serde(rename = "surmount-2")]
    Surmount2,
    #[serde(rename = "surmount-witness")]
    Witness,
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl NodeId {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Surmount1 => "surmount-1",
            Self::Surmount2 => "surmount-2",
            Self::Witness => "surmount-witness",
        }
    }

    pub fn parse(s: &str) -> Result<Self, IdentityError> {
        match s {
            "surmount-1" => Ok(Self::Surmount1),
            "surmount-2" => Ok(Self::Surmount2),
            "surmount-witness" => Ok(Self::Witness),
            other => Err(IdentityError::ConfigMissing {
                path: None,
                detail: format!("unknown node {other}"),
            }),
        }
    }

    /// Host-specific DNS name for this node (public).
    pub fn host_dns_name(self) -> String {
        format!("{}.surmount.systems", self.as_str())
    }
}

/// Shared service names that every HA host's certificates must cover.
pub const DEFAULT_SHARED_SERVICE_NAMES: &[&str] = &[
    "mail.surmount.systems",
    "services.surmount.systems",
    "surmount.systems",
];

/// Reissue when remaining leaf lifetime is under this many days.
pub const DEFAULT_RENEW_DAYS_BEFORE_EXPIRY: u64 = 30;

/// Let's Encrypt production ACME directory (browser-trusted). Tests use `mock://`.
///
/// See [Let's Encrypt ACME](https://letsencrypt.org/docs/acme-protocol-updates/)
/// (accessed: 2026-12-27).
pub const LETS_ENCRYPT_PRODUCTION_DIRECTORY: &str =
    "https://acme-v02.api.letsencrypt.org/directory";

/// Old public DKIM selectors kept for verify-only (no private keys).
pub const LEGACY_DKIM_SELECTORS: &[&str] = &["stalwart", "stalwart-rsa"];

/// Host-local paths and names. Secret *values* never belong in this struct.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostIdentityConfig {
    pub node: NodeId,
    /// `/var/lib/surmount/secrets/ha` on this host. Never a git or store path.
    pub secrets_root: PathBuf,
    #[serde(default = "default_shared_names")]
    pub shared_names: Vec<String>,
    #[serde(default)]
    pub host_names: Vec<String>,
    #[serde(default = "default_renew_days")]
    pub renew_days_before_expiry: u64,
    /// ACME directory URL. Production is Let's Encrypt production. Tests use `mock://`.
    #[serde(default = "default_acme_directory")]
    pub acme_directory_url: String,
    /// Host path to a DNS-01 hook executable. Not an API token.
    #[serde(default)]
    pub dns01_hook_path: Option<PathBuf>,
}

fn default_shared_names() -> Vec<String> {
    DEFAULT_SHARED_SERVICE_NAMES
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

fn default_renew_days() -> u64 {
    DEFAULT_RENEW_DAYS_BEFORE_EXPIRY
}

fn default_acme_directory() -> String {
    LETS_ENCRYPT_PRODUCTION_DIRECTORY.to_string()
}

impl HostIdentityConfig {
    pub fn for_node(node: NodeId, secrets_root: PathBuf) -> Self {
        Self {
            node,
            secrets_root,
            shared_names: default_shared_names(),
            host_names: vec![node.host_dns_name()],
            renew_days_before_expiry: DEFAULT_RENEW_DAYS_BEFORE_EXPIRY,
            acme_directory_url: default_acme_directory(),
            dns01_hook_path: None,
        }
    }

    pub fn check(&self) -> Result<(), IdentityError> {
        let root = self.secrets_root.as_path();
        if !root.is_absolute() {
            return Err(IdentityError::ConfigMissing {
                path: Some(self.secrets_root.clone()),
                detail: "secrets_root must be an absolute host path".to_string(),
            });
        }
        if is_forbidden_secret_root(root) {
            return Err(IdentityError::Forbidden {
                detail: "secrets_root must not be under git or /nix/store".to_string(),
            });
        }
        if self.shared_names.is_empty() {
            return Err(IdentityError::ConfigMissing {
                path: None,
                detail: "shared_names must list the service names on the certificate".to_string(),
            });
        }
        if !(self.acme_directory_url.starts_with("mock://")
            || self.acme_directory_url.starts_with("https://"))
        {
            return Err(IdentityError::ConfigMissing {
                path: None,
                detail: format!(
                    "acme_directory_url must be mock:// or https:// (Let's Encrypt production), got {}",
                    self.acme_directory_url
                ),
            });
        }
        Ok(())
    }

    /// Shared service names plus this host's own names.
    pub fn certificate_names(&self) -> Vec<String> {
        let mut names = self.shared_names.clone();
        if self.host_names.is_empty() {
            names.push(self.node.host_dns_name());
        } else {
            names.extend(self.host_names.iter().cloned());
        }
        names.sort();
        names.dedup();
        names
    }

    pub fn tls_dir(&self) -> PathBuf {
        self.secrets_root.join("tls").join(self.node.as_str())
    }

    pub fn dkim_dir(&self) -> PathBuf {
        self.secrets_root.join("dkim").join(self.node.as_str())
    }

    pub fn acme_dir(&self) -> PathBuf {
        self.secrets_root.join("acme").join(self.node.as_str())
    }

    pub fn dnssec_dir(&self) -> PathBuf {
        self.secrets_root.join("dnssec").join(self.node.as_str())
    }

    pub fn edge_key_path(&self) -> PathBuf {
        self.tls_dir().join("edge-key.pem")
    }

    pub fn edge_cert_path(&self) -> PathBuf {
        self.tls_dir().join("edge-cert.pem")
    }

    pub fn mail_key_path(&self) -> PathBuf {
        self.tls_dir().join("mail-key.pem")
    }

    pub fn mail_cert_path(&self) -> PathBuf {
        self.tls_dir().join("mail-cert.pem")
    }
}

fn is_forbidden_secret_root(path: &Path) -> bool {
    let s = path.to_string_lossy();
    s.starts_with("/nix/store") || s.contains("/.git/") || s.ends_with("/.git")
}

/// Public TLS identity for one purpose (edge or mail). No private key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TlsPublicIdentity {
    pub purpose: TlsPurpose,
    pub names: Vec<String>,
    pub fingerprint_sha256: String,
    pub cert_pem: String,
}

/// Edge and mail must not share a private key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TlsPurpose {
    Edge,
    Mail,
}

/// Public DKIM record. Selector names are public; private keys are not here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DkimPublicRecord {
    pub selector: String,
    pub algorithm: DkimAlgorithm,
    pub txt: String,
    pub public_key_b64: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DkimAlgorithm {
    Ed25519,
    Rsa4096,
}

/// Public snapshot of this host. Safe to serialize and send to a peer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostPublicIdentity {
    pub node: NodeId,
    pub edge: TlsPublicIdentity,
    pub mail: TlsPublicIdentity,
    pub acme_account_thumbprint: String,
    pub dkim: Vec<DkimPublicRecord>,
}

impl HostPublicIdentity {
    pub fn signing_selectors(&self) -> Vec<&str> {
        self.dkim.iter().map(|d| d.selector.as_str()).collect()
    }
}

/// DNS-01 TXT payload. Challenge values are public; private keys never go here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dns01TxtRecord {
    pub name: String,
    pub value: String,
    pub ttl: u32,
}

/// Public bundle a peer may receive. There is no private-key field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeerPublicBundle {
    pub node: NodeId,
    pub edge_cert_pem: String,
    pub mail_cert_pem: String,
    pub edge_fingerprint_sha256: String,
    pub mail_fingerprint_sha256: String,
    pub acme_account_thumbprint: String,
    pub dkim: Vec<DkimPublicRecord>,
}

impl PeerPublicBundle {
    pub fn from_public(id: &HostPublicIdentity) -> Self {
        Self {
            node: id.node,
            edge_cert_pem: id.edge.cert_pem.clone(),
            mail_cert_pem: id.mail.cert_pem.clone(),
            edge_fingerprint_sha256: id.edge.fingerprint_sha256.clone(),
            mail_fingerprint_sha256: id.mail.fingerprint_sha256.clone(),
            acme_account_thumbprint: id.acme_account_thumbprint.clone(),
            dkim: id.dkim.clone(),
        }
    }
}

/// True when `text` looks like private key material (PEM, age, or DKIM secret).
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_like_private_key_material_catches_pem() {
        assert!(looks_like_private_key_material(concat!(
            "-----BEGIN ",
            "PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----"
        )));
        assert!(!looks_like_private_key_material(
            "-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----"
        ));
        assert!(!looks_like_private_key_material(
            "v=DKIM1; k=ed25519; p=AAAA"
        ));
    }
}
