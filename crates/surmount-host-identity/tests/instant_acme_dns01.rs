//! HA issuance is instant-acme DNS-01. These tests never call issue_self_signed.

use std::time::{Duration, SystemTime};

use surmount_host_identity::dns01::Dns01TxtPublisher;
use surmount_host_identity::{
    DEFAULT_RENEW_DAYS_BEFORE_EXPIRY, Dns01TxtRecord, HostIdentityConfig, IdentityError,
    InMemoryDns01Zone, InstantAcmeDns01Issuer, NodeId, acme_challenge_name, generate_host_identity,
    issue_host_tls_dns01, issued_pem_is_mock_directory_leaf, needs_renew, renew_if_due,
    signing_selectors,
};

#[derive(Default)]
struct RecordingPublisher {
    history: Vec<String>,
}

impl Dns01TxtPublisher for RecordingPublisher {
    fn add_txt(&mut self, record: &Dns01TxtRecord) -> Result<(), IdentityError> {
        self.history.push(record.name.clone());
        Ok(())
    }

    fn remove_txt_value(&mut self, _name: &str, _value: &str) -> Result<(), IdentityError> {
        Ok(())
    }
}

fn mock_issuer() -> InstantAcmeDns01Issuer {
    InstantAcmeDns01Issuer::new("mock://in-process")
}

fn host_names() -> Vec<String> {
    vec!["mail.surmount.systems".to_string()]
}

#[test]
fn instant_acme_order_ready_not_rcgen_self_signed() {
    let issuer = mock_issuer();
    let names = host_names();
    let mut publisher = RecordingPublisher::default();
    let issued = issue_host_tls_dns01(&issuer, &names, &mut publisher)
        .expect("mock DNS-01 order must complete");
    assert!(
        issued.used_instant_acme_dns01,
        "HA path must set used_instant_acme_dns01"
    );
    assert!(
        publisher
            .history
            .iter()
            .any(|n| n.starts_with("_acme-challenge.")),
        "DNS-01 must publish _acme-challenge, history={:?}",
        publisher.history
    );
    assert!(
        issued.cert_pem.contains("BEGIN CERTIFICATE"),
        "issued cert PEM missing"
    );
    assert!(
        issued.key_pem.contains("BEGIN") && issued.key_pem.contains("PRIVATE"),
        "private key stays on IssuedCert.key_pem"
    );
    assert!(
        !issued.cert_pem.contains("BEGIN PRIVATE"),
        "cert PEM must not carry the private key"
    );
}

#[test]
fn renew_reissues_when_days_remaining_below_30() {
    assert_eq!(DEFAULT_RENEW_DAYS_BEFORE_EXPIRY, 30);
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let ten_days = now + Duration::from_secs(10 * 86_400);
    let ninety_days = now + Duration::from_secs(90 * 86_400);
    let issuer = mock_issuer();
    let names = host_names();

    assert!(needs_renew(now, ten_days, DEFAULT_RENEW_DAYS_BEFORE_EXPIRY));
    let mut due_pub = RecordingPublisher::default();
    let due = renew_if_due(
        now,
        ten_days,
        DEFAULT_RENEW_DAYS_BEFORE_EXPIRY,
        &issuer,
        &names,
        &mut due_pub,
    )
    .expect("renew when 10 days remain");
    let issued = due.expect("renew_if_due must issue when remaining is below 30 days");
    assert!(issued.used_instant_acme_dns01);
    assert!(
        due_pub
            .history
            .iter()
            .any(|n| n.starts_with("_acme-challenge."))
    );

    assert!(!needs_renew(
        now,
        ninety_days,
        DEFAULT_RENEW_DAYS_BEFORE_EXPIRY
    ));
    let mut skip_pub = RecordingPublisher::default();
    let skip = renew_if_due(
        now,
        ninety_days,
        DEFAULT_RENEW_DAYS_BEFORE_EXPIRY,
        &issuer,
        &names,
        &mut skip_pub,
    )
    .expect("skip when 90 days remain");
    assert!(
        skip.is_none(),
        "renew_if_due must not issue when remaining is 90 days"
    );
    assert!(
        skip_pub.history.is_empty(),
        "not-due renew must not publish DNS-01"
    );
}

fn mock_generate_cfg(node: NodeId) -> HostIdentityConfig {
    let mut cfg = HostIdentityConfig::for_node(
        node,
        std::path::PathBuf::from("/var/lib/surmount/secrets/ha"),
    );
    cfg.acme_directory_url = "mock://in-process".to_string();
    cfg
}

