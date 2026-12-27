//! Restricted mTLS ingest: `POST /v1/probes`.
//!
//! Tests bind `127.0.0.1` with `skip_certs_for_tests` so dest cargo does not
//! need live certificates. Duplicate `sample_id` is 409. Observer identity
//! comes from the JSON body (and mTLS peer when certs are on).

use std::fs::File;
use std::io::{self, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::{Arc, Mutex, Once};

use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::server::WebPkiClientVerifier;
use rustls::{RootCertStore, ServerConfig, ServerConnection, StreamOwned};
use serde::Deserialize;

use crate::config::INGEST_PATH;
use crate::store::{Epoch, NodeId, ProbeSample, RecordOutcome, SampleStore, SlotColor, StoreError};

/// HTTP status + reason returned to the probe peer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HttpStatus {
    pub code: u16,
    pub reason: &'static str,
}

impl HttpStatus {
    pub const NO_CONTENT: Self = Self {
        code: 204,
        reason: "No Content",
    };
    pub const BAD_REQUEST: Self = Self {
        code: 400,
        reason: "Bad Request",
    };
    pub const UNAUTHORIZED: Self = Self {
        code: 401,
        reason: "Unauthorized",
    };
    pub const NOT_FOUND: Self = Self {
        code: 404,
        reason: "Not Found",
    };
    pub const CONFLICT: Self = Self {
        code: 409,
        reason: "Conflict",
    };
    pub const PAYLOAD: Self = Self {
        code: 413,
        reason: "Payload Too Large",
    };
}

/// Ingest listener. `skip_certs_for_tests` serves plain HTTP on 127.0.0.1.
pub struct IngestServer {
    pub path: String,
    pub mtls: bool,
    pub skip_certs_for_tests: bool,
    store: Arc<Mutex<SampleStore>>,
    tls: Option<Arc<ServerConfig>>,
}

impl IngestServer {
    pub fn new(path: String, mtls: bool, store: Arc<Mutex<SampleStore>>) -> Self {
        Self {
            path,
            mtls,
            skip_certs_for_tests: false,
            store,
            tls: None,
        }
    }

    /// Bind 127.0.0.1 without rustls (dest tests).
    pub fn bind_plain_for_tests(
        addr: &str,
        store: Arc<Mutex<SampleStore>>,
    ) -> io::Result<(Self, TcpListener)> {
        let listener = TcpListener::bind(addr)?;
        let mut server = Self::new(INGEST_PATH.to_string(), true, store);
        server.skip_certs_for_tests = true;
        Ok((server, listener))
    }

    pub fn load_mtls(
        &mut self,
        cert_path: &Path,
        key_path: &Path,
        client_ca_path: &Path,
    ) -> Result<(), String> {
        self.tls = Some(load_mtls_server_config(
            cert_path,
            key_path,
            client_ca_path,
        )?);
        Ok(())
    }

    pub fn handle_plain(&self, stream: &mut TcpStream) -> io::Result<HttpStatus> {
        stream.set_read_timeout(Some(std::time::Duration::from_secs(2)))?;
        stream.set_write_timeout(Some(std::time::Duration::from_secs(2)))?;
        let request = read_http_request(stream)?;
        let mtls_ok = self.skip_certs_for_tests || !self.mtls;
        let status = {
            let mut store = self
                .store
                .lock()
                .map_err(|_| io::Error::other("ingest store lock"))?;
            handle_http_request(&request, &mut store, &self.path, mtls_ok)
        };
        write_http_status(stream, status)?;
        Ok(status)
    }

    pub fn handle_mtls(&self, stream: TcpStream) -> io::Result<HttpStatus> {
        let Some(tls) = &self.tls else {
            return Err(io::Error::other("ingest mTLS config missing"));
        };
        let conn =
            ServerConnection::new(Arc::clone(tls)).map_err(|e| io::Error::other(e.to_string()))?;
        let mut tls_stream = StreamOwned::new(conn, stream);
        let request = read_http_request(&mut tls_stream)?;
        let peer_ok = tls_stream
            .conn
            .peer_certificates()
            .map(|c| !c.is_empty())
            .unwrap_or(false);
        let status = {
            let mut store = self
                .store
                .lock()
                .map_err(|_| io::Error::other("ingest store lock"))?;
            handle_http_request(&request, &mut store, &self.path, peer_ok)
        };
        write_http_status(&mut tls_stream, status)?;
        Ok(status)
    }

