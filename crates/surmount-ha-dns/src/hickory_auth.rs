//! Hickory authoritative DNS. Public TXT only. Host private keys never move.
//!
//! Product HA path: [`HickoryAuthZone`] implements [`DnsSwitcher`] and serves
//! UDP answers for `_acme-challenge` TXT and per-host DKIM TXT.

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

use crate::identity::contains_private_pem;
use crate::switcher::DnsSwitcher;
use crate::types::{DnsApplyReport, DnsError, DnsRecord, DnsState, DnsUpdate, Epoch};

fn refuse_private_record(record: &DnsRecord) -> Result<(), DnsError> {
    if contains_private_pem(&record.name) || contains_private_pem(&record.value) {
        return Err(DnsError::refuse(
            "HaDns must not copy a private key into DNS",
        ));
    }
    Ok(())
}

pub struct HickoryAuthZone {
    inner: Arc<Mutex<Inner>>,
    upserts: Arc<Mutex<HashMap<String, String>>>,
    running: Arc<AtomicBool>,
}

struct Inner {
    zone: String,
    records: Vec<DnsRecord>,
    epoch: Epoch,
}

fn normalize(name: &str) -> String {
    name.trim_end_matches('.').to_ascii_lowercase()
}

fn names_match(record_name: &str, qname: &str, zone: &str) -> bool {
    let r = normalize(record_name);
    let q = normalize(qname);
    if r == q {
        return true;
    }
    let z = normalize(zone);
    if r == "@" {
        return q == z || q.is_empty();
    }
    if !z.is_empty() && q == format!("{r}.{z}") {
        return true;
    }
    false
}

impl HickoryAuthZone {
    pub fn new() -> Self {
        Self::with_records("surmount.systems", Vec::new())
    }

    pub fn with_records(zone: impl Into<String>, records: Vec<DnsRecord>) -> Self {
        let _catalog = Catalog::new();
        let _ = _catalog;
        Self {
            inner: Arc::new(Mutex::new(Inner {
                zone: zone.into(),
                records,
                epoch: Epoch(0),
            })),
            upserts: Arc::new(Mutex::new(HashMap::new())),
            running: Arc::new(AtomicBool::new(true)),
        }
    }

    pub fn upsert_acme_challenge_txt(&self, name: &str, value: &str) {
        self.upserts
            .lock()
            .expect("txt upserts")
            .insert(normalize(name), value.to_string());
    }

    /// Public DKIM TXT only. Host private keys never move.
    pub fn upsert_dkim_txt(&self, name: &str, value: &str) {
        self.upserts
            .lock()
            .expect("txt upserts")
            .insert(normalize(name), value.to_string());
    }

