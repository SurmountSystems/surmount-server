//! Per-host DKIM selectors for Heartwood spec 7.2.
//!
//! Each host keeps its own Ed25519 and RSA private keys. The on-disk path for
//! each algorithm is the same on both hosts; the bytes differ. A node signs
//! only with selectors that belong to its local host.

use serde_json::{Value, json};

use crate::error::{Result, ToolError};

/// Host-local DKIM key directory.
pub const DKIM_KEY_DIR: &str = "/var/lib/surmount/secrets/mail/dkim";
/// Selector year-month suffix from Heartwood spec 7.2.
pub const DKIM_SELECTOR_STAMP: &str = "202612";

/// DKIM algorithm a Surmount mail node publishes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DkimAlgorithm {
    Ed25519,
    Rsa,
}

impl DkimAlgorithm {
    fn slug(self) -> &'static str {
        match self {
            Self::Ed25519 => "ed25519",
            Self::Rsa => "rsa",
        }
    }
}

/// Same path on both hosts for this algorithm. Contents are host-local.
pub fn dkim_key_path(algo: DkimAlgorithm) -> String {
    match algo {
        DkimAlgorithm::Ed25519 => format!("{DKIM_KEY_DIR}/ed25519.pem"),
        DkimAlgorithm::Rsa => format!("{DKIM_KEY_DIR}/rsa.pem"),
    }
}

/// Selector local-part: `surmount-1-ed25519-202612`.
pub fn dkim_selector(host: &str, algo: DkimAlgorithm) -> Result<String> {
    match host {
        "surmount-1" | "surmount-2" => Ok(format!("{host}-{}-{DKIM_SELECTOR_STAMP}", algo.slug())),
        _ => Err(ToolError::fail(format!("unknown DKIM host {host}"))),
    }
}

/// DNS owner name: `surmount-1-ed25519-202612._domainkey.<domain>`.
pub fn dkim_dns_owner(host: &str, algo: DkimAlgorithm, domain: &str) -> Result<String> {
    Ok(format!(
        "{}._domainkey.{domain}",
        dkim_selector(host, algo)?
    ))
}

/// True when this node may sign with `selector`.
pub fn host_owns_selector(host: &str, selector: &str) -> bool {
    let prefix = format!("{host}-");
    selector.starts_with(&prefix)
}

/// All four published selectors for a domain (public records only).
pub fn published_selectors(domain: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    for host in ["surmount-1", "surmount-2"] {
        for algo in [DkimAlgorithm::Ed25519, DkimAlgorithm::Rsa] {
            out.push(dkim_dns_owner(host, algo, domain)?);
        }
    }
    Ok(out)
}

/// Signing plan for one host. Private key bytes never appear.
pub fn signing_plan(host: &str, domain: &str) -> Result<Value> {
    let ed = dkim_selector(host, DkimAlgorithm::Ed25519)?;
    let rsa = dkim_selector(host, DkimAlgorithm::Rsa)?;
    Ok(json!({
        "host": host,
        "domain": domain,
        "signatures": [
            {
                "algorithm": "ed25519",
                "selector": ed,
                "keyFile": dkim_key_path(DkimAlgorithm::Ed25519)
            },
            {
                "algorithm": "rsa",
                "selector": rsa,
                "keyFile": dkim_key_path(DkimAlgorithm::Rsa)
            }
        ]
    }))
}