    /// Accept one connection on a plain listener (dest tests).
    pub fn accept_one_plain(&self, listener: &TcpListener) -> io::Result<HttpStatus> {
        listener.set_nonblocking(false)?;
        let (mut stream, _) = listener.accept()?;
        self.handle_plain(&mut stream)
    }
}

#[derive(Deserialize)]
struct IngestBody {
    sample_id: String,
    observer: String,
    node: String,
    service: String,
    path: String,
    observed_at: i64,
    ok: bool,
    #[serde(default)]
    latency_ms: u32,
    epoch: u64,
    slot: String,
    #[serde(default)]
    detail: Option<String>,
}

/// Parse one HTTP request and record the sample. `mtls_peer_ok` is true when
/// the test hook skips certs or a client certificate was presented.
pub fn handle_http_request(
    request: &[u8],
    store: &mut SampleStore,
    expected_path: &str,
    mtls_peer_ok: bool,
) -> HttpStatus {
    if request.len() > 1_048_576 {
        return HttpStatus::PAYLOAD;
    }
    let header_end = match request.windows(4).position(|w| w == b"\r\n\r\n") {
        Some(i) => i + 4,
        None => return HttpStatus::BAD_REQUEST,
    };
    let headers = match std::str::from_utf8(&request[..header_end]) {
        Ok(h) => h,
        Err(_) => return HttpStatus::BAD_REQUEST,
    };
    let mut lines = headers.split("\r\n");
    let request_line = match lines.next() {
        Some(l) => l,
        None => return HttpStatus::BAD_REQUEST,
    };
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");
    if path != expected_path {
        return HttpStatus::NOT_FOUND;
    }
    if method != "POST" {
        return HttpStatus::NOT_FOUND;
    }
    if !mtls_peer_ok {
        return HttpStatus::UNAUTHORIZED;
    }
    let body = &request[header_end..];
    let parsed: IngestBody = match serde_json::from_slice(body) {
        Ok(p) => p,
        Err(_) => return HttpStatus::BAD_REQUEST,
    };
    if parsed.observer.is_empty() || parsed.sample_id.is_empty() {
        return HttpStatus::BAD_REQUEST;
    }
    let Some(node) = NodeId::from_str(&parsed.node) else {
        return HttpStatus::BAD_REQUEST;
    };
    let Some(slot) = SlotColor::from_str(&parsed.slot) else {
        return HttpStatus::BAD_REQUEST;
    };
    let sample = ProbeSample {
        sample_id: parsed.sample_id,
        observer: parsed.observer,
        node,
        service: parsed.service,
        path: parsed.path,
        observed_at: parsed.observed_at,
        ok: parsed.ok,
        latency_ms: parsed.latency_ms,
        epoch: Some(Epoch(parsed.epoch)),
        slot: Some(slot),
        detail: parsed.detail,
    };
    match store.record(sample) {
        Ok(RecordOutcome::Duplicate) => HttpStatus::CONFLICT,
        Ok(RecordOutcome::Stored | RecordOutcome::Spooled) => HttpStatus::NO_CONTENT,
        Err(StoreError::MissingEpoch | StoreError::MissingSlot | StoreError::MissingSampleId) => {
            HttpStatus::BAD_REQUEST
        }
        Err(_) => HttpStatus::BAD_REQUEST,
    }
}

fn read_http_request<R: Read>(reader: &mut R) -> io::Result<Vec<u8>> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    let mut header_end = None;
    let mut content_length = 0usize;
    loop {
        let n = reader.read(&mut tmp)?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
        if buf.len() > 1_048_576 {
            return Err(io::Error::other("ingest request too large"));
        }
        if header_end.is_none() {
            if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = Some(i + 4);
                if let Ok(headers) = std::str::from_utf8(&buf[..i + 4]) {
                    for line in headers.split("\r\n") {
                        let lower = line.to_ascii_lowercase();
                        if let Some(v) = lower.strip_prefix("content-length:") {
                            content_length = v.trim().parse().unwrap_or(0);
                        }
                    }
                }
            }
        }
        if let Some(end) = header_end {
            if buf.len() >= end.saturating_add(content_length) {
                buf.truncate(end + content_length);
                break;
            }
        }
    }
    Ok(buf)
}

fn write_http_status<W: Write>(writer: &mut W, status: HttpStatus) -> io::Result<()> {
    write!(
        writer,
        "HTTP/1.1 {} {}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
        status.code, status.reason
    )?;
    writer.flush()
}