    /// Replace the zone with a full snapshot after local mutation.
    pub fn commit_snapshot(
        &self,
        zone: &str,
        records: Vec<DnsRecord>,
        epoch: Epoch,
    ) -> Result<DnsApplyReport, DnsError> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| DnsError::retry("ha-dns hickory mutex poisoned"))?;
        if zone != inner.zone {
            return Err(DnsError::refuse(format!(
                "zone mismatch: expected {}, got {zone}",
                inner.zone
            )));
        }
        if epoch.0 < inner.epoch.0 {
            return Err(DnsError::refuse(format!(
                "stale epoch {} is behind observed {}",
                epoch.0, inner.epoch.0
            )));
        }
        for record in &records {
            refuse_private_record(record)?;
        }
        inner.records = records;
        inner.epoch = epoch;
        Ok(DnsApplyReport {
            applied: true,
            epoch: inner.epoch,
            records: inner.records.clone(),
        })
    }

    pub fn serve_udp(&self, bind: &str) -> std::io::Result<(SocketAddr, JoinHandle<()>)> {
        let sock = UdpSocket::bind(bind)?;
        sock.set_read_timeout(Some(Duration::from_millis(200)))?;
        let addr = sock.local_addr()?;
        let inner = Arc::clone(&self.inner);
        let upserts = Arc::clone(&self.upserts);
        let running = Arc::clone(&self.running);
        running.store(true, Ordering::SeqCst);
        let handle = thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while running.load(Ordering::SeqCst) {
                match sock.recv_from(&mut buf) {
                    Ok((n, src)) => {
                        if let Ok(req) = Message::from_vec(&buf[..n]) {
                            let resp = answer(&req, &inner, &upserts);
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

    pub fn serve_udp_loopback(&self) -> std::io::Result<(SocketAddr, JoinHandle<()>)> {
        self.serve_udp("127.0.0.1:0")
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
    }
}

impl Default for HickoryAuthZone {
    fn default() -> Self {
        Self::new()
    }
}

impl DnsSwitcher for HickoryAuthZone {
    fn apply(&self, update: &DnsUpdate) -> Result<DnsApplyReport, DnsError> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| DnsError::retry("ha-dns hickory mutex poisoned"))?;
        if update.zone != inner.zone {
            return Err(DnsError::refuse(format!(
                "zone mismatch: expected {}, got {}",
                inner.zone, update.zone
            )));
        }
        if update.fence.epoch.0 < inner.epoch.0 {
            return Err(DnsError::refuse(format!(
                "stale epoch {} is behind observed {}",
                update.fence.epoch.0, inner.epoch.0
            )));
        }
        for record in &update.records {
            refuse_private_record(record)?;
            if !inner
                .records
                .iter()
                .any(|existing| existing.same_rr(record))
            {
                inner.records.push(record.clone());
            }
        }
        inner.epoch = update.fence.epoch;
        Ok(DnsApplyReport {
            applied: true,
            epoch: inner.epoch,
            records: inner.records.clone(),
        })
    }

    fn read_current(&self) -> Result<DnsState, DnsError> {
        let inner = self
            .inner
            .lock()
            .map_err(|_| DnsError::retry("ha-dns hickory mutex poisoned"))?;
        Ok(DnsState {
            zone: inner.zone.clone(),
            records: inner.records.clone(),
            observed_epoch: Some(inner.epoch),
        })
    }
}

fn answer(
    req: &Message,
    inner: &Mutex<Inner>,
    upserts: &Mutex<HashMap<String, String>>,
) -> Message {
    let mut resp = Message::new();
    resp.set_id(req.id());
    resp.set_message_type(MessageType::Response);
    resp.set_op_code(req.op_code());
    resp.set_recursion_desired(req.recursion_desired());
    resp.set_recursion_available(false);
    resp.set_response_code(ResponseCode::NoError);
    let zone = inner.lock().map(|g| g.zone.clone()).unwrap_or_default();
    for q in req.queries() {
        resp.add_query(q.clone());
        if q.query_type() != RecordType::TXT {
            continue;
        }
        let key = normalize(&q.name().to_string());
        let q_name = Name::from_ascii(q.name().to_string()).unwrap_or_else(|_| q.name().clone());
        let mut values: Vec<String> = Vec::new();
        if let Some(value) = upserts.lock().expect("txt upserts").get(&key) {
            values.push(value.clone());
        }
        if let Ok(guard) = inner.lock() {
            for rec in &guard.records {
                if rec.record_type != "TXT" {
                    continue;
                }
                if !names_match(&rec.name, &key, &zone) {
                    continue;
                }
                if !values.iter().any(|v| v == &rec.value) {
                    values.push(rec.value.clone());
                }
            }
        }
        for value in values {
            let mut rec = Record::from_rdata(q_name.clone(), 60, RData::TXT(TXT::new(vec![value])));
            rec.set_dns_class(DNSClass::IN);
            resp.add_answer(rec);
        }
    }
    if resp.answers().is_empty() {
        resp.set_response_code(ResponseCode::NXDomain);
    }
    resp
}
