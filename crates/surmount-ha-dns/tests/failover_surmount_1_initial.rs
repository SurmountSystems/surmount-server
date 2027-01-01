//! Dest contract: surmount-1 is the initial DNS target; surmount-2 only after failover.

use surmount_ha_dns::{
    contains_private_pem, dkim_key_path, dkim_rr_name, path_is_under_host, selectors_for_host,
    HaDns, NodeId, FAILOVER_TTL, SELECTOR_S1_ED25519, SELECTOR_S2_ED25519,
};

fn apex_ns_values(ha: &HaDns) -> Vec<String> {
    ha.read_current()
        .expect("zone")
        .records
        .into_iter()
        .filter(|r| r.name == "@" && r.record_type == "NS")
        .map(|r| r.value)
        .collect()
}

fn apex_a_values(ha: &HaDns) -> Vec<String> {
    ha.read_current()
        .expect("zone")
        .records
        .into_iter()
        .filter(|r| r.name == "@" && r.record_type == "A")
        .map(|r| r.value)
        .collect()
}

#[test]
fn dns_target_is_surmount_1_until_failover() {
    let ha = HaDns::new();
    assert_eq!(
        ha.primary(),
        NodeId::Surmount1,
        "HaDns::new must have a primary, and that primary is surmount-1"
    );
    assert_eq!(
        ha.dns_target(),
        NodeId::Surmount1,
        "current DNS target after new is surmount-1, not both hosts"
    );

    let ns = apex_ns_values(&ha);
    assert_eq!(
        ns.len(),
        1,
        "both hosts must not be active NS from the start: {ns:?}"
    );
    assert!(
        ns[0].contains("surmount-1"),
        "initial NS must name surmount-1: {ns:?}"
    );
    assert!(
        !ns[0].contains("surmount-2"),
        "surmount-2 must not be the NS target until failover: {ns:?}"
    );

    let a = apex_a_values(&ha);
    assert_eq!(
        a.len(),
        1,
        "both hosts must not be active apex A from the start: {a:?}"
    );
    assert_eq!(
        a[0], "203.0.113.10",
        "initial apex A is surmount-1 TEST-NET-3"
    );
    let zone = ha.read_current().expect("zone");
    let apex_a = zone
        .records
        .iter()
        .find(|r| r.name == "@" && r.record_type == "A")
        .expect("apex A");
    assert_eq!(apex_a.ttl, FAILOVER_TTL);

    ha.publish_dkim("surmount-1")
        .expect("publish surmount-1 public DKIM before failover");
    let s1_dkim = ha
        .read_current()
        .expect("zone")
        .records
        .into_iter()
        .find(|r| r.name == dkim_rr_name(SELECTOR_S1_ED25519) && r.record_type == "TXT")
        .expect("surmount-1 DKIM TXT");
    assert!(
        s1_dkim.value.contains("surmount-1"),
        "surmount-1 public DKIM must stay host-local: {}",
        s1_dkim.value
    );

    let after = ha.failover().expect("failover to surmount-2");
    assert_eq!(
        ha.primary(),
        NodeId::Surmount1,
        "failover must not move the designated primary"
    );
    assert_eq!(
        ha.dns_target(),
        NodeId::Surmount2,
        "explicit failover() publishes surmount-2 as the DNS target"
    );
    assert_eq!(after.records, ha.read_current().expect("zone").records);

    let ns = apex_ns_values(&ha);
    assert_eq!(ns.len(), 1, "failover keeps a single NS target: {ns:?}");
    assert!(
        ns[0].contains("surmount-2"),
        "NS after failover must name surmount-2: {ns:?}"
    );
    assert!(
        !ns[0].contains("surmount-1"),
        "only public NS/A targets move; surmount-1 must not remain the NS target: {ns:?}"
    );

    let a = apex_a_values(&ha);
    assert_eq!(a.len(), 1, "failover keeps a single apex A: {a:?}");
    assert_eq!(
        a[0], "203.0.113.20",
        "apex A after failover is surmount-2 TEST-NET-3"
    );

    for record in &after.records {
        assert!(
            !contains_private_pem(&record.name) && !contains_private_pem(&record.value),
            "failover copies a private key into DNS: {record:?}"
        );
    }

    let s1_key = dkim_key_path("surmount-1", SELECTOR_S1_ED25519);
    let s2_key = dkim_key_path("surmount-2", SELECTOR_S2_ED25519);
    assert_ne!(
        s1_key.private_key, s2_key.private_key,
        "failover must not share a DKIM private key path"
    );
    assert!(
        path_is_under_host(&s1_key.private_key, "surmount-1"),
        "surmount-1 DKIM private path must stay on surmount-1"
    );
    assert!(
        path_is_under_host(&s2_key.private_key, "surmount-2"),
        "surmount-2 DKIM private path must stay on surmount-2"
    );

    let s2_name = dkim_rr_name(SELECTOR_S2_ED25519);
    let s2_dkim = after
        .records
        .iter()
        .find(|r| r.name == s2_name && r.record_type == "TXT")
        .expect("failover publishes surmount-2 public DKIM");
    assert!(
        s2_dkim.value.contains("surmount-2"),
        "surmount-2 selector must carry surmount-2 public material: {}",
        s2_dkim.value
    );
    assert!(
        !s2_dkim.value.contains("surmount-1"),
        "must not rewrite surmount-1 DKIM private or public material onto surmount-2: {}",
        s2_dkim.value
    );
    assert_ne!(
        s2_dkim.value, s1_dkim.value,
        "independent selectors: surmount-2 TXT must not be a copy of surmount-1"
    );
    assert_eq!(
        selectors_for_host("surmount-2")[0],
        SELECTOR_S2_ED25519,
        "failover must keep per-host selectors"
    );
}
