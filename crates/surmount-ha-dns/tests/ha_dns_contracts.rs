//! Named dest contracts for per-host DNS-01, private keys, DKIM, idempotent DNS.
//!
//! These names mint via [`generate_host_identity`] and [`issue_host_tls_dns01`]
//! (`mock://` ACME only). Path-string leftovers (`tls_key_paths`,
//! `p=PUBLIC-...`) are not this proof. RSA-4096 DKIM mint is a wall of minutes.

use std::path::PathBuf;

use surmount_ha_dns::{
    DEFAULT_ZONE, DnsRecord, DnsUpdate, Epoch, FAILOVER_TTL, FenceToken, HaDns, NodeId,
    SELECTOR_S1_ED25519, SELECTOR_S1_RSA, SELECTOR_S2_ED25519, SELECTOR_S2_RSA, SlotColor,
    challenge_values, contains_private_pem, dkim_rr_name, selectors_for_host,
};
use surmount_host_identity::dns01::Dns01TxtPublisher;
use surmount_host_identity::{
    Dns01TxtRecord, GeneratedIdentity, HostIdentityConfig, IdentityError, InstantAcmeDns01Issuer,
    generate_host_identity, issue_host_tls_dns01, issued_pem_is_mock_directory_leaf,
    key_authorization, looks_like_private_key_material, peer_public_bundle, share_with_peer_host,
};

fn mock_cfg(node: surmount_host_identity::NodeId) -> HostIdentityConfig {
    let mut cfg = HostIdentityConfig::for_node(node, PathBuf::from("/var/lib/surmount/secrets/ha"));
    cfg.acme_directory_url = "mock://ha-dns-contracts".to_string();
    cfg
}

struct HaDns01Publisher<'a> {
    ha: &'a HaDns,
    host: &'a str,
}

impl Dns01TxtPublisher for HaDns01Publisher<'_> {
    fn add_txt(&mut self, record: &Dns01TxtRecord) -> Result<(), IdentityError> {
        if looks_like_private_key_material(&record.name)
            || looks_like_private_key_material(&record.value)
        {
            return Err(IdentityError::forbidden(
                "DNS-01 TXT must not contain private key material",
            ));
        }
        self.ha
            .publish_dns01(self.host, &record.value)
            .map_err(|err| IdentityError::Io {
                path: None,
                detail: err.message,
            })?;
        Ok(())
    }

    fn remove_txt_value(&mut self, _name: &str, value: &str) -> Result<(), IdentityError> {
        if looks_like_private_key_material(value) {
            return Err(IdentityError::forbidden(
                "DNS-01 TXT must not contain private key material",
            ));
        }
        self.ha
            .clear_dns01(self.host, value)
            .map_err(|err| IdentityError::Io {
                path: None,
                detail: err.message,
            })?;
        Ok(())
    }
}

fn mint_host(ha: &HaDns, node: surmount_host_identity::NodeId) -> GeneratedIdentity {
    let cfg = mock_cfg(node);
    let host = node.as_str();
    let mut publisher = HaDns01Publisher { ha, host };
    let identity = generate_host_identity(&cfg, &mut publisher)
        .expect("generate_host_identity must mint via mock:// DNS-01");
    assert!(
        identity.used_instant_acme_dns01,
        "generate_host_identity must set used_instant_acme_dns01 for {}",
        host
    );
    assert!(
        issued_pem_is_mock_directory_leaf(&identity.public.edge.cert_pem),
        "{} edge leaf must be the mock instant-acme directory cert",
        host
    );
    assert!(
        issued_pem_is_mock_directory_leaf(&identity.public.mail.cert_pem),
        "{} mail leaf must be the mock instant-acme directory cert",
        host
    );
    identity
}

fn mint_two_hosts(ha: &HaDns) -> (GeneratedIdentity, GeneratedIdentity) {
    (
        mint_host(ha, surmount_host_identity::NodeId::Surmount1),
        mint_host(ha, surmount_host_identity::NodeId::Surmount2),
    )
}

fn publish_minted_dkim(ha: &HaDns, identity: &GeneratedIdentity, epoch: u64, writer: NodeId) {
    let records: Vec<DnsRecord> = identity
        .public
        .dkim
        .iter()
        .map(|rec| {
            assert!(
                !rec.txt.contains("PUBLIC-"),
                "minted DKIM TXT must not be a path-string leftover: {}",
                rec.txt
            );
            DnsRecord::new(
                dkim_rr_name(&rec.selector),
                "TXT",
                rec.txt.as_str(),
                FAILOVER_TTL,
            )
        })
        .collect();
    let update = DnsUpdate {
        zone: DEFAULT_ZONE.to_string(),
        fence: FenceToken {
            epoch: Epoch(epoch),
            writer,
            slot: SlotColor::Blue,
            lease_id: format!("minted-dkim-{}", identity.public.node),
        },
        records,
    };
    ha.apply(&update)
        .expect("publish minted public DKIM through HaDns");
}

