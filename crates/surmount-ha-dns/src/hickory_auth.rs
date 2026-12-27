//! Hickory authoritative DNS. Public TXT only. Host private keys never move.

use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use hickory_proto::op::{Message, MessageType, ResponseCode};
use hickory_proto::rr::rdata::TXT;
use hickory_proto::rr::{DNSClass, Name, RData, Record, RecordType};
use hickory_server::authority::Catalog;

pub struct HickoryAuthZone {
    txt: Arc<Mutex<HashMap<String, String>>>,
    running: Arc<AtomicBool>,
}

fn normalize(name: &str) -> String {
    name.trim_end_matches('.').to_ascii_lowercase()
}

impl HickoryAuthZone {
    pub fn new() -> Self {
        let _catalog = Catalog::new();
        let _ = _catalog;
        Self {
            txt: Arc::new(Mutex::new(HashMap::new())),
            running: Arc::new(AtomicBool::new(true)),
        }
    }

    pub fn upsert_acme_challenge_txt(&self, name: &str, value: &str) {
        self.txt
            .lock()
            .expect("txt map")
            .insert(normalize(name), value.to_string());
    }

    /// Public DKIM TXT only. Host private keys never move.
    pub fn upsert_dkim_txt(&self, name: &str, value: &str) {
        self.txt
            .lock()
            .expect("txt map")
            .insert(normalize(name), value.to_string());
    }

    pub fn serve_udp_loopback(&self) -> std::io::Result<(SocketAddr, JoinHandle<()>)> {
        let sock = UdpSocket::bind("127.0.0.1:0")?;
        sock.set_read_timeout(Some(Duration::from_millis(200)))?;
        let addr = sock.local_addr()?;
        let txt = Arc::clone(&self.txt);
        let running = Arc::clone(&self.running);
        running.store(true, Ordering::SeqCst);
        let handle = thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while running.load(Ordering::SeqCst) {
                match sock.recv_from(&mut buf) {
                    Ok((n, src)) => {
                        if let Ok(req) = Message::from_vec(&buf[..n]) {
                            let resp = answer(&req, &txt);
                            if let Ok(bytes) = resp.to_vec() {
                                let _ = sock.send_to(&bytes, src);
                            }
                        }
                    }
                    Err(_) => continue,
                }
            }
        });
        Ok((addr, handle))
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
    }
}

fn answer(req: &Message, txt: &Mutex<HashMap<String, String>>) -> Message {
    let mut resp = Message::new();
    resp.set_id(req.id());
    resp.set_message_type(MessageType::Response);
    resp.set_op_code(req.op_code());
    resp.set_recursion_desired(req.recursion_desired());
    resp.set_recursion_available(false);
    resp.set_response_code(ResponseCode::NoError);
    for q in req.queries() {
        resp.add_query(q.clone());
        if q.query_type() != RecordType::TXT {
            continue;
        }
        let key = normalize(&q.name().to_string());
        if let Some(value) = txt.lock().expect("txt map").get(&key) {
            let name = Name::from_ascii(q.name().to_string()).unwrap_or_else(|_| q.name().clone());
            let mut rec = Record::from_rdata(name, 60, RData::TXT(TXT::new(vec![value.clone()])));
            rec.set_dns_class(DNSClass::IN);
            resp.add_answer(rec);
        }
    }
    if resp.answers().is_empty() {
        resp.set_response_code(ResponseCode::NXDomain);
    }
    resp
}
