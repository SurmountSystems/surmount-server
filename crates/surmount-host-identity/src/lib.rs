//! Per-host DNS-01 TLS certificates and DKIM selectors.
//!
//! Each host generates its own keys on that host. Private keys never leave
//! the machine. Peer export is public certificates, public DKIM records, and
//! public ACME thumbprints only.
//!
//! 2c-2 implements Namecheap / zone adapters against [`dns01::Dns01TxtPublisher`].
//! This crate does not call Namecheap and does not embed API tokens.
//! CLI generate publishes DNS-01 through [`hickory_dns01::HickoryDns01Publisher`]
//! wrapping [`surmount_ha_dns::HickoryAuthZone`].

pub mod acme_issue;
pub mod dkim;
pub mod dns01;
pub mod error;
pub mod hickory_dns01;
pub mod identity;
pub mod peer;
pub mod renew;
pub mod types;

pub use acme_issue::{InstantAcmeDns01Issuer, IssuedCert, issued_pem_is_mock_directory_leaf};
pub use dkim::{ed25519_selector, rsa_selector, signing_selectors};
pub use dns01::{
    Dns01TxtPublisher, Dns01TxtSet, InMemoryDns01Zone, acme_challenge_name, key_authorization,
};
pub use error::{EX_CONFIG, IdentityError};
pub use hickory_dns01::{HickoryDns01Publisher, cli_generate_publisher};
pub use identity::{
    GeneratedIdentity, HostPrivateStore, generate_host_identity, issue_host_tls_dns01,
    issue_self_signed, persist_identity,
};
pub use peer::{peer_public_bundle, share_with_peer_host};
pub use renew::{needs_renew, renew_if_due};
pub use types::{
    DEFAULT_RENEW_DAYS_BEFORE_EXPIRY, DEFAULT_SHARED_SERVICE_NAMES, DkimAlgorithm,
    DkimPublicRecord, Dns01TxtRecord, HostIdentityConfig, HostPublicIdentity,
    LEGACY_DKIM_SELECTORS, LETS_ENCRYPT_PRODUCTION_DIRECTORY, NodeId, PeerPublicBundle,
    TlsPublicIdentity, TlsPurpose, looks_like_private_key_material,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn ha_cfg(node: NodeId) -> HostIdentityConfig {
        let mut cfg =
            HostIdentityConfig::for_node(node, PathBuf::from("/var/lib/surmount/secrets/ha"));
        cfg.acme_directory_url = "mock://in-process".to_string();
        cfg
    }

    fn generate_ha(node: NodeId) -> GeneratedIdentity {
        let cfg = ha_cfg(node);
        let mut zone = InMemoryDns01Zone::new();
        generate_host_identity(&cfg, &mut zone).unwrap()
    }

    #[test]
    fn certs_private_keys_never_leave_host() {
        let a = generate_ha(NodeId::Surmount1);
        let b = generate_ha(NodeId::Surmount2);
        assert!(a.private.edge_key_differs_from_mail());
        assert!(b.private.edge_key_differs_from_mail());

        let debug_a = format!("{:?}", a.private);
        assert!(
            !looks_like_private_key_material(&debug_a),
            "Debug of private store leaked key material"
        );
        assert!(
            !debug_a.contains("BEGIN PRIVATE"),
            "Debug of private store leaked PEM"
        );

        let bundle = peer_public_bundle(&a.public).unwrap();
        let json = serde_json::to_string(&bundle).expect("peer bundle json");
        assert!(
            !looks_like_private_key_material(&json),
            "peer public JSON must not contain private key material"
        );
        assert!(!json.contains("BEGIN PRIVATE"));
        assert!(!json.contains("age-encryption.org"));

        match share_with_peer_host(&a.private) {
            Ok(bytes) => {
                panic!(
                    "share_with_peer_host must not return private key bytes (got {} bytes)",
                    bytes.len()
                );
            }
            Err(e) => {
                let s = e.to_string();
                assert!(!looks_like_private_key_material(&s));
                let edge = a.private.edge_key_bytes();
                if !edge.is_empty() {
                    assert!(
                        !s.as_bytes()
                            .windows(edge.len())
                            .any(|w| w == edge.as_slice()),
                        "error text must not contain private key bytes"
                    );
                }
            }
        }
    }

    #[test]
    fn certs_independent_dns01_per_host() {
        let a = generate_ha(NodeId::Surmount1);
        let b = generate_ha(NodeId::Surmount2);

        assert!(
            a.used_instant_acme_dns01 && b.used_instant_acme_dns01,
            "generate_host_identity must use instant-acme DNS-01, not issue_self_signed"
        );
        assert_ne!(
            a.public.edge.fingerprint_sha256, b.public.edge.fingerprint_sha256,
            "edge fingerprints must be independent per host"
        );
        assert_ne!(
            a.public.mail.fingerprint_sha256, b.public.mail.fingerprint_sha256,
            "mail fingerprints must be independent per host"
        );
        assert_ne!(
            a.public.edge.fingerprint_sha256, a.public.mail.fingerprint_sha256,
            "edge and mail must not share a certificate"
        );
        assert_ne!(
            a.public.acme_account_thumbprint, b.public.acme_account_thumbprint,
            "ACME account thumbprints must be independent per host"
        );
        assert!(
            !a.private.shares_any_secret(&b.private),
            "host A and host B must not share TLS, ACME, or DKIM private material"
        );

        assert!(
            a.public
                .edge
                .names
                .iter()
                .any(|n| n == "mail.surmount.systems")
        );
        assert!(
            a.public
                .edge
                .names
                .iter()
                .any(|n| n == "surmount-1.surmount.systems")
        );
        assert!(
            b.public
                .edge
                .names
                .iter()
                .any(|n| n == "surmount-2.surmount.systems")
        );

        let name = acme_challenge_name("mail.surmount.systems");
        let va = key_authorization("token-a", &a.public.acme_account_thumbprint);
        let vb = key_authorization("token-b", &b.public.acme_account_thumbprint);
        assert_ne!(va, vb, "DNS-01 challenge values must differ per host");

        let mut zone = Dns01TxtSet::new(name.clone());
        zone.add_txt(&Dns01TxtRecord {
            name: name.clone(),
            value: va.clone(),
            ttl: 60,
        })
        .unwrap();
        zone.add_txt(&Dns01TxtRecord {
            name: name.clone(),
            value: vb.clone(),
            ttl: 60,
        })
        .unwrap();
        assert_eq!(zone.values().len(), 2);
        zone.remove_txt_value(&name, &va).unwrap();
        assert_eq!(zone.values(), std::slice::from_ref(&vb));
    }

    #[test]
    fn dkim_selectors_independent() {
        let a = generate_ha(NodeId::Surmount1);
        let b = generate_ha(NodeId::Surmount2);

        let a_sel: Vec<&str> = a.public.signing_selectors();
        let b_sel: Vec<&str> = b.public.signing_selectors();
        assert_eq!(
            a_sel,
            vec!["surmount-1-ed25519-1", "surmount-1-rsa-1"],
            "host A signs only with its own selectors"
        );
        assert_eq!(
            b_sel,
            vec!["surmount-2-ed25519-1", "surmount-2-rsa-1"],
            "host B signs only with its own selectors"
        );
        for legacy in LEGACY_DKIM_SELECTORS {
            assert!(
                !a_sel.iter().any(|s| s == legacy),
                "legacy selector {legacy} is verify-only, not a signing selector"
            );
            assert!(!b_sel.iter().any(|s| s == legacy));
        }

        let a_ed = a
            .public
            .dkim
            .iter()
            .find(|d| d.selector == "surmount-1-ed25519-1")
            .expect("host A ed25519 record");
        let b_ed = b
            .public
            .dkim
            .iter()
            .find(|d| d.selector == "surmount-2-ed25519-1")
            .expect("host B ed25519 record");
        let a_rsa = a
            .public
            .dkim
            .iter()
            .find(|d| d.selector == "surmount-1-rsa-1")
            .expect("host A rsa record");
        let b_rsa = b
            .public
            .dkim
            .iter()
            .find(|d| d.selector == "surmount-2-rsa-1")
            .expect("host B rsa record");
        assert_ne!(
            a_ed.public_key_b64, b_ed.public_key_b64,
            "DKIM Ed25519 public keys must be independent per host"
        );
        assert_ne!(
            a_rsa.public_key_b64, b_rsa.public_key_b64,
            "DKIM RSA public keys must be independent per host"
        );
        assert!(a_ed.txt.contains("k=ed25519"));
        assert!(a_rsa.txt.contains("k=rsa"));
        assert!(
            !a.private.shares_any_secret(&b.private),
            "DKIM private keys must not be shared between hosts"
        );
    }
}
