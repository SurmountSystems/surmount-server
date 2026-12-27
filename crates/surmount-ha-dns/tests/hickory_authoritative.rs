use hickory_proto::op::{Message, MessageType, Query};
use hickory_proto::rr::{Name, RData, RecordType};
use std::net::{SocketAddr, UdpSocket};
use std::time::Duration;
use surmount_ha_dns::hickory_auth::HickoryAuthZone;
use surmount_ha_dns::{
    SELECTOR_S1_ED25519, SELECTOR_S2_ED25519, contains_private_pem, dkim_public_txt, dkim_rr_name,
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
