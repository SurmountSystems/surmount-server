//! Named contracts for authenticated dynamic webhook routes.
//!
//! Precedence (plan): dynamic session_id, static Nix session_id, dynamic
//! session_title, static Nix session_title, Nix fallback_url, else drop.
//! Dynamic title beats static title. Remove is by session_title or
//! session_id, never a UUID route id.
//!
//! Impl hooks (tests/* links the lib without cfg(test), so these are public;
//! per-relay, not process-global, because dest cargo uses many test threads):
//! - `Relay::set_admin_peer_uid_override(Some(uid))` replaces SO_PEERCRED
//!   for that relay. Dest tests run as the same uid as the relay, so a real
//!   peer cannot be 2000.
//! - `Relay::set_ingest_nss_paths(group_file, passwd_file)` points
//!   `ingest_group_member_uids` at hermetic fixtures.

use std::fs;
use std::io::{self, Write};
use std::net::TcpListener;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use postgres::{Client, NoTls};
use serde_json::{Value, json};
use surmount_bus_relay::config::{RelayConfig, check_url};
use surmount_bus_relay::dynamic::DynamicTable;
use surmount_bus_relay::ed25519::HostSigningKey;
use surmount_bus_relay::keyfile::{MAX_KEY_FILE_BYTES, MIN_ROTATED_KEY_BYTES};
use surmount_bus_relay::relay::Relay;
use surmount_bus_relay::signature::{SIGNATURE_HEADER, SigningKey, verify_signature_header};
use surmount_bus_relay::testing::{
    MockReceiver, ReceivedRequest, TempDir, event_line, id_route, ingest_lines, relay_config,
    test_key, title_route, wait_until,
};
use surmount_bus_relay::time::unix_now_secs;
use surmount_bus_relay::{
    DEFAULT_ADMIN_SOCKET, MAX_ADMIN_LINE_BYTES, MAX_DYNAMIC_ROUTES, ingest_group_member_uids,
    peer_allowed, resolve_merged,
};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::task::JoinHandle;

const WAIT: Duration = Duration::from_secs(10);
const CURSOR_PREFIX: &str = "https://api2.cursor.sh/automations/webhook/";
/// Synthetic per-route secret. Length is the rotated-key floor (32 bytes).
const PER_ROUTE_SECRET: &str = "per-route-test-secret-32b-min-ok";
/// Replacement secret for `route set-secret`. Distinct from `PER_ROUTE_SECRET`.
const SET_SECRET: &str = "per-route-set-secret-32b-min-ok!";
/// One byte under `MIN_ROTATED_KEY_BYTES` after trailing-whitespace trim.
const SHORT_PER_ROUTE_SECRET: &str = "per-route-test-secret-32b-min!!";
const INGEST_GROUP: &str = "surmount-bus-ingest";
static CLI_PG_SOCK_SEQ: AtomicU32 = AtomicU32::new(0);
static CLI_PG_DATA_SEQ: AtomicU64 = AtomicU64::new(0);

const _: () = assert!(PER_ROUTE_SECRET.len() >= MIN_ROTATED_KEY_BYTES);
const _: () = assert!(SET_SECRET.len() >= MIN_ROTATED_KEY_BYTES);
const _: () = assert!(SHORT_PER_ROUTE_SECRET.len() == MIN_ROTATED_KEY_BYTES - 1);

struct AdminRelay {
    relay: Arc<Relay>,
    ingest: PathBuf,
    admin: PathBuf,
    state: PathBuf,
    _task: JoinHandle<()>,
}

fn euid() -> u32 {
    fs::metadata("/proc/self").expect("proc self").uid()
}

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_surmount-bus-relay")
}

fn routes_dir(state: &Path) -> PathBuf {
    state.join("routes")
}

fn dynamic_json(state: &Path) -> PathBuf {
    routes_dir(state).join("dynamic-routes.json")
}

fn secrets_dir(state: &Path) -> PathBuf {
    routes_dir(state).join("secrets")
}

fn loopback_prefixes() -> Vec<String> {
    vec!["http://127.0.0.1:".to_string()]
}

fn with_prefixes(mut config: RelayConfig, prefixes: Vec<String>) -> RelayConfig {
    config.dynamic_url_prefixes = prefixes;
    config
}

fn write_nss(dir: &Path, passwd: &str, group: &str) -> (PathBuf, PathBuf) {
    let passwd_path = dir.join("passwd");
    let group_path = dir.join("group");
    fs::write(&passwd_path, passwd).expect("passwd");
    fs::write(&group_path, group).expect("group");
    (group_path, passwd_path)
}

fn supplementary_fixture(dir: &Path, peer_uid: u32) -> (PathBuf, PathBuf, u32) {
    // Primary gid equals uid, not the ingest gid. Membership is gr_mem only.
    let passwd = format!("tester:x:{peer_uid}:{peer_uid}::/:/bin/sh\n");
    let group = format!("tester:x:{peer_uid}:\n{INGEST_GROUP}:x:995:tester\n");
    let (group_path, passwd_path) = write_nss(dir, &passwd, &group);
    (group_path, passwd_path, peer_uid)
}

fn wrong_peer_fixture(dir: &Path, uid: u32) -> (PathBuf, PathBuf, u32) {
    let passwd = format!("stranger:x:{uid}:{uid}::/:/bin/sh\n");
    let group = format!("stranger:x:{uid}:\n{INGEST_GROUP}:x:995:\n");
    let (group_path, passwd_path) = write_nss(dir, &passwd, &group);
    (group_path, passwd_path, uid)
}

