use hickory_proto::op::{Message, MessageType, Query};
use hickory_proto::rr::{Name, RData, RecordType};
use std::net::{SocketAddr, UdpSocket};
use std::time::Duration;
use surmount_ha_dns::hickory_auth::HickoryAuthZone;
use surmount_ha_dns::{
    ACME_CHALLENGE_HOST, DEFAULT_ZONE, HaDns, SELECTOR_S1_ED25519, SELECTOR_S2_ED25519,
    contains_private_pem, dkim_public_txt, dkim_rr_name,
};

#[test]
fn hickory_serves_acme_challenge_txt() {
    let cargo = include_str!("../Cargo.toml");
    assert!(
        cargo.contains("hickory-server"),
        "hickory-server must be a crate dependency"
    );
    let zone = HickoryAuthZone::new();
    zone.upsert_acme_challenge_txt("_acme-challenge.example.test", "token-test");
    let (addr, _h) = zone.serve_udp_loopback().expect("bind loopback");
    let qname = Name::from_ascii("_acme-challenge.example.test.").expect("name");
    let mut msg = Message::new();
    msg.set_id(7);
    msg.set_message_type(MessageType::Query);
    msg.set_recursion_desired(false);
    msg.add_query(Query::query(qname, RecordType::TXT));
    let bytes = msg.to_vec().expect("encode");
    let sock = UdpSocket::bind("127.0.0.1:0").expect("client bind");
    sock.set_read_timeout(Some(Duration::from_secs(2)))
        .expect("timeout");
    sock.send_to(&bytes, addr).expect("send");
    let mut buf = [0u8; 4096];
    let (n, _) = sock.recv_from(&mut buf).expect("recv dns answer");
    let resp = Message::from_vec(&buf[..n]).expect("parse");
    // Hickory 0.25 Debug of TXT is byte arrays, not utf8. Display of TXT is the
    // token. The dest contract is the UDP TXT value, not Message Debug.
    let txts: Vec<String> = resp
        .answers()
        .iter()
        .filter_map(|r| match r.data() {
            RData::TXT(txt) => Some(txt.to_string()),
            _ => None,
        })
        .collect();
    assert!(
        txts.iter().any(|t| t.contains("token-test")),
        "authoritative TXT missing: {resp:?} txts={txts:?}"
    );
    zone.stop();
}

fn query_txt(addr: SocketAddr, qname: &str) -> Vec<String> {
    let name = Name::from_ascii(qname).expect("name");
    let mut msg = Message::new();
    msg.set_id(11);
    msg.set_message_type(MessageType::Query);
    msg.set_recursion_desired(false);
    msg.add_query(Query::query(name, RecordType::TXT));
    let bytes = msg.to_vec().expect("encode");
    let sock = UdpSocket::bind("127.0.0.1:0").expect("client bind");
    sock.set_read_timeout(Some(Duration::from_secs(2)))
        .expect("timeout");
    sock.send_to(&bytes, addr).expect("send");
    let mut buf = [0u8; 4096];
    let (n, _) = sock.recv_from(&mut buf).expect("recv dns answer");
    let resp = Message::from_vec(&buf[..n]).expect("parse");
    // Hickory 0.25 Debug of TXT is byte arrays, not utf8. Display of TXT is the
    // token. The dest contract is the UDP TXT value, not Message Debug.
    resp.answers()
        .iter()
        .filter_map(|r| match r.data() {
            RData::TXT(txt) => Some(txt.to_string()),
            _ => None,
        })
        .collect()
}

