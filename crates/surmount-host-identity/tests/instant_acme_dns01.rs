//! HA issuance is instant-acme DNS-01. These tests never call issue_self_signed.

use std::time::{Duration, SystemTime};

use surmount_host_identity::dns01::Dns01TxtPublisher;
use surmount_host_identity::{
    DEFAULT_RENEW_DAYS_BEFORE_EXPIRY, Dns01TxtRecord, IdentityError, InstantAcmeDns01Issuer,
    issue_host_tls_dns01, needs_renew, renew_if_due,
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
