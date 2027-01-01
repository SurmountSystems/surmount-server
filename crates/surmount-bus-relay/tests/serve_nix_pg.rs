//! Named dest contract: `serve --config` parses Nix unit JSON, uses PgStore,
//! and attaches Ed25519 headers plus HMAC. Dest PATH needs PostgreSQL 18
//! `initdb` and `postgres`. Horizon never runs cargo.

use std::fs;
use std::io::Cursor;
use std::net::TcpListener;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use postgres::{Client, NoTls};
use surmount_bus_relay::config::RelayConfig;
use surmount_bus_relay::ed25519::{
    DEFAULT_ED25519_PATH, Ed25519Headers, HostSigningKey, KEY_FILE_MODE, KEY_ID_HEADER,
    PublicKeyRegistry, SIGNATURE_ED25519_HEADER, TIMESTAMP_HEADER, verify,
};
use surmount_bus_relay::ingest;
use surmount_bus_relay::keyfile::KEY_FILE_MODE as HMAC_KEY_MODE;
use surmount_bus_relay::pg::PgStore;
use surmount_bus_relay::signature::{SIGNATURE_HEADER, verify_signature_header};
use surmount_bus_relay::testing::{
    MockReceiver, TEST_KEY_FILE, TempDir, event_line, ingest_lines, start_relay, test_key,
    wait_until,
};
use surmount_bus_relay::time::unix_now_secs;

const WAIT: Duration = Duration::from_secs(10);

static SOCK_SEQ: AtomicU32 = AtomicU32::new(0);
static DATA_SEQ: AtomicU64 = AtomicU64::new(0);

struct PgCluster {
    dir: PathBuf,
    sock: PathBuf,
    port: u16,
    user: String,
    dbname: String,
    child: Option<Child>,
}

impl PgCluster {
    fn start(label: &str) -> Self {
        let dir = temp_dir(label);
        let data = dir.join("data");
        let sock = short_sock_dir();
        // initdb creates the bootstrap role from the OS user, not $USER.
        // Nix sandbox sets USER=nixbuilder while the process runs as nixbldN.
        let user = {
            let out = Command::new("id").arg("-un").output().ok();
            let name = out
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .filter(|s| !s.is_empty());
            name.unwrap_or_else(|| {
                std::env::var("USER")
                    .or_else(|_| std::env::var("LOGNAME"))
                    .unwrap_or_else(|_| "nixbuilder".into())
            })
        };
        let initdb = which("initdb").expect("initdb must be on PATH (PostgreSQL 18)");
        let postgres = which("postgres").expect("postgres must be on PATH (PostgreSQL 18)");
        let initdb_log_path = dir.join("initdb.log");
        let initdb_log = fs::File::create(&initdb_log_path).unwrap();
        let status = Command::new(&initdb)
            .arg("-D")
            .arg(&data)
            .arg("-U")
            .arg(&user)
            .arg("--auth=trust")
            .arg("--auth-local=trust")
            .arg("--encoding=UTF8")
            .arg("--locale=C")
            .arg("--no-sync")
            .stdout(Stdio::from(initdb_log.try_clone().unwrap()))
            .stderr(Stdio::from(initdb_log))
            .status()
            .unwrap();
        if !status.success() {
            let body = fs::read_to_string(&initdb_log_path).unwrap_or_default();
            panic!("initdb failed: {status}\nlog:\n{body}");
        }
        let port = free_port();
        let log_path = dir.join("postgres.log");
        let log = fs::File::create(&log_path).unwrap();
        let child = Command::new(&postgres)
            .arg("-D")
            .arg(&data)
            .arg("-k")
            .arg(&sock)
            .arg("-p")
            .arg(port.to_string())
            .arg("-c")
            .arg("listen_addresses=")
            .arg("-c")
            .arg("fsync=off")
            .arg("-c")
            .arg("full_page_writes=off")
            .arg("-c")
            .arg("max_connections=20")
            .arg("-c")
            .arg("shared_buffers=16MB")
            .stdout(Stdio::null())
            .stderr(Stdio::from(log))
            .spawn()
            .expect("spawn postgres");
        let dbname = "surmount_bus".to_string();
        let cluster = Self {
            dir: dir.clone(),
            sock,
            port,
            user: user.clone(),
            dbname: dbname.clone(),
            child: Some(child),
        };
        let mut last_err = String::new();
        for _ in 0..200 {
            match cluster.connect_admin() {
                Ok(mut admin) => {
                    admin
                        .batch_execute(&format!("CREATE DATABASE {dbname}"))
                        .unwrap();
                    return cluster;
                }
                Err(e) => {
                    last_err = format!("{e:?}");
                    thread::sleep(Duration::from_millis(100));
                }
            }
        }
        let log_body = fs::read_to_string(&log_path).unwrap_or_default();
        panic!("postgres did not become ready: {last_err}\nlog:\n{log_body}");
    }

    fn connect_admin(&self) -> Result<Client, postgres::Error> {
        let mut cfg = postgres::Config::new();
        cfg.host(self.sock.to_str().unwrap());
        cfg.port(self.port);
        cfg.user(&self.user);
        cfg.dbname("template1");
        cfg.connect(NoTls)
    }
}

