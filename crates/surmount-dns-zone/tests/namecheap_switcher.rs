//! Dest contract: NamecheapDnsSwitcher getHosts then setHosts against a local
//! Namecheap XML listener. Never live api.namecheap.com. Never NamecheapFakeHttpSwitcher.
//! Dummy ClientIp 127.0.0.1 is a test fixture. Product ClientIp is laptop egress, not the VPS.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use surmount_dns_zone::NamecheapDnsSwitcher;
use surmount_dns_zone::ha::{
    DnsRecord, DnsSwitcher, DnsUpdate, Epoch, FenceToken, NodeId, SlotColor, dkim_public_records,
    looks_like_private_key_material,
};

const API_USER: &str = "surmount-test-apiuser";
const API_KEY: &str = "surmount-test-apikey-not-real-switcher-001";
/// Test fixture only. Product ClientIp is laptop egress, not the VPS.
const CLIENT_IP: &str = "127.0.0.1";
const SLD: &str = "example";
const TLD: &str = "test";
const ZONE: &str = "example.test";

struct FakeNc {
    records: Vec<(String, String, String, String, String)>,
    email_type: String,
    commands: Vec<String>,
    client_ips: Vec<String>,
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn url_decode(s: &str) -> String {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < b.len() => {
                let hex = &s[i + 1..i + 3];
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_query(q: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for part in q.split('&') {
        if part.is_empty() {
            continue;
        }
        let mut kv = part.splitn(2, '=');
        let k = url_decode(kv.next().unwrap_or(""));
        let v = url_decode(kv.next().unwrap_or(""));
        m.insert(k, v);
    }
    m
}

fn read_http_request(stream: &mut std::net::TcpStream) -> String {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    loop {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
                if buf.len() > 1_000_000 {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

fn spawn_namecheap_xml_http(state: Arc<Mutex<FakeNc>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let req = read_http_request(&mut stream);
            let first = req.lines().next().unwrap_or("");
            let path = first.split_whitespace().nth(1).unwrap_or("/");
            let q = path.split_once('?').map(|x| x.1).unwrap_or("");
            let params = parse_query(q);
            let body = {
                let mut g = state.lock().unwrap();
                if let Some(ip) = params.get("ClientIp") {
                    g.client_ips.push(ip.clone());
                }
                let cmd = params.get("Command").cloned().unwrap_or_default();
                g.commands.push(cmd.clone());
                if cmd == "namecheap.domains.dns.setHosts" {
                    let mut recs = Vec::new();
                    for i in 1..64 {
                        let name = params.get(&format!("HostName{i}")).cloned();
                        let Some(name) = name else { break };
                        recs.push((
                            name,
                            params
                                .get(&format!("RecordType{i}"))
                                .cloned()
                                .unwrap_or_default(),
                            params
                                .get(&format!("Address{i}"))
                                .cloned()
                                .unwrap_or_default(),
                            params
                                .get(&format!("MXPref{i}"))
                                .cloned()
                                .unwrap_or_else(|| "10".into()),
                            params
                                .get(&format!("TTL{i}"))
                                .cloned()
                                .unwrap_or_else(|| "1800".into()),
                        ));
                    }
                    if let Some(et) = params.get("EmailType") {
                        g.email_type = et.clone();
                    }
                    g.records = recs;
                    r#"<?xml version="1.0"?><ApiResponse Status="OK"><DomainDNSSetHostsResult IsSuccess="true" /></ApiResponse>"#.to_string()
                } else if cmd == "namecheap.domains.dns.getHosts" {
                    let mut xml = String::from(
                        r#"<?xml version="1.0"?><ApiResponse Status="OK"><CommandResponse><DomainDNSGetHostsResult EmailType=""#,
                    );
                    xml.push_str(&xml_escape(&g.email_type));
                    xml.push_str(r#"">"#);
                    for (n, t, a, mx, ttl) in &g.records {
                        xml.push_str(&format!(
                            r#"<host Name="{}" Type="{}" Address="{}" MXPref="{}" TTL="{}" />"#,
                            xml_escape(n),
                            xml_escape(t),
                            xml_escape(a),
                            xml_escape(mx),
                            xml_escape(ttl)
                        ));
                    }
                    xml.push_str("</DomainDNSGetHostsResult></CommandResponse></ApiResponse>");
                    xml
                } else {
                    r#"<?xml version="1.0"?><ApiResponse Status="ERROR"><Errors><Error Number="1">unknown Command</Error></Errors></ApiResponse>"#.to_string()
                }
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });
    format!("http://{addr}/xml.response")
}

fn test_fence(epoch: u64, writer: NodeId) -> FenceToken {
    FenceToken {
        epoch: Epoch(epoch),
        writer,
        slot: SlotColor::Blue,
        lease_id: "dns-zone-namecheap-switcher-test".into(),
    }
}

/// Adapter getHosts then setHosts for an `_acme-challenge` TXT on a local XML listener.
#[test]
fn namecheap_switcher_gethosts_then_sethosts() {
    let ha_src = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/ha.rs"));
    assert!(
        !ha_src.contains("NamecheapFakeHttpSwitcher"),
        "NamecheapFakeHttpSwitcher must not remain on the product HA path in ha.rs"
    );
    assert!(
        !ha_src.contains("impl DnsSwitcher for NamecheapFakeHttp"),
        "NamecheapFakeHttpSwitcher must not implement DnsSwitcher"
    );
    let adapter_src = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/namecheap_switcher.rs"
    ));
    assert!(
        adapter_src.contains("ClientIp is who calls the API (laptop egress), not the VPS."),
        "product ClientIp must stay laptop egress, not the VPS"
    );
    let product = std::any::type_name::<NamecheapDnsSwitcher>();
    assert!(
        product.contains("NamecheapDnsSwitcher"),
        "product type must be NamecheapDnsSwitcher, got {product}"
    );
    assert!(
        !product.contains("FakeHttp"),
        "product type must not be NamecheapFakeHttpSwitcher: {product}"
    );
    assert!(
        !product.contains("InMemorySwitcher"),
        "product type must not be InMemorySwitcher: {product}"
    );

    let state = Arc::new(Mutex::new(FakeNc {
        records: vec![
            (
                "@".into(),
                "A".into(),
                "203.0.113.10".into(),
                "10".into(),
                "1800".into(),
            ),
            (
                "mail".into(),
                "A".into(),
                "203.0.113.11".into(),
                "10".into(),
                "1800".into(),
            ),
        ],
        email_type: "MX".into(),
        commands: Vec::new(),
        client_ips: Vec::new(),
    }));
    let base = spawn_namecheap_xml_http(state.clone());
    assert!(
        base.starts_with("http://127.0.0.1:"),
        "tests must use a local XML listener, got {base}"
    );
    assert!(
        !base.contains("api.namecheap.com"),
        "tests must never call live api.namecheap.com, got {base}"
    );
    let switcher = NamecheapDnsSwitcher::new(base, API_USER, API_KEY, CLIENT_IP, SLD, TLD);
    let dump = format!("{switcher:?}");
    assert!(!dump.contains(API_KEY), "Debug must not log ApiKey");
    assert!(dump.contains("redacted"));

    let host_a = DnsRecord::new(
        "_acme-challenge.surmount-1",
        "TXT",
        "synthetic-dns01-public-txt-host-a",
        60,
    );
    let host_b = DnsRecord::new(
        "_acme-challenge.surmount-2",
        "TXT",
        "synthetic-dns01-public-txt-host-b",
        60,
    );

    let as_trait: &dyn DnsSwitcher = &switcher;
    let first = as_trait
        .apply(&DnsUpdate {
            zone: ZONE.into(),
            fence: test_fence(1, NodeId::Surmount1),
            records: vec![host_a.clone()],
        })
        .expect("host A public TXT apply");
    assert!(first.applied);

    {
        let g = state.lock().unwrap();
        assert_eq!(
            g.commands,
            [
                "namecheap.domains.dns.getHosts",
                "namecheap.domains.dns.setHosts",
            ],
            "HTTP Command names must be getHosts then setHosts: {:?}",
            g.commands
        );
        assert_eq!(g.client_ips, [CLIENT_IP, CLIENT_IP]);
        assert_eq!(g.email_type, "MX");
        assert!(
            g.records
                .iter()
                .any(|(n, t, a, _, _)| n == "_acme-challenge.surmount-1"
                    && t == "TXT"
                    && a == "synthetic-dns01-public-txt-host-a"),
            "setHosts must publish host A public TXT: {:?}",
            g.records
        );
        assert!(
            g.records.iter().any(|(n, t, _, _, _)| n == "@" && t == "A"),
            "setHosts must re-apply other getHosts records: {:?}",
            g.records
        );
        assert!(
            g.records
                .iter()
                .any(|(n, t, _, _, _)| n == "mail" && t == "A"),
            "unrelated mail A must stay: {:?}",
            g.records
        );
        for (_n, _t, a, _mx, _ttl) in &g.records {
            assert!(
                !looks_like_private_key_material(a),
                "setHosts Address must be public TXT only"
            );
            assert!(!a.to_ascii_lowercase().contains("begin private"));
        }
        assert!(!g.records.iter().any(|(_, _, a, _, _)| a.contains(API_KEY)));
    }

    as_trait
        .apply(&DnsUpdate {
            zone: ZONE.into(),
            fence: test_fence(2, NodeId::Surmount2),
            records: vec![host_b.clone()],
        })
        .expect("host B public TXT apply");
    {
        let g = state.lock().unwrap();
        assert_eq!(
            g.commands,
            [
                "namecheap.domains.dns.getHosts",
                "namecheap.domains.dns.setHosts",
                "namecheap.domains.dns.getHosts",
                "namecheap.domains.dns.setHosts",
            ]
        );
        assert!(
            g.records
                .iter()
                .any(|(n, t, a, _, _)| n == "_acme-challenge.surmount-1"
                    && t == "TXT"
                    && a == "synthetic-dns01-public-txt-host-a"),
            "host B must not drop host A TXT: {:?}",
            g.records
        );
        assert!(
            g.records
                .iter()
                .any(|(n, t, a, _, _)| n == "_acme-challenge.surmount-2"
                    && t == "TXT"
                    && a == "synthetic-dns01-public-txt-host-b"),
            "setHosts must publish host B public TXT: {:?}",
            g.records
        );
        for (_n, _t, a, _mx, _ttl) in &g.records {
            assert!(!looks_like_private_key_material(a));
        }
    }

    let before_refuse = state.lock().unwrap().commands.len();
    let err = as_trait
        .apply(&DnsUpdate {
            zone: ZONE.into(),
            fence: test_fence(3, NodeId::Surmount1),
            records: vec![DnsRecord::new(
                "_acme-challenge.evil",
                "TXT",
                concat!(
                    "-----BEGIN ",
                    "PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----"
                ),
                60,
            )],
        })
        .expect_err("private key material must be refused");
    assert!(err.message.contains("private key"));
    assert_eq!(
        state.lock().unwrap().commands.len(),
        before_refuse,
        "refused private key must not call setHosts"
    );

    let dkim1 = dkim_public_records(
        "surmount-1",
        "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
        "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEA-public-only",
    )
    .expect("dkim s1 public");
    let dkim2 = dkim_public_records(
        "surmount-2",
        "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB=",
        "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEA-public-s2",
    )
    .expect("dkim s2 public");
    assert_eq!(dkim1.len(), 2);
    assert_eq!(dkim2.len(), 2);
    assert_ne!(dkim1[0].name, dkim2[0].name);
    assert_ne!(dkim1[0].value, dkim2[0].value);
    assert_eq!(dkim1[0].name, "surmount-1-ed25519-1._domainkey");
    assert_eq!(dkim2[0].name, "surmount-2-ed25519-1._domainkey");
    as_trait
        .apply(&DnsUpdate {
            zone: ZONE.into(),
            fence: test_fence(4, NodeId::Surmount1),
            records: dkim1.clone(),
        })
        .expect("host A public DKIM TXT apply");
    as_trait
        .apply(&DnsUpdate {
            zone: ZONE.into(),
            fence: test_fence(5, NodeId::Surmount2),
            records: dkim2.clone(),
        })
        .expect("host B public DKIM TXT apply");
    {
        let g = state.lock().unwrap();
        assert!(
            g.records
                .iter()
                .any(|(n, t, a, _, _)| n == "surmount-1-ed25519-1._domainkey"
                    && t == "TXT"
                    && a.contains("k=ed25519")),
            "setHosts must publish host A public DKIM TXT: {:?}",
            g.records
        );
        assert!(
            g.records
                .iter()
                .any(|(n, t, a, _, _)| n == "surmount-2-ed25519-1._domainkey"
                    && t == "TXT"
                    && a.contains("k=ed25519")),
            "setHosts must publish host B public DKIM TXT: {:?}",
            g.records
        );
        assert!(
            g.records
                .iter()
                .any(|(n, t, a, _, _)| n == "surmount-1-rsa-1._domainkey"
                    && t == "TXT"
                    && a.contains("k=rsa")),
            "setHosts must publish host A public RSA DKIM TXT: {:?}",
            g.records
        );
        assert!(
            g.records
                .iter()
                .any(|(n, t, a, _, _)| n == "surmount-2-rsa-1._domainkey"
                    && t == "TXT"
                    && a.contains("k=rsa")),
            "setHosts must publish host B public RSA DKIM TXT: {:?}",
            g.records
        );
        assert!(
            g.records
                .iter()
                .any(|(n, t, a, _, _)| n == "_acme-challenge.surmount-1"
                    && t == "TXT"
                    && a == "synthetic-dns01-public-txt-host-a"),
            "DKIM apply must not drop host A ACME TXT: {:?}",
            g.records
        );
        for (_n, _t, a, _mx, _ttl) in &g.records {
            assert!(
                !looks_like_private_key_material(a),
                "setHosts Address must stay public TXT only"
            );
        }
    }
}
