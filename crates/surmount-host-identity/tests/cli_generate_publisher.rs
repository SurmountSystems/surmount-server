//! Dest contract: CLI generate must publish DNS-01 through HickoryAuthZone
//! and/or NamecheapDnsSwitcher. Fails while generate can only construct
//! InMemoryDns01Zone. Never live api.namecheap.com. Never Let's Encrypt
//! production. Never public :53. mock:// in-process ACME only.

use surmount_ha_dns::{DnsSwitcher, HickoryAuthZone};
use surmount_host_identity::acme_issue::InstantAcmeDns01Issuer;
use surmount_host_identity::dns01::{Dns01TxtPublisher, acme_challenge_name};
use surmount_host_identity::hickory_dns01::{HickoryDns01Publisher, cli_generate_publisher};
use surmount_host_identity::types::Dns01TxtRecord;
use surmount_host_identity::{
    NodeId, issue_host_tls_dns01, issued_pem_is_mock_directory_leaf, signing_selectors,
};

fn cli_generate_arm(src: &str) -> &str {
    let start = src
        .find("Commands::Generate")
        .expect("CLI Generate arm must exist");
    let rest = &src[start..];
    let end = rest.find("Commands::ExportPublic").unwrap_or(rest.len());
    &rest[..end]
}

/// Dest contract: leftover CLI generate that only constructs InMemoryDns01Zone
/// must fail. Passes when generate is wired to HickoryAuthZone and/or
/// NamecheapDnsSwitcher (local XML, not live API).
#[test]
fn cli_generate_wires_hickory_or_namecheap_dns01_publisher() {
    let main_src = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/main.rs"));
    let generate_arm = cli_generate_arm(main_src);
    assert!(
        !generate_arm.contains("let mut publisher = InMemoryDns01Zone::new();"),
        "CLI generate must not only publish via InMemoryDns01Zone"
    );
    assert!(
        generate_arm.contains("HickoryAuthZone")
            || generate_arm.contains("HickoryDns01Publisher")
            || generate_arm.contains("cli_generate_publisher")
            || generate_arm.contains("NamecheapDnsSwitcher"),
        "CLI generate must wire HickoryAuthZone and/or NamecheapDnsSwitcher"
    );
    assert!(
        !generate_arm.contains("api.namecheap.com"),
        "CLI generate must not hardcode live api.namecheap.com"
    );
    assert!(
        !generate_arm.contains("acme-v02.api.letsencrypt.org"),
        "CLI generate dest path must not sample Let's Encrypt production"
    );
    assert!(
        !generate_arm.contains("0.0.0.0:53") && !generate_arm.contains("[::]:53"),
        "CLI generate must not bind public :53"
    );

    let publisher_src = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/hickory_dns01.rs"));
    assert!(
        publisher_src.contains("HickoryAuthZone"),
        "CLI generate publisher module must name HickoryAuthZone"
    );
    assert!(
        publisher_src.contains("HickoryAuthZone::new()"),
        "CLI generate publisher must construct HickoryAuthZone"
    );
    assert!(
        !publisher_src.contains("serve_udp"),
        "CLI generate Hickory adapter must not bind UDP"
    );
    assert!(
        !publisher_src.contains("api.namecheap.com"),
        "Hickory CLI publisher must not call live api.namecheap.com"
    );

    let mut publisher = cli_generate_publisher(NodeId::Surmount1);
    let zone_ty = std::any::type_name_of_val(publisher.zone());
    assert!(
        zone_ty.contains("HickoryAuthZone"),
        "cli_generate_publisher must wrap HickoryAuthZone, got {zone_ty}"
    );
    let _: &HickoryAuthZone = publisher.zone();
    let product = std::any::type_name::<HickoryDns01Publisher>();
    assert!(
        product.contains("HickoryDns01Publisher"),
        "product CLI publisher type must be HickoryDns01Publisher, got {product}"
    );

    let sel_a = signing_selectors(NodeId::Surmount1);
    let sel_b = signing_selectors(NodeId::Surmount2);
    assert_eq!(sel_a, ["surmount-1-ed25519-1", "surmount-1-rsa-1"]);
    assert_eq!(sel_b, ["surmount-2-ed25519-1", "surmount-2-rsa-1"]);
    assert_ne!(
        sel_a, sel_b,
        "independent per-host DKIM selectors law must hold"
    );

    let shared = acme_challenge_name("mail.surmount.systems");
    publisher
        .add_txt(&Dns01TxtRecord {
            name: shared.clone(),
            value: "value-from-surmount-1".into(),
            ttl: 60,
        })
        .expect("host A DNS-01 add");
    publisher
        .add_txt(&Dns01TxtRecord {
            name: shared.clone(),
            value: "value-from-surmount-2".into(),
            ttl: 60,
        })
        .expect("host B DNS-01 add");
    publisher
        .remove_txt_value(&shared, "value-from-surmount-1")
        .expect("host A DNS-01 remove by value");
    let state = publisher
        .zone()
        .read_current()
        .expect("HickoryAuthZone read_current");
    let values: Vec<&str> = state
        .records
        .iter()
        .filter(|r| r.name == shared && r.record_type == "TXT")
        .map(|r| r.value.as_str())
        .collect();
    assert!(
        values.contains(&"value-from-surmount-2"),
        "removing host A DNS-01 value must keep host B concurrent value, got {values:?}"
    );
    assert!(
        !values.contains(&"value-from-surmount-1"),
        "removed host A value must not remain, got {values:?}"
    );

    let issuer = InstantAcmeDns01Issuer::new("mock://in-process");
    let names = vec![
        "mail.surmount.systems".to_string(),
        "surmount-1.surmount.systems".to_string(),
    ];
    let issued = issue_host_tls_dns01(&issuer, &names, &mut publisher)
        .expect("issue_host_tls_dns01 through HickoryAuthZone, mock:// only");
    assert!(issued.used_instant_acme_dns01);
    assert!(
        issued_pem_is_mock_directory_leaf(&issued.cert_pem),
        "dest publisher test must mint the mock directory leaf, not Let's Encrypt production"
    );
    let after = publisher
        .zone()
        .read_current()
        .expect("HickoryAuthZone after mock issue");
    assert!(
        after
            .records
            .iter()
            .any(|r| r.name.starts_with("_acme-challenge.") && r.record_type == "TXT"),
        "HickoryAuthZone must hold published _acme-challenge TXT"
    );
}