impl Drop for PgCluster {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = fs::remove_dir_all(&self.dir);
        let _ = fs::remove_dir_all(&self.sock);
    }
}

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn temp_dir(label: &str) -> PathBuf {
    let seq = DATA_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut p = std::env::temp_dir();
    p.push(format!(
        "bus-serve-{}-{}-{}",
        label,
        std::process::id(),
        seq
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

fn short_sock_dir() -> PathBuf {
    let n = SOCK_SEQ.fetch_add(1, Ordering::Relaxed);
    let p = PathBuf::from(format!("/tmp/sv{}s{}", std::process::id(), n));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn which(bin: &str) -> Option<PathBuf> {
    if let Ok(path) = std::env::var("PATH") {
        for dir in path.split(':') {
            let p = Path::new(dir).join(bin);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn nix_unit_json() -> &'static str {
    r#"{"routes":[{"session_id":null,"session_title":"Server","url":"https://example.invalid/hook"}],"fallback_url":null,"state_dir":"/var/lib/surmount-bus-relay","key_credential":"webhook-key","ed25519_credential":"ed25519-key","datastore":"postgresql","postgres":{"socket":"/run/postgresql","database":"surmount","schema":"bus","tables":{"seen":"bus.seen","events":"bus.events","dead":"bus.dead","dynamic_routes":"bus.dynamic_routes"}},"max_retry_ms":86400000,"retry_base_ms":5000,"retry_cap_ms":3600000,"max_parallel_deliveries":8,"request_timeout_ms":30000,"dynamic_url_prefixes":["https://api2.cursor.sh/automations/webhook/"]}"#
}

fn wait_until_std(timeout: Duration, mut check: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    loop {
        if check() {
            return true;
        }
        if start.elapsed() >= timeout {
            return false;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn init_ed25519_cli_is_documented() {
    let out = Command::new(env!("CARGO_BIN_EXE_surmount-bus-relay"))
        .output()
        .expect("run surmount-bus-relay with no args");
    assert_eq!(out.status.code(), Some(2));
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        combined.contains("init-ed25519"),
        "USAGE must name init-ed25519: {combined}"
    );
    assert!(
        combined.contains("set-secret"),
        "USAGE must name set-secret: {combined}"
    );
}

#[test]
fn init_ed25519_writes_mode_0400() {
    assert_eq!(
        DEFAULT_ED25519_PATH,
        "/var/lib/surmount/secrets/surmount-bus-relay.ed25519"
    );
    assert_eq!(KEY_FILE_MODE, 0o400);
    assert_eq!(HMAC_KEY_MODE, KEY_FILE_MODE);
    let dir = TempDir::new("ed25519-0400").expect("temp dir");
    let path = dir
        .path()
        .join("surmount")
        .join("secrets")
        .join("surmount-bus-relay.ed25519");
    HostSigningKey::init_at(&path, false, None).expect("init_at");
    let meta = fs::metadata(&path).expect("meta");
    assert_eq!(meta.mode() & 0o7777, 0o400);
    assert_eq!(fs::read(&path).expect("read").len(), 32);
    let again = HostSigningKey::init_at(&path, false, None);
    assert!(again.is_err(), "refuse overwrite without --force");
}

#[test]
fn serve_nix_json_uses_pgstore_and_ed25519_headers() {
    let parsed = RelayConfig::from_json(nix_unit_json()).expect("Nix unit JSON parses");
    assert_eq!(parsed.datastore.as_deref(), Some("postgresql"));
    assert_eq!(parsed.ed25519_credential.as_deref(), Some("ed25519-key"));
    assert_eq!(parsed.key_credential, "webhook-key");
    assert!(parsed.postgres.as_ref().expect("postgres").user.is_none());
    assert!(parsed.postgres.as_ref().expect("postgres").port.is_none());
    assert!(
        RelayConfig::from_json(&nix_unit_json().replace("\"routes\"", "\"extra\":1,\"routes\""))
            .is_err()
    );

    let cluster = PgCluster::start("serve-nix");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let tmp = TempDir::new("serve-nix").expect("temp dir");
    let state = tmp.path().join("state");
    fs::create_dir_all(&state).expect("state dir");
    let creds = tmp.path().join("creds");
    fs::create_dir_all(&creds).expect("creds dir");
    fs::set_permissions(&creds, fs::Permissions::from_mode(0o700)).expect("creds 0700");
    fs::write(creds.join("webhook-key"), TEST_KEY_FILE).expect("hmac credential");

    let ed_path = tmp
        .path()
        .join("surmount")
        .join("secrets")
        .join("surmount-bus-relay.ed25519");
    let host_key = HostSigningKey::init_at(&ed_path, false, None).expect("init_at");
    assert_eq!(
        fs::metadata(&ed_path).expect("ed meta").mode() & 0o7777,
        0o400
    );
    fs::copy(&ed_path, creds.join("ed25519-key")).expect("LoadCredential copy in this test dir");

    let json = serde_json::json!({
        "routes": [{
            "session_id": null,
            "session_title": "Server",
            "url": receiver.url("/hook")
        }],
        "fallback_url": null,
        "state_dir": state.to_str().expect("utf-8 state"),
        "key_credential": "webhook-key",
        "ed25519_credential": "ed25519-key",
        "datastore": "postgresql",
        "postgres": {
            "socket": cluster.sock.to_str().expect("utf-8 sock"),
            "database": cluster.dbname,
            "schema": "bus",
            "tables": {
                "seen": "bus.seen",
                "events": "bus.events",
                "dead": "bus.dead",
                "dynamic_routes": "bus.dynamic_routes"
            },
            "user": cluster.user,
            "port": cluster.port
        },
        "max_retry_ms": 60_000,
        "retry_base_ms": 50,
        "retry_cap_ms": 200,
        "max_parallel_deliveries": 4,
        "request_timeout_ms": 5_000,
        "dynamic_url_prefixes": ["http://127.0.0.1:", "http://[::1]:"]
    });
    let config_text = serde_json::to_string(&json).expect("config json");
    RelayConfig::from_json(&config_text).expect("cluster Nix JSON parses");
    let config_path = tmp.path().join("relay.json");
    fs::write(&config_path, &config_text).expect("write config");

    let socket = tmp.path().join("ingest.sock");
    let err_path = tmp.path().join("serve.err");
    let err_file = fs::File::create(&err_path).expect("serve stderr");
    let child = Command::new(env!("CARGO_BIN_EXE_surmount-bus-relay"))
        .args([
            "serve",
            "--config",
            config_path.to_str().expect("utf-8 config"),
            "--listen",
            socket.to_str().expect("utf-8 socket"),
        ])
        .env("CREDENTIALS_DIRECTORY", &creds)
        .env_remove("LISTEN_PID")
        .env_remove("LISTEN_FDS")
        .stdout(Stdio::null())
        .stderr(err_file)
        .spawn()
        .expect("spawn serve");
    let mut child = ChildGuard(child);

    let mut serving = false;
    for _ in 0..200 {
        let log = fs::read_to_string(&err_path).unwrap_or_default();
        if log.contains("serving") {
            serving = true;
            break;
        }
        if let Some(status) = child.0.try_wait().expect("try_wait") {
            panic!("serve exited {status}: {log}");
        }
        thread::sleep(Duration::from_millis(50));
    }
    if !serving {
        let log = fs::read_to_string(&err_path).unwrap_or_default();
        panic!("serve did not print serving: {log}");
    }

    let line = event_line("sess-1", "Server", "turn-1", "plan_ready", unix_now_secs());
    let mut ingest_out = Vec::new();
    ingest::run(
        Cursor::new(format!("{line}\n").into_bytes()),
        &mut ingest_out,
        &socket,
    )
    .expect("ingest");
    let replies: Vec<&str> = std::str::from_utf8(&ingest_out)
        .expect("utf-8 ingest")
        .lines()
        .collect();
    assert_eq!(replies, vec!["ok sess-1:turn-1:plan_ready"]);

    assert!(
        wait_until_std(WAIT, || receiver.requests().len() == 1),
        "mock receiver got one POST"
    );
    let request = receiver.requests().remove(0);
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, "/hook");
    assert_eq!(request.body, line.as_bytes());

    let hmac = request
        .header(SIGNATURE_HEADER)
        .expect("X-Grok-Oss-Signature");
    let now = u64::try_from(unix_now_secs()).expect("clock");
    let hmac_key = test_key().expect("hmac test key");
    assert!(verify_signature_header(
        &hmac_key,
        hmac,
        &request.body,
        now,
        300
    ));

    let headers = Ed25519Headers {
        signature_hex: request
            .header(SIGNATURE_ED25519_HEADER)
            .expect("X-Surmount-Signature-Ed25519")
            .to_string(),
        key_id: request
            .header(KEY_ID_HEADER)
            .expect("X-Surmount-Key-Id")
            .to_string(),
        timestamp: request
            .header(TIMESTAMP_HEADER)
            .expect("X-Surmount-Timestamp")
            .to_string(),
    };
    let mut registry = PublicKeyRegistry::new();
    registry
        .register(host_key.key_id(), &host_key.verifying_key_bytes())
        .expect("register public key");
    verify(&registry, &headers, &request.body, now, 300).expect("Ed25519 verifies");

    let conninfo = format!(
        "host={} port={} user={} dbname={}",
        cluster.sock.display(),
        cluster.port,
        cluster.user,
        cluster.dbname
    );
    let mut pg = PgStore::connect(&conninfo).expect("PgStore query");
    let row = pg
        .get_event("sess-1:turn-1:plan_ready")
        .expect("query")
        .expect("event lives in bus.events");
    assert_eq!(row.record.body, line);
    assert!(
        !state.join("queue").exists(),
        "serve must not write filesystem queue"
    );

    let _ = child.0.kill();
    let _ = child.0.wait();
}