#[test]
fn hickory_serves_dkim_txt() {
    let cargo = include_str!("../Cargo.toml");
    assert!(
        cargo.contains("hickory-server"),
        "hickory-server must be a crate dependency"
    );
    let s1_name = dkim_rr_name(SELECTOR_S1_ED25519);
    let s2_name = dkim_rr_name(SELECTOR_S2_ED25519);
    let s1_txt = dkim_public_txt(SELECTOR_S1_ED25519);
    let s2_txt = dkim_public_txt(SELECTOR_S2_ED25519);
    assert_ne!(
        s1_name, s2_name,
        "DKIM selector names must stay independent per host"
    );
    assert_ne!(
        s1_txt, s2_txt,
        "DKIM public TXT must stay independent per host"
    );
    assert!(
        !contains_private_pem(&s1_txt) && !contains_private_pem(&s2_txt),
        "Hickory DKIM upsert must not carry a private key"
    );
    let zone = HickoryAuthZone::new();
    zone.upsert_dkim_txt(&s1_name, &s1_txt);
    zone.upsert_dkim_txt(&s2_name, &s2_txt);
    let (addr, _h) = zone.serve_udp_loopback().expect("bind loopback");
    let s1_answers = query_txt(addr, &format!("{s1_name}."));
    let s2_answers = query_txt(addr, &format!("{s2_name}."));
    assert!(
        s1_answers.iter().any(|t| t.contains(&s1_txt)),
        "authoritative DKIM TXT missing for surmount-1: txts={s1_answers:?}"
    );
    assert!(
        s2_answers.iter().any(|t| t.contains(&s2_txt)),
        "authoritative DKIM TXT missing for surmount-2: txts={s2_answers:?}"
    );
    assert!(
        !s1_answers.iter().any(|t| t.contains(&s2_txt)),
        "surmount-1 DKIM TXT must not carry surmount-2 public material: txts={s1_answers:?}"
    );
    assert!(
        !s2_answers.iter().any(|t| t.contains(&s1_txt)),
        "surmount-2 DKIM TXT must not carry surmount-1 public material: txts={s2_answers:?}"
    );
    assert!(
        s1_answers.iter().all(|t| !contains_private_pem(t))
            && s2_answers.iter().all(|t| !contains_private_pem(t)),
        "Hickory DKIM TXT must not serve a private key"
    );
    zone.stop();
}