fn install_crypto() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    });
}

fn load_mtls_server_config(
    cert_path: &Path,
    key_path: &Path,
    client_ca_path: &Path,
) -> Result<Arc<ServerConfig>, String> {
    install_crypto();
    let certs = load_certs(cert_path)?;
    let key = load_key(key_path)?;
    let mut roots = RootCertStore::empty();
    for cert in load_certs(client_ca_path)? {
        roots
            .add(cert)
            .map_err(|e| format!("ingest client CA: {e}"))?;
    }
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let verifier = WebPkiClientVerifier::builder_with_provider(Arc::new(roots), provider.clone())
        .build()
        .map_err(|e| format!("ingest client verifier: {e}"))?;
    let config = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(|e| format!("ingest TLS 1.3: {e}"))?
        .with_client_cert_verifier(verifier)
        .with_single_cert(certs, key)
        .map_err(|e| format!("ingest server cert: {e}"))?;
    Ok(Arc::new(config))
}

fn load_certs(path: &Path) -> Result<Vec<CertificateDer<'static>>, String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut reader = BufReader::new(file);
    rustls_pemfile::certs(&mut reader)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn load_key(path: &Path) -> Result<PrivateKeyDer<'static>, String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut reader = BufReader::new(file);
    let key =
        rustls_pemfile::private_key(&mut reader).map_err(|e| format!("{}: {e}", path.display()))?;
    key.ok_or_else(|| format!("{}: no private key", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{PATH_DIRECT, SlotColor};
    use std::thread;

    fn sample_json(id: &str) -> String {
        format!(
            r#"{{"sample_id":"{id}","observer":"surmount-witness","node":"surmount-1","service":"smtp","path":"{PATH_DIRECT}","observed_at":1700000000,"ok":true,"latency_ms":4,"epoch":3,"slot":"blue"}}"#
        )
    }

    fn post(path: &str, body: &str) -> Vec<u8> {
        format!(
            "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .into_bytes()
    }

    #[test]
    fn post_v1_probes_stores_and_rejects_duplicate() {
        let mut store = SampleStore::memory();
        let req = post(INGEST_PATH, &sample_json("ingest-a"));
        assert_eq!(
            handle_http_request(&req, &mut store, INGEST_PATH, true),
            HttpStatus::NO_CONTENT
        );
        assert!(store.get("ingest-a").is_some());
        assert_eq!(
            handle_http_request(&req, &mut store, INGEST_PATH, true),
            HttpStatus::CONFLICT
        );
        assert_eq!(
            handle_http_request(&req, &mut store, INGEST_PATH, false),
            HttpStatus::UNAUTHORIZED
        );
        assert_eq!(
            handle_http_request(
                &post("/nope", &sample_json("x")),
                &mut store,
                INGEST_PATH,
                true
            ),
            HttpStatus::NOT_FOUND
        );
    }

    fn read_headers(stream: &mut TcpStream) -> String {
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(2)))
            .expect("client read timeout");
        let mut buf = Vec::new();
        let mut tmp = [0u8; 128];
        loop {
            match stream.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => {
                    buf.extend_from_slice(&tmp[..n]);
                    if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        String::from_utf8_lossy(&buf).into_owned()
    }

    #[test]
    fn bind_127_skips_real_certs() {
        let store = Arc::new(Mutex::new(SampleStore::memory()));
        let (server, listener) =
            IngestServer::bind_plain_for_tests("127.0.0.1:0", store.clone()).expect("bind ingest");
        let addr = listener.local_addr().expect("local addr");
        let handle = thread::spawn(move || server.accept_one_plain(&listener));
        let body = sample_json("ingest-bind");
        let mut client = TcpStream::connect(addr).expect("connect ingest");
        client
            .write_all(&post(INGEST_PATH, &body))
            .expect("write ingest");
        let _ = client.shutdown(std::net::Shutdown::Write);
        let response = read_headers(&mut client);
        assert!(
            response.contains("204"),
            "expected 204 from ingest bind, got {response}"
        );
        let status = handle.join().expect("join ingest").expect("accept");
        assert_eq!(status, HttpStatus::NO_CONTENT);
        let locked = store.lock().expect("store");
        let got = locked.get("ingest-bind").expect("stored bind sample");
        assert_eq!(got.slot, Some(SlotColor::Blue));
        assert_eq!(got.epoch, Some(Epoch(3)));
    }
}