#[test]
fn certs_independent_dns01_per_host() {
    let ha = HaDns::new();
    let cfg_a = mock_cfg(surmount_host_identity::NodeId::Surmount1);
    let cfg_b = mock_cfg(surmount_host_identity::NodeId::Surmount2);
    let issuer = InstantAcmeDns01Issuer::new("mock://ha-dns-contracts");

    let mut pub_a = HaDns01Publisher {
        ha: &ha,
        host: "surmount-1",
    };
    let issued_a = issue_host_tls_dns01(&issuer, &cfg_a.certificate_names(), &mut pub_a)
        .expect("issue_host_tls_dns01 surmount-1");
    let mut pub_b = HaDns01Publisher {
        ha: &ha,
        host: "surmount-2",
    };
    let issued_b = issue_host_tls_dns01(&issuer, &cfg_b.certificate_names(), &mut pub_b)
        .expect("issue_host_tls_dns01 surmount-2");
    assert!(
        issued_a.used_instant_acme_dns01 && issued_b.used_instant_acme_dns01,
        "issue_host_tls_dns01 must set used_instant_acme_dns01"
    );
    assert!(
        issued_pem_is_mock_directory_leaf(&issued_a.cert_pem),
        "surmount-1 leaf must be the mock instant-acme directory cert"
    );
    assert!(
        issued_pem_is_mock_directory_leaf(&issued_b.cert_pem),
        "surmount-2 leaf must be the mock instant-acme directory cert"
    );
    assert_ne!(
        issued_a.cert_pem, issued_b.cert_pem,
        "per-host DNS-01 leaves must be independent"
    );
    assert_ne!(
        issued_a.key_pem, issued_b.key_pem,
        "per-host TLS private keys must be independent"
    );

    let (a, b) = mint_two_hosts(&ha);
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

    let va = key_authorization("token-a", &a.public.acme_account_thumbprint);
    let vb = key_authorization("token-b", &b.public.acme_account_thumbprint);
    assert_ne!(va, vb, "DNS-01 challenge values must differ per host");
    ha.publish_dns01("surmount-1", &va)
        .expect("publish surmount-1 DNS-01");
    ha.publish_dns01("surmount-2", &vb)
        .expect("publish surmount-2 DNS-01");
    let zone = ha.read_current().expect("zone");
    let values = challenge_values(&zone.records);
    assert!(
        values.contains(&va.as_str()),
        "surmount-1 DNS-01 TXT missing: {values:?}"
    );
    assert!(
        values.contains(&vb.as_str()),
        "surmount-2 DNS-01 TXT missing: {values:?}"
    );
    ha.clear_dns01("surmount-1", &va)
        .expect("clear surmount-1 DNS-01");
    let zone = ha.read_current().expect("zone");
    let values = challenge_values(&zone.records);
    assert!(
        !values.contains(&va.as_str()),
        "cleared surmount-1 DNS-01 still present: {values:?}"
    );
    assert!(
        values.contains(&vb.as_str()),
        "clearing surmount-1 must not drop surmount-2 DNS-01 TXT: {values:?}"
    );
}