/// Dest contract: the surmount-ha-dns binary must keep serving UDP.
/// Bind-loopback-and-return-0 is a fail. Named tests are contracts.
#[test]
fn hickory_binary_must_serve_not_exit_zero() {
    let bin = env!("CARGO_BIN_EXE_surmount-ha-dns");
    let dir = std::env::temp_dir().join(format!(
        "surmount-ha-dns-serve-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("time")
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let sock = dir.join("control.sock");
    let probe = UdpSocket::bind("127.0.0.1:0").expect("probe bind");
    let bind = probe.local_addr().expect("probe addr");
    drop(probe);
    let mut child = std::process::Command::new(bin)
        .arg("--control-sock")
        .arg(&sock)
        .arg("--udp-bind")
        .arg(bind.to_string())
        .stderr(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("spawn surmount-ha-dns");
    std::thread::sleep(Duration::from_millis(1000));
    match child.try_wait() {
        Ok(Some(status)) => {
            let mut err = String::new();
            if let Some(mut stderr) = child.stderr.take() {
                let _ = std::io::Read::read_to_string(&mut stderr, &mut err);
            }
            let _ = std::fs::remove_dir_all(&dir);
            panic!(
                "surmount-ha-dns exited {status} without serving UDP (bind-loopback-and-exit-0 is a fail). stderr={err}"
            );
        }
        Ok(None) => {}
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_dir_all(&dir);
            panic!("try_wait: {e}");
        }
    }
    let s1_name = format!("{}.{}.", dkim_rr_name(SELECTOR_S1_ED25519), DEFAULT_ZONE);
    let s2_name = format!("{}.{}.", dkim_rr_name(SELECTOR_S2_ED25519), DEFAULT_ZONE);
    let s1_txt = dkim_public_txt(SELECTOR_S1_ED25519);
    let s2_txt = dkim_public_txt(SELECTOR_S2_ED25519);
    let s1_answers = query_txt(bind, &s1_name);
    let s2_answers = query_txt(bind, &s2_name);
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        s1_answers.iter().any(|t| t.contains(&s1_txt)),
        "binary Hickory must serve surmount-1 DKIM TXT: txts={s1_answers:?}"
    );
    assert!(
        s2_answers.iter().any(|t| t.contains(&s2_txt)),
        "binary Hickory must serve surmount-2 DKIM TXT: txts={s2_answers:?}"
    );
    assert!(
        !s1_answers.iter().any(|t| t.contains(&s2_txt)),
        "surmount-1 DKIM TXT must not carry surmount-2 public material: txts={s1_answers:?}"
    );
    assert!(
        s1_answers.iter().all(|t| !contains_private_pem(t))
            && s2_answers.iter().all(|t| !contains_private_pem(t)),
        "binary Hickory must not serve a private key"
    );
}

#[test]
fn ha_dns_product_path_is_hickory_auth_zone() {
    let ha = HaDns::new();
    let _: &HickoryAuthZone = ha.zone();
    let src = include_str!("../src/orchestrator.rs");
    assert!(
        src.contains("switcher: HickoryAuthZone"),
        "HaDns must store HickoryAuthZone"
    );
    assert!(
        !src.contains("switcher: InMemorySwitcher"),
        "HaDns::new must not wrap InMemorySwitcher as the live switcher"
    );
}

#[test]
fn hickory_ha_dns_serves_acme_and_dkim_over_udp() {
    let ha = HaDns::new();
    ha.publish_dns01("surmount-1", "txt-s1")
        .expect("publish surmount-1 DNS-01");
    ha.publish_dns01("surmount-2", "txt-s2")
        .expect("publish surmount-2 DNS-01");
    ha.publish_dkim("surmount-1")
        .expect("publish surmount-1 DKIM");
    ha.publish_dkim("surmount-2")
        .expect("publish surmount-2 DKIM");
    let (addr, _h) = ha.zone().serve_udp_loopback().expect("serve");
    let acme = query_txt(addr, &format!("{ACME_CHALLENGE_HOST}.{DEFAULT_ZONE}."));
    assert!(
        acme.iter().any(|t| t.contains("txt-s1")),
        "Hickory must serve surmount-1 _acme-challenge TXT: {acme:?}"
    );
    assert!(
        acme.iter().any(|t| t.contains("txt-s2")),
        "Hickory must serve surmount-2 _acme-challenge TXT concurrently: {acme:?}"
    );
    let s1_name = format!("{}.{}.", dkim_rr_name(SELECTOR_S1_ED25519), DEFAULT_ZONE);
    let s2_name = format!("{}.{}.", dkim_rr_name(SELECTOR_S2_ED25519), DEFAULT_ZONE);
    let s1_txt = dkim_public_txt(SELECTOR_S1_ED25519);
    let s2_txt = dkim_public_txt(SELECTOR_S2_ED25519);
    let s1_answers = query_txt(addr, &s1_name);
    let s2_answers = query_txt(addr, &s2_name);
    assert!(
        s1_answers.iter().any(|t| t.contains(&s1_txt)),
        "Hickory must serve surmount-1 DKIM TXT: {s1_answers:?}"
    );
    assert!(
        s2_answers.iter().any(|t| t.contains(&s2_txt)),
        "Hickory must serve surmount-2 DKIM TXT: {s2_answers:?}"
    );
    assert!(
        !s1_answers.iter().any(|t| t.contains(&s2_txt)),
        "independent DKIM: surmount-1 TXT must not carry surmount-2: {s1_answers:?}"
    );
    ha.zone().stop();
}

#[test]
fn hickory_failover_udp_answers_after_surmount_2() {
    let ha = HaDns::new();
    assert_eq!(ha.dns_target(), surmount_ha_dns::NodeId::Surmount1);
    ha.publish_dkim("surmount-1")
        .expect("publish surmount-1 DKIM");
    let (addr, _h) = ha.zone().serve_udp_loopback().expect("serve");
    let s1_name = format!("{}.{}.", dkim_rr_name(SELECTOR_S1_ED25519), DEFAULT_ZONE);
    let s2_name = format!("{}.{}.", dkim_rr_name(SELECTOR_S2_ED25519), DEFAULT_ZONE);
    let s1_txt = dkim_public_txt(SELECTOR_S1_ED25519);
    let s2_txt = dkim_public_txt(SELECTOR_S2_ED25519);
    let before = query_txt(addr, &s1_name);
    assert!(
        before.iter().any(|t| t.contains(&s1_txt)),
        "before failover Hickory must serve surmount-1 DKIM: {before:?}"
    );
    ha.failover().expect("failover to surmount-2");
    assert_eq!(ha.dns_target(), surmount_ha_dns::NodeId::Surmount2);
    let after_s1 = query_txt(addr, &s1_name);
    let after_s2 = query_txt(addr, &s2_name);
    assert!(
        after_s1.iter().any(|t| t.contains(&s1_txt)),
        "failover must keep surmount-1 public DKIM: {after_s1:?}"
    );
    assert!(
        after_s2.iter().any(|t| t.contains(&s2_txt)),
        "after failover Hickory must serve surmount-2 DKIM: {after_s2:?}"
    );
    assert_ne!(s1_txt, s2_txt);
    ha.zone().stop();
}
