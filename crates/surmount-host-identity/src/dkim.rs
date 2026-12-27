//! Per-host DKIM selector names. Private keys stay in HostPrivateStore.

use crate::types::{DkimAlgorithm, NodeId};

/// Ed25519 selector for this node (public name).
pub fn ed25519_selector(node: NodeId) -> String {
    format!("{}-ed25519-1", node.as_str())
}

/// RSA-4096 selector for this node (public name).
pub fn rsa_selector(node: NodeId) -> String {
    format!("{}-rsa-1", node.as_str())
}

/// Selectors this host may sign with. Never the other host's selectors.
pub fn signing_selectors(node: NodeId) -> [String; 2] {
    [ed25519_selector(node), rsa_selector(node)]
}

/// DKIM TXT from a public key (no private material).
pub fn dkim_txt(algorithm: DkimAlgorithm, public_key_b64: &str) -> String {
    match algorithm {
        DkimAlgorithm::Ed25519 => format!("v=DKIM1; k=ed25519; p={public_key_b64}"),
        DkimAlgorithm::Rsa4096 => format!("v=DKIM1; k=rsa; p={public_key_b64}"),
    }
}

/// True when a selector belongs to `node` (prefix `{node}-`).
pub fn selector_belongs_to_node(selector: &str, node: NodeId) -> bool {
    selector.starts_with(&format!("{}-", node.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signing_selectors_are_host_prefixed() {
        let a = signing_selectors(NodeId::Surmount1);
        assert_eq!(a[0], "surmount-1-ed25519-1");
        assert_eq!(a[1], "surmount-1-rsa-1");
        let b = signing_selectors(NodeId::Surmount2);
        assert_eq!(b[0], "surmount-2-ed25519-1");
        assert_eq!(b[1], "surmount-2-rsa-1");
        assert_ne!(a, b);
    }
}