#[test]
fn certs_private_keys_never_leave_host() {
    let ha = HaDns::new();
    let (a, b) = mint_two_hosts(&ha);
    assert!(
        a.private.edge_key_differs_from_mail() && b.private.edge_key_differs_from_mail(),
        "edge and mail private keys must differ on each host"
    );

    let debug_a = format!("{:?}", a.private);
    assert!(
        !looks_like_private_key_material(&debug_a),
        "Debug of private store leaked key material"
    );
    assert!(
        !debug_a.contains("BEGIN PRIVATE"),
        "Debug of private store leaked PEM"
    );

    let bundle = peer_public_bundle(&a.public).expect("peer public bundle");
    assert!(!looks_like_private_key_material(&bundle.edge_cert_pem));
    assert!(!looks_like_private_key_material(&bundle.mail_cert_pem));
    assert!(!bundle.edge_cert_pem.contains("BEGIN PRIVATE"));
    assert!(!bundle.mail_cert_pem.contains("BEGIN PRIVATE"));
    for rec in &bundle.dkim {
        assert!(
            !looks_like_private_key_material(&rec.txt),
            "peer DKIM TXT leaked private material: {}",
            rec.txt
        );
        assert!(
            !rec.txt.contains("PUBLIC-"),
            "peer DKIM TXT is a path-string leftover, not minted: {}",
            rec.txt
        );
    }

    match share_with_peer_host(&a.private) {
        Ok(bytes) => panic!(
            "share_with_peer_host must not return private key bytes (got {} bytes)",
            bytes.len()
        ),
        Err(err) => {
            let s = err.to_string();
            assert!(!looks_like_private_key_material(&s));
        }
    }

    let cfg_a = mock_cfg(surmount_host_identity::NodeId::Surmount1);
    let issuer = InstantAcmeDns01Issuer::new("mock://ha-dns-contracts");
    let mut publisher = HaDns01Publisher {
        ha: &ha,
        host: "surmount-1",
    };
    let issued = issue_host_tls_dns01(&issuer, &cfg_a.certificate_names(), &mut publisher)
        .expect("issue_host_tls_dns01 for private-key leak probe");
    assert!(
        issued.key_pem.contains("BEGIN") && issued.key_pem.contains("PRIVATE"),
        "issued.key_pem stays on this host"
    );
    let leak = DnsUpdate {
        zone: DEFAULT_ZONE.to_string(),
        fence: FenceToken {
            epoch: Epoch(20),
            writer: NodeId::Surmount1,
            slot: SlotColor::Blue,
            lease_id: "leak-probe".into(),
        },
        records: vec![DnsRecord::new(
            "leak",
            "TXT",
            issued.key_pem.as_str(),
            FAILOVER_TTL,
        )],
    };
    let err = ha
        .apply(&leak)
        .expect_err("HaDns must refuse a private key in DNS");
    assert!(
        err.message.to_ascii_lowercase().contains("private"),
        "refuse private key error should name the refuse: {}",
        err.message
    );
    assert!(!err.retryable, "private-key refuse is not retryable");
    let zone = ha.read_current().expect("zone");
    for record in &zone.records {
        assert!(
            !contains_private_pem(&record.name) && !contains_private_pem(&record.value),
            "zone leaked a private key: {record:?}"
        );
    }
}

#[test]
fn dkim_selectors_independent() {
    let s1 = selectors_for_host("surmount-1");
    let s2 = selectors_for_host("surmount-2");
    assert_eq!(
        s1,
        vec![SELECTOR_S1_ED25519.to_string(), SELECTOR_S1_RSA.to_string()]
    );
    assert_eq!(
        s2,
        vec![SELECTOR_S2_ED25519.to_string(), SELECTOR_S2_RSA.to_string()]
    );
    for selector in &s1 {
        assert!(
            !s2.contains(selector),
            "DKIM selector {selector} is shared across hosts"
        );
    }

    let ha = HaDns::new();
    let (a, b) = mint_two_hosts(&ha);
    let a_sel: Vec<&str> = a.public.signing_selectors();
    let b_sel: Vec<&str> = b.public.signing_selectors();
    assert_eq!(
        a_sel,
        vec![SELECTOR_S1_ED25519, SELECTOR_S1_RSA],
        "host A signs only with its own selectors"
    );
    assert_eq!(
        b_sel,
        vec![SELECTOR_S2_ED25519, SELECTOR_S2_RSA],
        "host B signs only with its own selectors"
    );

    let a_ed = a
        .public
        .dkim
        .iter()
        .find(|d| d.selector == SELECTOR_S1_ED25519)
        .expect("host A ed25519 record")
        .clone();
    let b_ed = b
        .public
        .dkim
        .iter()
        .find(|d| d.selector == SELECTOR_S2_ED25519)
        .expect("host B ed25519 record")
        .clone();
    let a_rsa = a
        .public
        .dkim
        .iter()
        .find(|d| d.selector == SELECTOR_S1_RSA)
        .expect("host A rsa record")
        .clone();
    let b_rsa = b
        .public
        .dkim
        .iter()
        .find(|d| d.selector == SELECTOR_S2_RSA)
        .expect("host B rsa record")
        .clone();
    assert_ne!(
        a_ed.public_key_b64, b_ed.public_key_b64,
        "DKIM Ed25519 public keys must be independent per host"
    );
    assert_ne!(
        a_rsa.public_key_b64, b_rsa.public_key_b64,
        "DKIM RSA public keys must be independent per host"
    );
    assert!(a_ed.txt.contains("k=ed25519") && a_ed.txt.contains("p="));
    assert!(a_rsa.txt.contains("k=rsa") && a_rsa.txt.contains("p="));
    assert!(
        !a_ed.txt.contains("PUBLIC-") && !a_rsa.txt.contains("PUBLIC-"),
        "minted DKIM TXT must not be a path-string leftover: {} / {}",
        a_ed.txt,
        a_rsa.txt
    );

    publish_minted_dkim(&ha, &a, 3, NodeId::Surmount1);
    publish_minted_dkim(&ha, &b, 4, NodeId::Surmount2);
    let records = ha.read_current().expect("zone").records;
    for rec in [&a_ed, &a_rsa, &b_ed, &b_rsa] {
        let published = records
            .iter()
            .find(|r| r.name == dkim_rr_name(&rec.selector) && r.record_type == "TXT")
            .unwrap_or_else(|| panic!("missing public DKIM TXT for {}: {records:?}", rec.selector));
        assert!(
            !published.value.contains("PUBLIC-"),
            "HaDns still uses a path-string leftover for {}: {}",
            rec.selector,
            published.value
        );
        assert_eq!(
            published.value, rec.txt,
            "published DKIM TXT must be the minted public record for {}",
            rec.selector
        );
        assert!(
            !contains_private_pem(&published.value),
            "published DKIM TXT leaked a private key"
        );
    }
}

