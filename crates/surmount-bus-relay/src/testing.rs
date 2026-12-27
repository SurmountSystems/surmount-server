//! Test support for tests/*.rs: temporary state directories, event lines,
//! relay configs, an in-process relay, and a loopback-only mock webhook
//! receiver. Nothing here reads a host key or dials anything but 127.0.0.1.

use std::collections::VecDeque;
use std::env;
use std::fs;
use std::io::{self, Cursor, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::config::{RelayConfig, Route};
use crate::ingest::{self, IngestStatus};
use crate::relay::Relay;
use crate::signature::{KeyError, SigningKey};
use crate::time::format_utc_ts;

/// Key file contents the tests sign with. Not a host key.
pub const TEST_KEY_FILE: &[u8] = b"surmount-bus-relay-test-key\n";

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// A directory under the test temp dir, removed on drop.
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(tag: &str) -> io::Result<Self> {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!("sbr-{tag}-{}-{seq}", std::process::id()));
        fs::create_dir_all(&path)?;
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub fn test_key() -> Result<SigningKey, KeyError> {
    SigningKey::from_file_contents(TEST_KEY_FILE)
}

/// A schema v1 event line (compact JSON, no line ending).
pub fn event_line(
    session_id: &str,
    session_title: &str,
    turn_id: &str,
    event: &str,
    ts_unix: i64,
) -> String {
    serde_json::json!({
        "v": 1,
        "session_id": session_id,
        "session_title": session_title,
        "event": event,
        "state": "idle",
        "prev_state": "running",
        "turn_id": turn_id,
        "plan_path": null,
        "pending_approval": null,
        "ts": format_utc_ts(ts_unix),
        "dedupe_key": format!("{session_id}:{turn_id}:{event}"),
    })
    .to_string()
}

/// Fast-retry config for tests.
pub fn relay_config(
    state_dir: &Path,
    routes: Vec<Route>,
    fallback_url: Option<String>,
) -> RelayConfig {
    RelayConfig {
        routes,
        fallback_url,
        state_dir: state_dir.to_path_buf(),
        key_credential: "webhook-key".to_string(),
        ed25519_credential: None,
        datastore: None,
        postgres: None,
        max_retry_ms: 60_000,
        retry_base_ms: 50,
        retry_cap_ms: 200,
        max_parallel_deliveries: 4,
        request_timeout_ms: 5_000,
        dynamic_url_prefixes: vec!["http://127.0.0.1:".to_string(), "http://[::1]:".to_string()],
    }
}

pub fn title_route(title: &str, url: String) -> Route {
    Route {
        session_id: None,
        session_title: Some(title.to_string()),
        url,
    }
}

pub fn id_route(session_id: &str, url: String) -> Route {
    Route {
        session_id: Some(session_id.to_string()),
        session_title: None,
        url,
    }
}

/// Bind `socket`, resume pending records, then serve on a background task.
///
/// Returns only after resume, while `queue/` is still a directory. Tests that
/// then replace `queue/` with a file hit a live ingest socket and a failed
/// queue write (`err queue-io`), not a dropped listener (`err
/// relay-unavailable`).
pub async fn start_relay(
    config: RelayConfig,
    key: SigningKey,
    socket: &Path,
) -> io::Result<Arc<Relay>> {
    let listener = tokio::net::UnixListener::bind(socket)?;
    let admin_path = socket.with_file_name("admin.sock");
    let admin = tokio::net::UnixListener::bind(&admin_path)?;
    let relay = Relay::new(config, key)?;
    relay.resume_pending().await?;
    let admin_server = Arc::clone(&relay);
    tokio::spawn(async move {
        if let Err(e) = admin_server.serve_admin(admin).await {
            eprintln!("test relay admin stopped: {e}");
        }
    });
    let server = Arc::clone(&relay);
    tokio::spawn(async move {
        if let Err(e) = server.serve_forever(listener).await {
            eprintln!("test relay stopped: {e}");
        }
    });
    Ok(relay)
}

/// Run surmount-bus-ingest's loop on `input` against `socket`.
pub async fn ingest_lines(socket: &Path, input: String) -> io::Result<(Vec<String>, IngestStatus)> {
    let socket = socket.to_path_buf();
    tokio::task::spawn_blocking(move || -> io::Result<(Vec<String>, IngestStatus)> {
        let mut out = Vec::new();
        let status = ingest::run(Cursor::new(input.into_bytes()), &mut out, &socket)?;
        let text = String::from_utf8(out).map_err(io::Error::other)?;
        Ok((text.lines().map(str::to_string).collect(), status))
    })
    .await
    .map_err(io::Error::other)?
}

/// Poll `check` every 20 ms until it holds or `timeout` passes.
pub async fn wait_until<F: FnMut() -> bool>(timeout: Duration, mut check: F) -> bool {
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if check() {
            return true;
        }
        if tokio::time::Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedRequest {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl ReceivedRequest {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// HTTP/1.1 receiver on 127.0.0.1. Answers `scripted` statuses in order,
/// then `then` forever, and records every request before it answers.
pub struct MockReceiver {
    addr: SocketAddr,
    requests: Arc<Mutex<Vec<ReceivedRequest>>>,
}

impl MockReceiver {
    pub fn start(scripted: Vec<u16>, then: u16) -> io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        let requests = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&requests);
        let mut statuses: VecDeque<u16> = scripted.into();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else {
                    continue;
                };
                let Ok(request) = read_request(&mut stream) else {
                    continue;
                };
                let status = statuses.pop_front().unwrap_or(then);
                if let Ok(mut seen) = log.lock() {
                    seen.push(request);
                }
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} {}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
                    reason_phrase(status)
                );
                let _ = stream.flush();
            }
        });
        Ok(Self { addr, requests })
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.addr)
    }

    pub fn requests(&self) -> Vec<ReceivedRequest> {
        self.requests
            .lock()
            .map(|seen| seen.clone())
            .unwrap_or_default()
    }
}

fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        202 => "Accepted",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Status",
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn read_request(stream: &mut TcpStream) -> io::Result<ReceivedRequest> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut buffer = Vec::new();
    let mut chunk = [0_u8; 4_096];
    let head_end = loop {
        if let Some(position) = find(&buffer, b"\r\n\r\n") {
            break position;
        }
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "request head"));
        }
        buffer.extend_from_slice(&chunk[..read]);
    };
    let head = String::from_utf8_lossy(&buffer[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut request_line = lines.next().unwrap_or_default().split(' ');
    let method = request_line.next().unwrap_or_default().to_string();
    let path = request_line.next().unwrap_or_default().to_string();
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| (key.trim().to_string(), value.trim().to_string()))
        .collect();
    let length = headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = buffer[head_end + 4..].to_vec();
    while body.len() < length {
        let read = stream.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..read]);
    }
    body.truncate(length);
    Ok(ReceivedRequest {
        method,
        path,
        headers,
        body,
    })
}
