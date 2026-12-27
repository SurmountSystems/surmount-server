//! Named dest contracts for per-host DNS-01, private keys, DKIM, idempotent DNS.

use surmount_ha_dns::{
    DEFAULT_ZONE, DnsRecord, DnsUpdate, Epoch, FAILOVER_TTL, FenceToken, HaDns, NodeId,
    SELECTOR_S1_ED25519, SELECTOR_S1_RSA, SELECTOR_S2_ED25519, SELECTOR_S2_RSA, SlotColor,
    challenge_values, contains_private_pem, dkim_key_path, dkim_rr_name, export_public,
    path_is_under_host, selectors_for_host, tls_key_paths,
};

#[test]
fn certs_independent_dns01_per_host() {
    let ha = HaDns::new();
    ha.publish_dns01("surmount-1", "txt-s1")
        .expect("publish surmount-1 DNS-01");
    ha.publish_dns01("surmount-2", "txt-s2")
        .expect("publish surmount-2 DNS-01");
    let zone = ha.read_current().expect("zone");
    let values = challenge_values(&zone.records);
    assert!(
        values.contains(&"txt-s1"),
        "surmount-1 DNS-01 TXT missing: {values:?}"
    );
    assert!(
        values.contains(&"txt-s2"),
        "surmount-2 DNS-01 TXT missing: {values:?}"
    );
    ha.clear_dns01("surmount-1", "txt-s1")
        .expect("clear surmount-1 DNS-01");
    let zone = ha.read_current().expect("zone");
    let values = challenge_values(&zone.records);
    assert!(
        !values.contains(&"txt-s1"),
        "cleared surmount-1 DNS-01 still present: {values:?}"
    );
    assert!(
        values.contains(&"txt-s2"),
        "clearing surmount-1 must not drop surmount-2 DNS-01 TXT: {values:?}"
    );
}

#[test]
fn certs_private_keys_never_leave_host() {
    let s1 = tls_key_paths("surmount-1");
    let s2 = tls_key_paths("surmount-2");
    assert_ne!(
        s1.edge_key, s2.edge_key,
        "edge private key path is shared across hosts"
    );
    assert_ne!(
        s1.mail_key, s2.mail_key,
        "mail private key path is shared across hosts"
    );
    assert_ne!(
        s1.edge_key, s1.mail_key,
        "edge and mail must not share a private key path"
    );
    assert!(
        path_is_under_host(&s1.edge_key, "surmount-1"),
        "surmount-1 edge key is not under its host dir: {}",
        s1.edge_key.display()
    );
    assert!(
        path_is_under_host(&s2.edge_key, "surmount-2"),
        "surmount-2 edge key is not under its host dir: {}",
        s2.edge_key.display()
    );
    assert!(
        path_is_under_host(&s1.mail_key, "surmount-1"),
        "surmount-1 mail key is not under its host dir: {}",
        s1.mail_key.display()
    );
    assert!(
        path_is_under_host(&s2.mail_key, "surmount-2"),
        "surmount-2 mail key is not under its host dir: {}",
        s2.mail_key.display()
    );
    let d1 = dkim_key_path("surmount-1", SELECTOR_S1_ED25519);
    let d2 = dkim_key_path("surmount-2", SELECTOR_S2_ED25519);
    assert_ne!(d1.private_key, d2.private_key);
    assert!(path_is_under_host(&d1.private_key, "surmount-1"));
    assert!(path_is_under_host(&d2.private_key, "surmount-2"));
    let b1 = export_public("surmount-1");
    let b2 = export_public("surmount-2");
    for material in b1.materials.iter().chain(b2.materials.iter()) {
        assert!(
            !contains_private_pem(material),
            "public bundle leaked a private key: {material}"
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
    ha.publish_dkim("surmount-1")
        .expect("publish surmount-1 DKIM");
    ha.publish_dkim("surmount-2")
        .expect("publish surmount-2 DKIM");
    let records = ha.read_current().expect("zone").records;
    for selector in [
        SELECTOR_S1_ED25519,
        SELECTOR_S1_RSA,
        SELECTOR_S2_ED25519,
        SELECTOR_S2_RSA,
    ] {
        assert!(
            records
                .iter()
                .any(|r| r.name == dkim_rr_name(selector) && r.record_type == "TXT"),
            "missing public DKIM TXT for {selector}: {records:?}"
        );
    }
}

#[test]
fn dns_update_is_idempotent() {
    let ha = HaDns::new();
    let spf = DnsRecord::new("@", "TXT", "v=spf1 a:mail.surmount.systems -all", 3600);
    let dkim = DnsRecord::new(
        dkim_rr_name(SELECTOR_S1_ED25519),
        "TXT",
        "v=DKIM1; k=ed25519; p=PUBLIC-surmount-1-ed25519-1",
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
}