fn routes_has_writes(state: &Path) -> bool {
    let root = routes_dir(state);
    if !root.exists() {
        return false;
    }
    fn walk(path: &Path) -> bool {
        let Ok(entries) = fs::read_dir(path) else {
            return false;
        };
        for entry in entries.flatten() {
            let child = entry.path();
            if child.is_dir() {
                if walk(&child) {
                    return true;
                }
            } else {
                return true;
            }
        }
        false
    }
    walk(&root)
}

fn mode_of(path: &Path) -> u32 {
    fs::metadata(path).expect("meta").mode() & 0o777
}

fn assert_signed_with(request: &ReceivedRequest, key: &SigningKey) {
    let header = request.header(SIGNATURE_HEADER).expect("signature header");
    assert!(header.starts_with("t=") && header.contains(",v1="));
    let now = u64::try_from(unix_now_secs()).expect("clock after 1970");
    assert!(verify_signature_header(
        key,
        header,
        &request.body,
        now,
        300
    ));
}

async fn start_admin_relay(
    config: RelayConfig,
    ingest: PathBuf,
    admin: PathBuf,
    peer_uid: Option<u32>,
    nss: Option<(&Path, &Path)>,
) -> AdminRelay {
    let state = config.state_dir.clone();
    let ingest_l = UnixListener::bind(&ingest).expect("bind ingest");
    let admin_l = UnixListener::bind(&admin).expect("bind admin");
    let relay = Relay::new(config, test_key().expect("key")).expect("relay");
    if let Some(uid) = peer_uid {
        relay.set_admin_peer_uid_override(Some(uid));
    }
    if let Some((group_file, passwd_file)) = nss {
        relay.set_ingest_nss_paths(group_file, passwd_file);
    }
    let server = Arc::clone(&relay);
    let task = tokio::spawn(async move {
        if let Err(e) = server.run(ingest_l, Some(admin_l)).await {
            eprintln!("test relay stopped: {e}");
        }
    });
    AdminRelay {
        relay,
        ingest,
        admin,
        state,
        _task: task,
    }
}

async fn start_ingest_only(config: RelayConfig, ingest: &Path) -> Arc<Relay> {
    let ingest_l = UnixListener::bind(ingest).expect("bind ingest");
    let relay = Relay::new(config, test_key().expect("key")).expect("relay");
    let server = Arc::clone(&relay);
    tokio::spawn(async move {
        if let Err(e) = server.run(ingest_l, None).await {
            eprintln!("test relay stopped: {e}");
        }
    });
    relay
}

async fn admin_rpc(socket: &Path, request: &str) -> io::Result<Value> {
    let mut stream = UnixStream::connect(socket).await?;
    stream.write_all(request.as_bytes()).await?;
    if !request.ends_with('\n') {
        stream.write_all(b"\n").await?;
    }
    stream.shutdown().await?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).await?;
    if line.trim().is_empty() {
        return Ok(json!({"ok": false, "err": "empty-reply"}));
    }
    serde_json::from_str(line.trim()).map_err(io::Error::other)
}

fn add_title_json(title: &str, url: &str) -> String {
    json!({
        "op": "add",
        "session_id": null,
        "session_title": title,
        "url": url,
    })
    .to_string()
}

fn add_id_json(session_id: &str, url: &str) -> String {
    json!({
        "op": "add",
        "session_id": session_id,
        "session_title": null,
        "url": url,
    })
    .to_string()
}

fn add_title_secret_json(title: &str, url: &str, secret: &str) -> String {
    json!({
        "op": "add",
        "session_id": null,
        "session_title": title,
        "url": url,
        "secret": secret,
    })
    .to_string()
}

fn remove_title_json(title: &str) -> String {
    json!({
        "op": "remove",
        "session_id": null,
        "session_title": title,
    })
    .to_string()
}

fn assert_err(reply: &Value, code: &str) {
    assert_eq!(reply.get("ok"), Some(&Value::Bool(false)), "reply={reply}");
    assert_eq!(
        reply.get("err").and_then(Value::as_str),
        Some(code),
        "reply={reply}"
    );
}

fn assert_ok_op(reply: &Value, op: &str) {
    assert_eq!(reply.get("ok"), Some(&Value::Bool(true)), "reply={reply}");
    assert_eq!(
        reply.get("op").and_then(Value::as_str),
        Some(op),
        "reply={reply}"
    );
}