/// Dest contract: generate_host_identity must mint via instant-acme DNS-01.
/// Fails while generate still calls issue_self_signed (no _acme-challenge, no
/// mock directory org, used_instant_acme_dns01 stays false). RSA-4096 DKIM
/// keeps this off the 0.00s hasInfix path.
#[test]
fn generate_host_identity_uses_instant_acme_dns01_not_self_signed() {
    let cfg_a = mock_generate_cfg(NodeId::Surmount1);
    let cfg_b = mock_generate_cfg(NodeId::Surmount2);
    let mut zone_a = InMemoryDns01Zone::new();
    let mut zone_b = InMemoryDns01Zone::new();
    let a = generate_host_identity(&cfg_a, &mut zone_a)
        .expect("generate_host_identity must complete via DNS-01");
    let b = generate_host_identity(&cfg_b, &mut zone_b)
        .expect("generate_host_identity must complete via DNS-01");

    assert!(
        a.used_instant_acme_dns01 && b.used_instant_acme_dns01,
        "generate_host_identity must set used_instant_acme_dns01 (not issue_self_signed)"
    );
    assert!(
        a.private.edge_key_differs_from_mail() && b.private.edge_key_differs_from_mail(),
        "edge and mail private keys stay independent per host"
    );
    assert_ne!(
        a.public.edge.fingerprint_sha256, b.public.edge.fingerprint_sha256,
        "edge fingerprints must be independent per host"
    );
    assert_ne!(
        a.public.acme_account_thumbprint, b.public.acme_account_thumbprint,
        "ACME account thumbprints must be independent per host"
    );

    let names_a = cfg_a.certificate_names();
    for host in &names_a {
        let challenge = acme_challenge_name(host);
        assert!(
            !zone_a.values_for(&challenge).is_empty(),
            "generate must publish _acme-challenge for {host}, names={:?}",
            zone_a.names()
        );
    }
    assert!(
        issued_pem_is_mock_directory_leaf(&a.public.edge.cert_pem),
        "generate edge cert must be the mock instant-acme leaf, not rcgen issue_self_signed"
    );
    assert!(
        issued_pem_is_mock_directory_leaf(&a.public.mail.cert_pem),
        "generate mail cert must be the mock instant-acme leaf, not rcgen issue_self_signed"
    );

    let now = SystemTime::now();
    assert!(
        !needs_renew(now, a.edge_not_after, DEFAULT_RENEW_DAYS_BEFORE_EXPIRY),
        "fresh generate leaf must sit outside the 30-day renew window"
    );
    let ten_days = now + Duration::from_secs(10 * 86_400);
    assert!(needs_renew(now, ten_days, DEFAULT_RENEW_DAYS_BEFORE_EXPIRY));
    let issuer = InstantAcmeDns01Issuer::new(cfg_a.acme_directory_url.clone());
    let mut due_pub = InMemoryDns01Zone::new();
    let due = renew_if_due(
        now,
        ten_days,
        DEFAULT_RENEW_DAYS_BEFORE_EXPIRY,
        &issuer,
        &names_a,
        &mut due_pub,
    )
    .expect("renew when 10 days remain");
    let issued = due.expect("renew_if_due must issue when remaining is below 30 days");
    assert!(issued.used_instant_acme_dns01);
    assert!(
        due_pub
            .names()
            .iter()
            .any(|n| n.starts_with("_acme-challenge.")),
        "renew-if-due from generate path must publish DNS-01"
    );

    let a_sel = signing_selectors(NodeId::Surmount1);
    let b_sel = signing_selectors(NodeId::Surmount2);
    assert_eq!(a_sel[0], "surmount-1-ed25519-1");
    assert_eq!(a_sel[1], "surmount-1-rsa-1");
    assert_eq!(b_sel[0], "surmount-2-ed25519-1");
    assert_eq!(b_sel[1], "surmount-2-rsa-1");
    assert!(
        a.public
            .dkim
            .iter()
            .any(|d| d.selector == "surmount-1-ed25519-1")
    );
    assert!(
        a.public
            .dkim
            .iter()
            .any(|d| d.selector == "surmount-1-rsa-1")
    );
    assert!(
        b.public
            .dkim
            .iter()
            .any(|d| d.selector == "surmount-2-ed25519-1")
    );
    assert!(
        b.public
            .dkim
            .iter()
            .any(|d| d.selector == "surmount-2-rsa-1")
    );
}
