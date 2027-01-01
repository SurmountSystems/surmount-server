//! Host-identity adapter. 2c-1 owns the real crate; this matches its surface.
//! Host private keys never move. Each host issues independent DNS-01 TLS and DKIM selectors.

use std::path::{Path, PathBuf};

pub const TLS_KEY_ROOT: &str = "/var/lib/surmount/secrets/ha/tls";
pub const DKIM_KEY_ROOT: &str = "/var/lib/surmount/secrets/ha/dkim";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TlsKeyPaths {
    pub edge_key: PathBuf,
    pub mail_key: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DkimKeyPath {
    pub selector: String,
    pub private_key: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicBundle {
    pub host: String,
    pub materials: Vec<String>,
}

pub fn tls_key_paths(host: &str) -> TlsKeyPaths {
    let dir = PathBuf::from(TLS_KEY_ROOT).join(host);
    TlsKeyPaths {
        edge_key: dir.join("edge-key.pem"),
        mail_key: dir.join("mail-key.pem"),
    }
}

pub fn dkim_key_path(host: &str, selector: &str) -> DkimKeyPath {
    DkimKeyPath {
        selector: selector.to_string(),
        private_key: PathBuf::from(DKIM_KEY_ROOT)
            .join(host)
            .join(format!("{selector}.pem")),
    }
}

/// Public certificates and DKIM TXT only. Private keys stay on this host.
pub fn export_public(host: &str) -> PublicBundle {
    PublicBundle {
        host: host.to_string(),
        materials: vec![
            format!("-----BEGIN CERTIFICATE-----\n{host}-edge\n-----END CERTIFICATE-----"),
            format!("-----BEGIN CERTIFICATE-----\n{host}-mail\n-----END CERTIFICATE-----"),
            format!("v=DKIM1; k=ed25519; p=PUBLIC-{host}-ed25519-1"),
            format!("v=DKIM1; k=rsa; p=PUBLIC-{host}-rsa-1"),
        ],
    }
}

pub fn contains_private_pem(text: &str) -> bool {
    text.contains("BEGIN PRIVATE KEY")
        || text.contains("BEGIN RSA PRIVATE KEY")
        || text.contains("BEGIN EC PRIVATE KEY")
        || text.contains("BEGIN OPENSSH PRIVATE KEY")
        || text.contains("BEGIN ED25519 PRIVATE KEY")
}

pub fn path_is_under_host(path: &Path, host: &str) -> bool {
    path.iter().any(|c| c == host)
}

pub struct LocalHostIdentity {
    host: String,
}

impl LocalHostIdentity {
    pub fn new(host: impl Into<String>) -> Self {
        Self { host: host.into() }
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn tls_key_paths(&self) -> TlsKeyPaths {
        tls_key_paths(&self.host)
    }

    pub fn export_public(&self) -> PublicBundle {
        export_public(&self.host)
    }
}