fn unique_peer_uid(forbidden: &[u32]) -> u32 {
    let mut uid = 4242;
    while forbidden.contains(&uid) || uid == 0 {
        uid += 1;
    }
    uid
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn admin_wrong_peer_rejected() {
    assert_eq!(DEFAULT_ADMIN_SOCKET, "/run/surmount-bus-relay/admin.sock");
    let self_uid = euid();
    let wrong = unique_peer_uid(&[self_uid, 0]);
    let dir = TempDir::new("peer-deny").expect("temp dir");
    let (group_path, passwd_path, uid) = wrong_peer_fixture(dir.path(), wrong);
    let members = ingest_group_member_uids(INGEST_GROUP, &group_path, &passwd_path).expect("nss");
    assert!(
        !peer_allowed(uid, self_uid, &members),
        "uid {uid} must not be 0, euid {self_uid}, or ingest member {members:?}"
    );

    let state = dir.path().join("state");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let config = with_prefixes(relay_config(&state, Vec::new(), None), loopback_prefixes());
    let running = start_admin_relay(
        config,
        dir.path().join("ingest.sock"),
        dir.path().join("admin.sock"),
        Some(uid),
        Some((&group_path, &passwd_path)),
    )
    .await;
    let reply = admin_rpc(
        &running.admin,
        &add_title_json("Grok OSS", &receiver.url("/hook")),
    )
    .await
    .expect("rpc");
    assert_err(&reply, "peer");
    assert!(
        !routes_has_writes(&running.state),
        "wrong peer must not write under routes/"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn admin_peer_in_supplementary_ingest_group_allowed() {
    let self_uid = euid();
    let peer_uid = unique_peer_uid(&[self_uid, 0, 995]);
    let dir = TempDir::new("peer-supp").expect("temp dir");
    let (group_path, passwd_path, uid) = supplementary_fixture(dir.path(), peer_uid);
    let members = ingest_group_member_uids(INGEST_GROUP, &group_path, &passwd_path).expect("nss");
    assert!(
        members.contains(&uid),
        "gr_mem tester must resolve to uid {uid}, got {members:?}"
    );
    assert!(
        uid != 0 && uid != self_uid,
        "fixture uid {uid} must not be 0 or euid {self_uid}"
    );
    assert!(peer_allowed(uid, self_uid, &members));

    let state = dir.path().join("state");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let url = receiver.url("/hook");
    let config = with_prefixes(relay_config(&state, Vec::new(), None), loopback_prefixes());
    let running = start_admin_relay(
        config,
        dir.path().join("ingest.sock"),
        dir.path().join("admin.sock"),
        Some(uid),
        Some((&group_path, &passwd_path)),
    )
    .await;
    let reply = admin_rpc(&running.admin, &add_title_json("Grok OSS", &url))
        .await
        .expect("rpc");
    assert_ok_op(&reply, "add");
    assert_eq!(
        reply.get("label").and_then(Value::as_str),
        Some("dynamic:session_title:Grok OSS")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn admin_missing_authorization_rejected() {
    let dir = TempDir::new("peer-missing").expect("temp dir");
    let state = dir.path().join("state");
    let config = with_prefixes(relay_config(&state, Vec::new(), None), loopback_prefixes());
    let running = start_admin_relay(
        config,
        dir.path().join("ingest.sock"),
        dir.path().join("admin.sock"),
        None,
        None,
    )
    .await;

    let mut empty = UnixStream::connect(&running.admin)
        .await
        .expect("connect empty");
    empty.shutdown().await.expect("eof");

    let mut blank = UnixStream::connect(&running.admin)
        .await
        .expect("connect blank");
    blank.write_all(b"\n").await.expect("blank");
    blank.shutdown().await.expect("shutdown blank");
    let mut blank_line = String::new();
    let _ = BufReader::new(blank).read_line(&mut blank_line).await;
    if !blank_line.trim().is_empty() {
        let reply: Value = serde_json::from_str(blank_line.trim()).expect("json");
        assert_err(&reply, "schema");
    }

    let mut spaces = UnixStream::connect(&running.admin)
        .await
        .expect("connect ws");
    spaces.write_all(b"   \n").await.expect("ws");
    spaces.shutdown().await.expect("shutdown ws");

    let mut truncated = UnixStream::connect(&running.admin)
        .await
        .expect("connect trunc");
    truncated
        .write_all(b"{\"op\":\"add\",\"session_title\":\"Grok OSS\"")
        .await
        .expect("trunc");
    truncated.shutdown().await.expect("shutdown trunc");
    let mut trunc_line = String::new();
    let _ = BufReader::new(truncated).read_line(&mut trunc_line).await;
    if !trunc_line.trim().is_empty() {
        let reply: Value = serde_json::from_str(trunc_line.trim()).expect("json");
        assert_err(&reply, "schema");
    }

    const {
        assert!(
            MAX_ADMIN_LINE_BYTES >= 16 * 1024,
            "truncated JSON is still under the line cap; this is schema, not too-long"
        );
    }
    assert!(
        !routes_has_writes(&running.state),
        "allowed peer with no complete request must not write under routes/"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn admin_unknown_json_field_rejected() {
    let dir = TempDir::new("unknown-field").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let state = dir.path().join("state");
    let url = receiver.url("/hook");
    let config = with_prefixes(relay_config(&state, Vec::new(), None), loopback_prefixes());
    let running = start_admin_relay(
        config,
        dir.path().join("ingest.sock"),
        dir.path().join("admin.sock"),
        None,
        None,
    )
    .await;
    let request = json!({
        "op": "add",
        "session_id": null,
        "session_title": "Grok OSS",
        "url": url,
        "Authorization": "x",
    })
    .to_string();
    let reply = admin_rpc(&running.admin, &request).await.expect("rpc");
    assert_err(&reply, "schema");
    assert!(
        !routes_has_writes(&running.state),
        "unknown JSON field must not write under routes/"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn serve_with_only_ingest_socket_keeps_serving() {
    assert_eq!(MAX_DYNAMIC_ROUTES, 256);
    assert_eq!(MAX_ADMIN_LINE_BYTES, 16 * 1024);
    let dir = TempDir::new("ingest-only").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let state = dir.path().join("state");
    let config = with_prefixes(
        relay_config(
            &state,
            vec![title_route("Server", receiver.url("/hook"))],
            None,
        ),
        loopback_prefixes(),
    );
    let ingest = dir.path().join("ingest.sock");
    let _relay = start_ingest_only(config, &ingest).await;
    let line = event_line("sess-1", "Server", "turn-1", "idle", unix_now_secs());
    let (replies, _) = ingest_lines(&ingest, format!("{line}\n"))
        .await
        .expect("ingest");
    assert_eq!(replies, vec!["ok sess-1:turn-1:idle"]);
    assert!(wait_until(WAIT, || receiver.requests().len() == 1).await);

    let cluster = thread::spawn(|| PgCluster::start("ingest-cli"))
        .join()
        .unwrap_or_else(|_| panic!("pg cluster thread panicked"));
    let creds = dir.path().join("creds");
    fs::create_dir_all(&creds).expect("creds");
    fs::set_permissions(&creds, fs::Permissions::from_mode(0o700)).expect("creds 0700");
    fs::write(
        creds.join("webhook-key"),
        surmount_bus_relay::testing::TEST_KEY_FILE,
    )
    .expect("key file");
    HostSigningKey::init_at(&creds.join("ed25519-key"), false, None).expect("ed25519 credential");
    let cfg_path = dir.path().join("relay.json");
    let listen = dir.path().join("cli-ingest.sock");
    let cli_state = dir.path().join("cli-state");
    fs::create_dir_all(&cli_state).expect("cli state");
    let cli_url = receiver.url("/cli");
    let cli_json = json!({
        "routes": [{
            "session_id": null,
            "session_title": "Server",
            "url": cli_url,
        }],
        "fallback_url": null,
        "state_dir": cli_state,
        "key_credential": "webhook-key",
        "ed25519_credential": "ed25519-key",
        "datastore": "postgresql",
        "postgres": {
            "socket": cluster.sock,
            "database": cluster.dbname,
            "schema": "bus",
            "tables": {
                "seen": "bus.seen",
                "events": "bus.events",
                "dead": "bus.dead",
                "dynamic_routes": "bus.dynamic_routes",
            },
            "user": cluster.user,
            "port": cluster.port,
        },
        "max_retry_ms": 60_000,
        "retry_base_ms": 50,
        "retry_cap_ms": 200,
        "max_parallel_deliveries": 4,
        "request_timeout_ms": 5_000,
        "dynamic_url_prefixes": ["http://127.0.0.1:"],
    });
    fs::write(
        &cfg_path,
        serde_json::to_string(&cli_json).expect("config json"),
    )
    .expect("write config");
    let err_path = dir.path().join("serve.err");
    let err_file = fs::File::create(&err_path).expect("serve stderr");
    let mut child = Command::new(bin())
        .args([
            "serve",
            "--config",
            cfg_path.to_str().expect("utf8"),
            "--listen",
            listen.to_str().expect("utf8"),
        ])
        .env("CREDENTIALS_DIRECTORY", &creds)
        .env("LISTEN_FDS", "1")
        .env_remove("LISTEN_FDNAMES")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(err_file)
        .spawn()
        .expect("serve");
    let ready = wait_until(WAIT, || listen.exists()).await;
    let _ = child.kill();
    let _ = child.wait();
    let log = fs::read_to_string(&err_path).unwrap_or_default();
    assert!(
        ready,
        "LISTEN_FDS=1 with no admin name, and --listen without --admin-listen, must keep ingest serving; stderr={log}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn dynamic_url_outside_allowlist_rejected() {
    let dir = TempDir::new("allowlist").expect("temp dir");
    let state = dir.path().join("state");
    let config = with_prefixes(
        relay_config(&state, Vec::new(), None),
        vec![CURSOR_PREFIX.to_string()],
    );
    let running = start_admin_relay(
        config,
        dir.path().join("ingest.sock"),
        dir.path().join("admin.sock"),
        None,
        None,
    )
    .await;
    let reply = admin_rpc(
        &running.admin,
        &add_title_json("Grok OSS", "https://example.invalid/hook"),
    )
    .await
    .expect("rpc");
    assert_err(&reply, "allowlist");
    assert!(!dynamic_json(&running.state).exists());

    let empty = with_prefixes(
        relay_config(&dir.path().join("empty"), Vec::new(), None),
        vec![],
    );
    let empty_running = start_admin_relay(
        empty,
        dir.path().join("empty-ingest.sock"),
        dir.path().join("empty-admin.sock"),
        None,
        None,
    )
    .await;
    let empty_reply = admin_rpc(
        &empty_running.admin,
        &add_title_json("Grok OSS", &format!("{CURSOR_PREFIX}abcd")),
    )
    .await
    .expect("rpc");
    assert_err(&empty_reply, "allowlist");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn dynamic_url_failing_check_url_rejected() {
    let dir = TempDir::new("bad-url").expect("temp dir");
    let state = dir.path().join("state");
    // Prefix matches so the failure is check_url, not allowlist.
    let config = with_prefixes(
        relay_config(&state, Vec::new(), None),
        vec!["http://".to_string()],
    );
    let running = start_admin_relay(
        config,
        dir.path().join("ingest.sock"),
        dir.path().join("admin.sock"),
        None,
        None,
    )
    .await;
    assert!(check_url("http://example.invalid/hook").is_err());
    let reply = admin_rpc(
        &running.admin,
        &add_title_json("Grok OSS", "http://example.invalid/hook"),
    )
    .await
    .expect("rpc");
    assert_err(&reply, "url");
    assert!(!dynamic_json(&running.state).exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn live_add_takes_effect_on_next_delivery_without_restart() {
    let dir = TempDir::new("live-add").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let state = dir.path().join("state");
    let url = receiver.url("/dynamic");
    let config = with_prefixes(relay_config(&state, Vec::new(), None), loopback_prefixes());
    let running = start_admin_relay(
        config,
        dir.path().join("ingest.sock"),
        dir.path().join("admin.sock"),
        None,
        None,
    )
    .await;
    let reply = admin_rpc(&running.admin, &add_title_json("Grok OSS", &url))
        .await
        .expect("rpc");
    assert_ok_op(&reply, "add");
    let line = event_line("sess-1", "Grok OSS", "turn-1", "idle", unix_now_secs());
    ingest_lines(&running.ingest, format!("{line}\n"))
        .await
        .expect("ingest");
    assert!(wait_until(WAIT, || receiver.requests().len() == 1).await);
    assert_eq!(receiver.requests()[0].path, "/dynamic");
    assert_eq!(receiver.requests()[0].body, line.as_bytes());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn live_update_changes_target() {
    let dir = TempDir::new("live-upd").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let state = dir.path().join("state");
    let config = with_prefixes(relay_config(&state, Vec::new(), None), loopback_prefixes());
    let running = start_admin_relay(
        config,
        dir.path().join("ingest.sock"),
        dir.path().join("admin.sock"),
        None,
        None,
    )
    .await;
    admin_rpc(
        &running.admin,
        &add_title_json("Grok OSS", &receiver.url("/first")),
    )
    .await
    .expect("add");
    let update = admin_rpc(
        &running.admin,
        &add_title_json("Grok OSS", &receiver.url("/second")),
    )
    .await
    .expect("upsert");
    assert_ok_op(&update, "add");
    let line = event_line("sess-1", "Grok OSS", "turn-1", "idle", unix_now_secs());
    ingest_lines(&running.ingest, format!("{line}\n"))
        .await
        .expect("ingest");
    assert!(wait_until(WAIT, || receiver.requests().len() == 1).await);
    assert_eq!(receiver.requests()[0].path, "/second");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn live_remove_stops_delivery_to_that_route() {
    let dir = TempDir::new("live-rm").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let state = dir.path().join("state");
    let config = with_prefixes(relay_config(&state, Vec::new(), None), loopback_prefixes());
    let running = start_admin_relay(
        config,
        dir.path().join("ingest.sock"),
        dir.path().join("admin.sock"),
        None,
        None,
    )
    .await;
    admin_rpc(
        &running.admin,
        &add_title_json("Grok OSS", &receiver.url("/hook")),
    )
    .await
    .expect("add");
    let first = event_line("sess-1", "Grok OSS", "turn-1", "idle", unix_now_secs());
    ingest_lines(&running.ingest, format!("{first}\n"))
        .await
        .expect("ingest");
    assert!(wait_until(WAIT, || receiver.requests().len() == 1).await);

    let removed = admin_rpc(&running.admin, &remove_title_json("Grok OSS"))
        .await
        .expect("remove");
    assert_ok_op(&removed, "remove");
    assert!(
        removed.get("id").is_none(),
        "remove is by session_title or session_id, never a UUID"
    );

    let second = event_line("sess-1", "Grok OSS", "turn-2", "idle", unix_now_secs());
    ingest_lines(&running.ingest, format!("{second}\n"))
        .await
        .expect("ingest");
    let key = "sess-1:turn-2:idle";
    assert!(wait_until(WAIT, || !running.relay.store().queue_path(key).exists()).await);
    assert_eq!(receiver.requests().len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn dynamic_routes_persist_across_relay_restart() {
    let dir = TempDir::new("persist").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let state = dir.path().join("state");
    let url = receiver.url("/hook");
    {
        let config = with_prefixes(relay_config(&state, Vec::new(), None), loopback_prefixes());
        let running = start_admin_relay(
            config,
            dir.path().join("ingest-a.sock"),
            dir.path().join("admin-a.sock"),
            None,
            None,
        )
        .await;
        admin_rpc(&running.admin, &add_title_json("Grok OSS", &url))
            .await
            .expect("add");
        assert!(dynamic_json(&state).is_file());
        running._task.abort();
    }
    let _ = fs::remove_file(dir.path().join("ingest-a.sock"));
    let _ = fs::remove_file(dir.path().join("admin-a.sock"));
    let config = with_prefixes(relay_config(&state, Vec::new(), None), loopback_prefixes());
    let running = start_admin_relay(
        config,
        dir.path().join("ingest-b.sock"),
        dir.path().join("admin-b.sock"),
        None,
        None,
    )
    .await;
    let line = event_line("sess-1", "Grok OSS", "turn-1", "idle", unix_now_secs());
    ingest_lines(&running.ingest, format!("{line}\n"))
        .await
        .expect("ingest");
    assert!(wait_until(WAIT, || receiver.requests().len() == 1).await);
    assert_eq!(receiver.requests()[0].path, "/hook");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn static_nix_routes_work_with_no_dynamic_file() {
    let dir = TempDir::new("static-only").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let state = dir.path().join("state");
    assert!(!dynamic_json(&state).exists());
    let config = with_prefixes(
        relay_config(
            &state,
            vec![title_route("Server", receiver.url("/static"))],
            Some(receiver.url("/fallback")),
        ),
        loopback_prefixes(),
    );
    let table = DynamicTable::load(&state).expect("missing file is empty, not corrupt");
    let merged = resolve_merged(&config, &table, "sess-1", "Server").expect("static title");
    assert_eq!(merged.url, receiver.url("/static"));
    let static_only = config
        .resolve("sess-1", "Server")
        .expect("resolve stays static");
    assert_eq!(static_only.url, merged.url);
    let old = r#"{"routes":[{"session_id":null,"session_title":"Server","url":"https://example.invalid/hook"}],"fallback_url":null,"state_dir":"/var/lib/surmount-bus-relay","key_credential":"webhook-key","max_retry_ms":86400000,"retry_base_ms":5000,"retry_cap_ms":3600000,"max_parallel_deliveries":8,"request_timeout_ms":30000}"#;
    let parsed = RelayConfig::from_json(old).expect("old Nix JSON without prefixes");
    assert!(parsed.dynamic_url_prefixes.is_empty());

    let ingest = dir.path().join("ingest.sock");
    let _relay = start_ingest_only(config, &ingest).await;
    let line = event_line("sess-1", "Server", "turn-1", "idle", unix_now_secs());
    ingest_lines(&ingest, format!("{line}\n"))
        .await
        .expect("ingest");
    assert!(wait_until(WAIT, || receiver.requests().len() == 1).await);
    assert_eq!(receiver.requests()[0].path, "/static");
    assert!(!dynamic_json(&state).exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn dynamic_session_title_overrides_static_same_title() {
    let dir = TempDir::new("title-win").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let state = dir.path().join("state");
    let config = with_prefixes(
        relay_config(
            &state,
            vec![title_route("Grok OSS", receiver.url("/static"))],
            None,
        ),
        loopback_prefixes(),
    );
    let running = start_admin_relay(
        config.clone(),
        dir.path().join("ingest.sock"),
        dir.path().join("admin.sock"),
        None,
        None,
    )
    .await;
    admin_rpc(
        &running.admin,
        &add_title_json("Grok OSS", &receiver.url("/dynamic")),
    )
    .await
    .expect("add");
    let table = DynamicTable::load(&state).expect("load");
    let merged = resolve_merged(&config, &table, "sess-other", "Grok OSS").expect("merged");
    assert_eq!(merged.url, receiver.url("/dynamic"));
    assert_eq!(merged.label, "dynamic:session_title:Grok OSS");
    let static_route = config
        .resolve("sess-other", "Grok OSS")
        .expect("static resolve unchanged");
    assert_eq!(static_route.url, receiver.url("/static"));

    let line = event_line("sess-other", "Grok OSS", "turn-1", "idle", unix_now_secs());
    ingest_lines(&running.ingest, format!("{line}\n"))
        .await
        .expect("ingest");
    assert!(wait_until(WAIT, || receiver.requests().len() == 1).await);
    assert_eq!(receiver.requests()[0].path, "/dynamic");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn session_id_still_wins_over_dynamic_title() {
    let dir = TempDir::new("id-wins").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let state = dir.path().join("state");
    let config = with_prefixes(
        relay_config(
            &state,
            vec![id_route("sess-9", receiver.url("/static-id"))],
            None,
        ),
        loopback_prefixes(),
    );
    let running = start_admin_relay(
        config.clone(),
        dir.path().join("ingest.sock"),
        dir.path().join("admin.sock"),
        None,
        None,
    )
    .await;
    admin_rpc(
        &running.admin,
        &add_title_json("Grok OSS", &receiver.url("/dynamic-title")),
    )
    .await
    .expect("add title");
    admin_rpc(
        &running.admin,
        &add_id_json("sess-dyn", &receiver.url("/dynamic-id")),
    )
    .await
    .expect("add id");
    let table = DynamicTable::load(&state).expect("load");
    let by_static_id = resolve_merged(&config, &table, "sess-9", "Grok OSS").expect("static id");
    assert_eq!(by_static_id.url, receiver.url("/static-id"));
    let by_dyn_id = resolve_merged(&config, &table, "sess-dyn", "Grok OSS").expect("dynamic id");
    assert_eq!(by_dyn_id.url, receiver.url("/dynamic-id"));

    let now = unix_now_secs();
    let static_id_line = event_line("sess-9", "Grok OSS", "turn-1", "idle", now);
    let dyn_id_line = event_line("sess-dyn", "Grok OSS", "turn-1", "idle", now);
    ingest_lines(
        &running.ingest,
        format!("{static_id_line}\n{dyn_id_line}\n"),
    )
    .await
    .expect("ingest");
    assert!(wait_until(WAIT, || receiver.requests().len() == 2).await);
    let mut paths: Vec<String> = receiver.requests().into_iter().map(|r| r.path).collect();
    paths.sort();
    assert_eq!(
        paths,
        vec!["/dynamic-id".to_string(), "/static-id".to_string()]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn per_route_secret_signs_delivery() {
    let dir = TempDir::new("secret").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let state = dir.path().join("state");
    let config = with_prefixes(relay_config(&state, Vec::new(), None), loopback_prefixes());
    let running = start_admin_relay(
        config,
        dir.path().join("ingest.sock"),
        dir.path().join("admin.sock"),
        None,
        None,
    )
    .await;
    admin_rpc(
        &running.admin,
        &add_title_secret_json("Grok OSS", &receiver.url("/hook"), PER_ROUTE_SECRET),
    )
    .await
    .expect("add");
    let line = event_line("sess-1", "Grok OSS", "turn-1", "idle", unix_now_secs());
    ingest_lines(&running.ingest, format!("{line}\n"))
        .await
        .expect("ingest");
    assert!(wait_until(WAIT, || receiver.requests().len() == 1).await);
    let request = &receiver.requests()[0];
    let route_key = SigningKey::from_file_contents(PER_ROUTE_SECRET.as_bytes()).expect("route key");
    assert_signed_with(request, &route_key);
    let shared = test_key().expect("shared");
    let header = request.header(SIGNATURE_HEADER).expect("header");
    let now = u64::try_from(unix_now_secs()).expect("clock");
    assert!(!verify_signature_header(
        &shared,
        header,
        &request.body,
        now,
        300
    ));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn per_route_secret_shorter_than_32_rejected() {
    assert_eq!(MIN_ROTATED_KEY_BYTES, 32);
    assert_eq!(MAX_KEY_FILE_BYTES, 4_096);
    assert!(
        PER_ROUTE_SECRET.trim_end().len() >= MIN_ROTATED_KEY_BYTES,
        "valid fixture must meet the rotated-key floor"
    );
    assert!(
        u64::try_from(PER_ROUTE_SECRET.trim_end().len()).unwrap_or(u64::MAX) <= MAX_KEY_FILE_BYTES
    );
    assert_eq!(SHORT_PER_ROUTE_SECRET.len(), MIN_ROTATED_KEY_BYTES - 1);
    assert_eq!(
        SHORT_PER_ROUTE_SECRET.trim_end().len(),
        MIN_ROTATED_KEY_BYTES - 1
    );

    let dir = TempDir::new("short-secret").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let state = dir.path().join("state");
    let config = with_prefixes(relay_config(&state, Vec::new(), None), loopback_prefixes());
    let running = start_admin_relay(
        config,
        dir.path().join("ingest.sock"),
        dir.path().join("admin.sock"),
        None,
        None,
    )
    .await;
    let reply = admin_rpc(
        &running.admin,
        &add_title_secret_json("Grok OSS", &receiver.url("/hook"), SHORT_PER_ROUTE_SECRET),
    )
    .await
    .expect("rpc");
    assert_err(&reply, "schema");
    assert!(
        !routes_has_writes(&running.state),
        "secret shorter than 32 bytes after trim must not write under routes/"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn absent_per_route_secret_uses_shared_key() {
    let dir = TempDir::new("shared-key").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let state = dir.path().join("state");
    let config = with_prefixes(relay_config(&state, Vec::new(), None), loopback_prefixes());
    let running = start_admin_relay(
        config,
        dir.path().join("ingest.sock"),
        dir.path().join("admin.sock"),
        None,
        None,
    )
    .await;
    admin_rpc(
        &running.admin,
        &add_title_json("Grok OSS", &receiver.url("/hook")),
    )
    .await
    .expect("add");
    let line = event_line("sess-1", "Grok OSS", "turn-1", "idle", unix_now_secs());
    ingest_lines(&running.ingest, format!("{line}\n"))
        .await
        .expect("ingest");
    assert!(wait_until(WAIT, || receiver.requests().len() == 1).await);
    assert_signed_with(&receiver.requests()[0], &test_key().expect("shared"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn route_set_secret_replaces_hmac_without_url_rewrite() {
    let dir = TempDir::new("set-secret").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let state = dir.path().join("state");
    let url = receiver.url("/hook");
    let config = with_prefixes(relay_config(&state, Vec::new(), None), loopback_prefixes());
    let running = start_admin_relay(
        config,
        dir.path().join("ingest.sock"),
        dir.path().join("admin.sock"),
        None,
        None,
    )
    .await;
    admin_rpc(
        &running.admin,
        &add_title_secret_json("Grok OSS", &url, PER_ROUTE_SECRET),
    )
    .await
    .expect("add");

    let first = event_line("sess-1", "Grok OSS", "turn-1", "idle", unix_now_secs());
    ingest_lines(&running.ingest, format!("{first}\n"))
        .await
        .expect("ingest");
    assert!(wait_until(WAIT, || receiver.requests().len() == 1).await);
    let old_key = SigningKey::from_file_contents(PER_ROUTE_SECRET.as_bytes()).expect("old key");
    assert_signed_with(&receiver.requests()[0], &old_key);

    let admin = running.admin.to_str().expect("utf8");
    let argv = [
        "route",
        "set-secret",
        "--session-title",
        "Grok OSS",
        "--secret-stdin",
        "--admin-socket",
        admin,
    ];
    for arg in argv {
        assert!(
            !arg.contains(SET_SECRET) && !arg.contains(PER_ROUTE_SECRET),
            "secret must not appear on argv"
        );
    }
    let mut child = Command::new(bin())
        .args(argv)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("cli set-secret");
    child
        .stdin
        .as_mut()
        .expect("stdin")
        .write_all(SET_SECRET.as_bytes())
        .expect("write secret");
    let out = child.wait_with_output().expect("wait set-secret");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "set-secret must succeed: stdout={stdout} stderr={stderr}"
    );
    assert!(
        !stdout.contains(SET_SECRET)
            && !stderr.contains(SET_SECRET)
            && !stdout.contains(PER_ROUTE_SECRET)
            && !stderr.contains(PER_ROUTE_SECRET),
        "CLI set-secret must not print secrets"
    );

    let listed = admin_rpc(&running.admin, &json!({"op": "list"}).to_string())
        .await
        .expect("list");
    assert_ok_op(&listed, "list");
    let dump = listed.to_string();
    assert!(
        !dump.contains(SET_SECRET) && !dump.contains(PER_ROUTE_SECRET),
        "list JSON must not print secrets"
    );
    let routes = listed
        .get("routes")
        .and_then(Value::as_array)
        .expect("routes array");
    assert_eq!(routes.len(), 1);
    assert_eq!(
        routes[0].get("url").and_then(Value::as_str),
        Some(url.as_str()),
        "set-secret must not rewrite the URL"
    );
    assert_eq!(routes[0].get("has_secret"), Some(&Value::Bool(true)));
    assert!(routes[0].get("secret").is_none());

    let persisted = fs::read_to_string(dynamic_json(&state)).expect("json");
    assert!(
        !persisted.contains(SET_SECRET)
            && !persisted.contains(PER_ROUTE_SECRET)
            && !persisted.contains("\"secret\""),
        "durable JSON must not store a secret field"
    );

    let list_cli = Command::new(bin())
        .args(["route", "list", "--admin-socket", admin])
        .output()
        .expect("cli list");
    let list_out = String::from_utf8_lossy(&list_cli.stdout);
    let list_err = String::from_utf8_lossy(&list_cli.stderr);
    assert!(
        !list_out.contains(SET_SECRET)
            && !list_err.contains(SET_SECRET)
            && !list_out.contains(PER_ROUTE_SECRET)
            && !list_err.contains(PER_ROUTE_SECRET),
        "CLI list must omit secrets after set-secret"
    );

    let second = event_line("sess-1", "Grok OSS", "turn-2", "idle", unix_now_secs());
    ingest_lines(&running.ingest, format!("{second}\n"))
        .await
        .expect("ingest");
    assert!(wait_until(WAIT, || receiver.requests().len() == 2).await);
    let request = &receiver.requests()[1];
    assert_eq!(request.path, "/hook");
    let new_key = SigningKey::from_file_contents(SET_SECRET.as_bytes()).expect("new key");
    assert_signed_with(request, &new_key);
    let header = request.header(SIGNATURE_HEADER).expect("header");
    let now = u64::try_from(unix_now_secs()).expect("clock");
    assert!(!verify_signature_header(
        &old_key,
        header,
        &request.body,
        now,
        300
    ));
    assert!(!verify_signature_header(
        &test_key().expect("shared"),
        header,
        &request.body,
        now,
        300
    ));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn route_list_omits_secrets() {
    let dir = TempDir::new("list").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let state = dir.path().join("state");
    let url = receiver.url("/hook");
    let config = with_prefixes(relay_config(&state, Vec::new(), None), loopback_prefixes());
    let running = start_admin_relay(
        config,
        dir.path().join("ingest.sock"),
        dir.path().join("admin.sock"),
        None,
        None,
    )
    .await;
    admin_rpc(
        &running.admin,
        &add_title_secret_json("Grok OSS", &url, PER_ROUTE_SECRET),
    )
    .await
    .expect("add");
    let listed = admin_rpc(&running.admin, &json!({"op": "list"}).to_string())
        .await
        .expect("list");
    assert_ok_op(&listed, "list");
    let dump = listed.to_string();
    assert!(
        !dump.contains(PER_ROUTE_SECRET),
        "list JSON must not print secrets"
    );
    let routes = listed
        .get("routes")
        .and_then(Value::as_array)
        .expect("routes array");
    assert_eq!(routes.len(), 1);
    assert_eq!(
        routes[0].get("kind").and_then(Value::as_str),
        Some("session_title")
    );
    assert_eq!(
        routes[0].get("key").and_then(Value::as_str),
        Some("Grok OSS")
    );
    assert_eq!(
        routes[0].get("url").and_then(Value::as_str),
        Some(url.as_str())
    );
    assert_eq!(routes[0].get("has_secret"), Some(&Value::Bool(true)));
    assert!(routes[0].get("secret").is_none());

    let out = Command::new(bin())
        .args([
            "route",
            "list",
            "--admin-socket",
            running.admin.to_str().expect("utf8"),
        ])
        .output()
        .expect("cli list");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stdout.contains(PER_ROUTE_SECRET) && !stderr.contains(PER_ROUTE_SECRET),
        "CLI list must not print secrets"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn dynamic_routes_dir_mode_0700_file_mode_0600() {
    let dir = TempDir::new("modes").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let state = dir.path().join("state");
    let config = with_prefixes(relay_config(&state, Vec::new(), None), loopback_prefixes());
    let running = start_admin_relay(
        config,
        dir.path().join("ingest.sock"),
        dir.path().join("admin.sock"),
        None,
        None,
    )
    .await;
    admin_rpc(
        &running.admin,
        &add_title_secret_json("Grok OSS", &receiver.url("/hook"), PER_ROUTE_SECRET),
    )
    .await
    .expect("add");
    assert_eq!(mode_of(&routes_dir(&state)), 0o700);
    assert_eq!(mode_of(&dynamic_json(&state)), 0o600);
    assert_eq!(mode_of(&secrets_dir(&state)), 0o700);
    let mut secret_files = fs::read_dir(secrets_dir(&state))
        .expect("secrets")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect::<Vec<_>>();
    assert_eq!(secret_files.len(), 1);
    assert_eq!(mode_of(&secret_files.remove(0)), 0o600);
    let persisted = fs::read_to_string(dynamic_json(&state)).expect("json");
    assert!(
        !persisted.contains(PER_ROUTE_SECRET) && !persisted.contains("\"secret\""),
        "durable JSON must not store a secret field"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn corrupt_dynamic_state_keeps_static_and_refuses_writes() {
    let dir = TempDir::new("corrupt").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let state = dir.path().join("state");
    fs::create_dir_all(routes_dir(&state)).expect("routes");
    let bad = dynamic_json(&state);
    fs::write(&bad, "{\"version\":99,\"routes\":[]}\n").expect("corrupt");
    let original = fs::read(&bad).expect("read");

    let config = with_prefixes(
        relay_config(
            &state,
            vec![title_route("Server", receiver.url("/static"))],
            None,
        ),
        loopback_prefixes(),
    );
    let table = DynamicTable::load(&state).expect("corrupt load keeps static");
    let merged = resolve_merged(&config, &table, "sess-1", "Server").expect("static still works");
    assert_eq!(merged.url, receiver.url("/static"));

    let running = start_admin_relay(
        config,
        dir.path().join("ingest.sock"),
        dir.path().join("admin.sock"),
        None,
        None,
    )
    .await;
    let line = event_line("sess-1", "Server", "turn-1", "idle", unix_now_secs());
    ingest_lines(&running.ingest, format!("{line}\n"))
        .await
        .expect("ingest");
    assert!(wait_until(WAIT, || receiver.requests().len() == 1).await);
    assert_eq!(receiver.requests()[0].path, "/static");

    let add = admin_rpc(
        &running.admin,
        &add_title_json("Grok OSS", &receiver.url("/dynamic")),
    )
    .await
    .expect("rpc");
    assert_err(&add, "corrupt-state");
    assert_eq!(fs::read(&bad).expect("still there"), original);
}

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
        let dir = pg_temp_dir(label);
        let data = dir.join("data");
        let sock = pg_short_sock_dir();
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
        let initdb = pg_which("initdb").expect("initdb must be on PATH (PostgreSQL 18)");
        let postgres = pg_which("postgres").expect("postgres must be on PATH (PostgreSQL 18)");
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
        let port = pg_free_port();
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

fn pg_temp_dir(label: &str) -> PathBuf {
    let seq = CLI_PG_DATA_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut p = std::env::temp_dir();
    p.push(format!(
        "bus-cli-pg-{}-{}-{}",
        label,
        std::process::id(),
        seq
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

fn pg_short_sock_dir() -> PathBuf {
    let n = CLI_PG_SOCK_SEQ.fetch_add(1, Ordering::Relaxed);
    let p = PathBuf::from(format!("/tmp/dr{}s{}", std::process::id(), n));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

fn pg_free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn pg_which(bin: &str) -> Option<PathBuf> {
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