#[test]
fn dns_update_is_idempotent() {
    let ha = HaDns::new();
    let minted = mint_host(&ha, surmount_host_identity::NodeId::Surmount1);
    let minted_dkim = minted
        .public
        .dkim
        .iter()
        .find(|d| d.selector == SELECTOR_S1_ED25519)
        .expect("minted surmount-1 ed25519 DKIM");
    assert!(
        !minted_dkim.txt.contains("PUBLIC-"),
        "idempotent apply must use minted DKIM, not a path-string leftover: {}",
        minted_dkim.txt
    );

    let spf = DnsRecord::new("@", "TXT", "v=spf1 a:mail.surmount.systems -all", 3600);
    let dkim = DnsRecord::new(
        dkim_rr_name(SELECTOR_S1_ED25519),
        "TXT",
        minted_dkim.txt.as_str(),
        FAILOVER_TTL,
    );
    let fence = FenceToken {
        epoch: Epoch(3),
        writer: NodeId::Surmount1,
        slot: SlotColor::Blue,
        lease_id: "lease-1".into(),
    };
    let update = DnsUpdate {
        zone: DEFAULT_ZONE.to_string(),
        fence: fence.clone(),
        records: vec![spf.clone(), dkim.clone()],
    };
    let first = ha.apply(&update).expect("first apply");
    let second = ha.apply(&update).expect("second apply");
    assert_eq!(
        first.records, second.records,
        "second apply of the same DnsUpdate must not grow or rewrite the zone"
    );
    let dkim_count = second
        .records
        .iter()
        .filter(|r| r.name == dkim.name && r.record_type == "TXT" && r.value == dkim.value)
        .count();
    assert_eq!(
        dkim_count, 1,
        "idempotent apply duplicated DKIM: {dkim_count}"
    );
    assert!(
        second.records.iter().any(|r| r.same_rr(&spf)),
        "unrelated SPF record was not preserved: {:?}",
        second.records
    );
    let stale = DnsUpdate {
        zone: DEFAULT_ZONE.to_string(),
        fence: FenceToken {
            epoch: Epoch(2),
            writer: NodeId::Surmount2,
            slot: SlotColor::Green,
            lease_id: "lease-stale".into(),
        },
        records: vec![DnsRecord::new("mail", "A", "203.0.113.9", FAILOVER_TTL)],
    };
    let err = ha.apply(&stale).expect_err("stale epoch must be refused");
    assert!(
        err.message.contains("stale"),
        "stale epoch error should say stale: {}",
        err.message
    );
    assert!(!err.retryable, "stale epoch is not retryable");
    let after_stale = ha.read_current().expect("zone");
    assert!(
        !after_stale
            .records
            .iter()
            .any(|r| r.name == "mail" && r.record_type == "A"),
        "stale epoch must not write records"
    );
    for record in &after_stale.records {
        assert!(
            !contains_private_pem(&record.name) && !contains_private_pem(&record.value),
            "idempotent apply leaked a private key: {record:?}"
        );
    }
}
