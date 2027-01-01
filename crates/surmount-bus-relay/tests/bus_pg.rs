//! Named dest contracts for PostgreSQL 18 bus store and per-host Ed25519.
//! Dest PATH must include PostgreSQL 18 `initdb` and `postgres`.

use std::fs;
use std::net::TcpListener;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Barrier, mpsc};
use std::thread;
use std::time::Duration;

use postgres::{Client, NoTls};
use surmount_bus_relay::dynamic::{DynamicTable, RouteKey};
use surmount_bus_relay::ed25519::{HostSigningKey, PublicKeyRegistry, VerifyError, verify};
use surmount_bus_relay::event::{Event, EventKind};
use surmount_bus_relay::pg::{DEDUPE_WINDOW_MS, EventState, MAX_RETRY_MS, PgStore};
use surmount_bus_relay::resolve_merged;
use surmount_bus_relay::signature::{SigningKey, signature_header, verify_signature_header};
use surmount_bus_relay::store::{Admission, QueuedRecord, Store, key_digest};
use surmount_bus_relay::testing::relay_config;

const SECRET_CANARY: &str = "hmac-secret-must-not-import-9f3c";
/// Synthetic per-route HMAC. Restricted file on disk, never a PostgreSQL column.
const JSON_PG_HMAC_SECRET: &str = "per-route-json-pg-hmac-secret-32b";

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
        // Unix socket path must stay under sun_path (108). Keep it on /tmp.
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

    fn conninfo(&self) -> String {
        format!(
            "host={} port={} user={} dbname={}",
            self.sock.display(),
            self.port,
            self.user,
            self.dbname
        )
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

fn temp_dir(label: &str) -> PathBuf {
    let seq = DATA_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut p = std::env::temp_dir();
    p.push(format!("bus-pg-{}-{}-{}", label, std::process::id(), seq));
    fs::create_dir_all(&p).unwrap();
    p
}

fn short_sock_dir() -> PathBuf {
    let n = SOCK_SEQ.fetch_add(1, Ordering::Relaxed);
    let p = PathBuf::from(format!("/tmp/b{}s{}", std::process::id(), n));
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

fn open_store() -> (PgCluster, PgStore) {
    let cluster = PgCluster::start("bus");
    let store = PgStore::connect(&cluster.conninfo()).expect("PgStore::connect");
    (cluster, store)
}

fn event(dedupe: &str, session: &str, title: &str, body: &str) -> Event {
    Event {
        session_id: session.to_string(),
        session_title: title.to_string(),
        kind: EventKind::Idle,
        turn_id: "t1".to_string(),
        ts_unix: 1_700_000_000,
        dedupe_key: dedupe.to_string(),
        raw: body.to_string(),
    }
}

fn write_queue(root: &Path, rec: &QueuedRecord) {
    let path = root
        .join("queue")
        .join(format!("{}.json", key_digest(&rec.dedupe_key)));
    fs::write(path, serde_json::to_vec(rec).unwrap()).unwrap();
}

fn write_dead(root: &Path, rec: &QueuedRecord) {
    let path = root
        .join("dead")
        .join(format!("{}.json", key_digest(&rec.dedupe_key)));
    fs::write(path, serde_json::to_vec(rec).unwrap()).unwrap();
}

fn write_seen(root: &Path, key: &str, first_seen_unix_ms: i64) {
    let path = root.join("seen").join(key_digest(key));
    fs::write(path, format!("{first_seen_unix_ms}\n{key}\n")).unwrap();
}

fn record(
    key: &str,
    session: &str,
    title: &str,
    body: &str,
    first: i64,
    attempts: u32,
) -> QueuedRecord {
    QueuedRecord {
        dedupe_key: key.to_string(),
        session_id: session.to_string(),
        session_title: title.to_string(),
        body: body.to_string(),
        first_seen_unix_ms: first,
        attempts,
        next_attempt_unix_ms: first,
    }
}

#[test]
fn bus_admit_is_transactional() {
    let (_cluster, mut store) = open_store();
    let ok = event("k-ok", "sess-ok", "Title", "{\"v\":1}");
    match store.admit(&ok, 1_000).unwrap() {
        Admission::Queued(queued) => assert_eq!(queued.dedupe_key, "k-ok"),
        Admission::Duplicate => panic!("first admit must queue"),
    }
    assert_eq!(store.get_seen("k-ok").unwrap(), Some(1_000));
    let queued = store.get_event("k-ok").unwrap().expect("event row");
    assert_eq!(queued.record.body, "{\"v\":1}");
    assert_eq!(queued.state, EventState::Pending);
    assert!(!queued.id.is_empty());

    store
        .batch_execute(
            r#"
            CREATE FUNCTION bus.fail_events() RETURNS trigger AS $$
            BEGIN
              RAISE EXCEPTION 'injected admission crash';
            END;
            $$ LANGUAGE plpgsql;
            CREATE TRIGGER fail_events BEFORE INSERT ON bus.events
            FOR EACH ROW EXECUTE FUNCTION bus.fail_events();
            "#,
        )
        .unwrap();
    let crash = event("k-crash", "sess-crash", "Title", "{\"v\":1,\"crash\":true}");
    let err = store.admit(&crash, 2_000).unwrap_err();
    assert!(
        err.to_string().contains("injected admission crash"),
        "admit error must be the injected crash, got {err}"
    );
    assert_eq!(store.get_seen("k-crash").unwrap(), None);
    assert!(store.get_event("k-crash").unwrap().is_none());
    assert_eq!(store.get_seen("k-ok").unwrap(), Some(1_000));

    store
        .batch_execute("DROP TRIGGER fail_events ON bus.events; DROP FUNCTION bus.fail_events();")
        .unwrap();
    match store.admit(&crash, 2_000).unwrap() {
        Admission::Queued(_) => {}
        Admission::Duplicate => panic!("crash key must admit after trigger drop"),
    }
    assert_eq!(store.get_seen("k-crash").unwrap(), Some(2_000));
    assert!(store.get_event("k-crash").unwrap().is_some());
}

#[test]
fn bus_dedupe_seven_days() {
    let (_cluster, mut store) = open_store();
    let ev = event("k-dup", "sess-dup", "Title", "body-dup");
    assert!(matches!(store.admit(&ev, 0).unwrap(), Admission::Queued(_)));
    assert!(matches!(
        store.admit(&ev, DEDUPE_WINDOW_MS - 1).unwrap(),
        Admission::Duplicate
    ));
    assert_eq!(store.get_seen("k-dup").unwrap(), Some(0));
    assert_eq!(store.count_events().unwrap(), 1);

    match store.admit(&ev, DEDUPE_WINDOW_MS).unwrap() {
        Admission::Queued(queued) => {
            assert_eq!(queued.first_seen_unix_ms, DEDUPE_WINDOW_MS);
        }
        Admission::Duplicate => panic!("after seven days the same key must be accepted"),
    }
    assert_eq!(store.get_seen("k-dup").unwrap(), Some(DEDUPE_WINDOW_MS));
    let row = store.get_event("k-dup").unwrap().expect("new window event");
    assert_eq!(row.record.first_seen_unix_ms, DEDUPE_WINDOW_MS);
}

#[test]
fn bus_retry_twenty_four_hours() {
    let (_cluster, mut store) = open_store();
    let ev = event("k-retry", "sess-retry", "Title", "body-retry");
    store.admit(&ev, 1_000).unwrap();
    assert_eq!(
        store
            .expire_retries(1_000 + MAX_RETRY_MS - 1, MAX_RETRY_MS)
            .unwrap(),
        0
    );
    let still = store.get_event("k-retry").unwrap().expect("still pending");
    assert_eq!(still.state, EventState::Pending);
    assert!(store.get_dead("k-retry").unwrap().is_none());

    assert_eq!(
        store
            .expire_retries(1_000 + MAX_RETRY_MS, MAX_RETRY_MS)
            .unwrap(),
        1
    );
    let dead = store.get_event("k-retry").unwrap().expect("dead event");
    assert_eq!(dead.state, EventState::Dead);
    let dead_row = store.get_dead("k-retry").unwrap().expect("dead table");
    assert_eq!(dead_row.record.first_seen_unix_ms, 1_000);
    assert_eq!(dead_row.failure_reason, "retry-window-exhausted");

    let host = temp_dir("import-age");
    let store_files = Store::open(&host).unwrap();
    drop(store_files);
    let aged = record("k-age", "sess-age", "Title", "body-age", 5_000, 7);
    write_queue(&host, &aged);
    write_seen(&host, "k-age", 5_000);
    store
        .import_all_directories(&[&host], 5_000 + 12 * 3_600_000)
        .unwrap();
    let imported = store.get_event("k-age").unwrap().expect("imported");
    assert_eq!(imported.record.first_seen_unix_ms, 5_000);
    assert_eq!(imported.record.attempts, 7);
    assert_eq!(imported.state, EventState::Pending);
    assert_eq!(
        store
            .expire_retries(5_000 + MAX_RETRY_MS, MAX_RETRY_MS)
            .unwrap(),
        1
    );
    let aged_dead = store.get_event("k-age").unwrap().expect("imported dead");
    assert_eq!(aged_dead.state, EventState::Dead);
    assert_eq!(aged_dead.record.first_seen_unix_ms, 5_000);
}

#[test]
fn bus_two_workers_claim_once() {
    let (_cluster, mut store) = open_store();
    let ev = event("k-claim", "sess-claim", "Title", "body-claim");
    store.admit(&ev, 10_000).unwrap();
    let conninfo = store.conninfo().to_string();
    drop(store);

    let barrier = Arc::new(Barrier::new(2));
    let (tx, rx) = mpsc::channel();
    for owner in ["w1", "w2"] {
        let conninfo = conninfo.clone();
        let barrier = Arc::clone(&barrier);
        let tx = tx.clone();
        thread::spawn(move || {
            let mut worker = PgStore::connect(&conninfo).expect("worker connect");
            barrier.wait();
            let got = worker.claim(owner, 10_000).expect("claim");
            tx.send((
                owner.to_string(),
                got.map(|row| (row.id, row.lease_owner, row.state)),
            ))
            .unwrap();
        });
    }
    drop(tx);
    let results: Vec<_> = rx.iter().collect();
    assert_eq!(results.len(), 2);
    let claimed: Vec<_> = results
        .iter()
        .filter_map(|(owner, row)| row.as_ref().map(|value| (owner.as_str(), value)))
        .collect();
    assert_eq!(
        claimed.len(),
        1,
        "exactly one worker must hold the lease: {results:?}"
    );
    let (owner, (id, lease_owner, state)) = claimed[0];
    assert_eq!(lease_owner.as_deref(), Some(owner));
    assert_eq!(*state, EventState::Leased);
    assert!(!id.is_empty());

    let mut check = PgStore::connect(&conninfo).unwrap();
    let none = check.claim("w3", 10_000).unwrap();
    assert!(none.is_none(), "a third worker must not take a live lease");
}

#[test]
fn bus_per_host_signature() {
    let host1 = HostSigningKey::generate().unwrap();
    let host2 = HostSigningKey::generate().unwrap();
    assert_ne!(host1.key_id(), host2.key_id());

    let mut registry = PublicKeyRegistry::new();
    registry
        .register(host1.key_id(), &host1.verifying_key_bytes())
        .unwrap();
    registry
        .register(host2.key_id(), &host2.verifying_key_bytes())
        .unwrap();

    let body = b"{\"v\":1,\"event\":\"idle\"}";
    let now = 1_700_000_000_u64;
    let h1 = host1.sign(now, body);
    let h2 = host2.sign(now, body);
    verify(&registry, &h1, body, now, 300).unwrap();
    verify(&registry, &h2, body, now, 300).unwrap();

    let mut swapped = h1.clone();
    swapped.key_id = host2.key_id().to_string();
    assert_eq!(
        verify(&registry, &swapped, body, now, 300).unwrap_err(),
        VerifyError::SwappedOrWrongKey
    );

    let mut unknown = h1.clone();
    unknown.key_id = "00".repeat(32);
    assert_eq!(
        verify(&registry, &unknown, body, now, 300).unwrap_err(),
        VerifyError::UnknownKey
    );

    let mut only_host1 = PublicKeyRegistry::new();
    only_host1
        .register(host1.key_id(), &host1.verifying_key_bytes())
        .unwrap();
    assert_eq!(
        verify(&only_host1, &h2, body, now, 300).unwrap_err(),
        VerifyError::UnknownKey
    );

    let tmp = temp_dir("ed25519-host");
    let path_a = tmp.join("host-a.ed25519");
    let path_b = tmp.join("host-b.ed25519");
    host1.write_to(&path_a).unwrap();
    host2.write_to(&path_b).unwrap();
    let loaded_a = HostSigningKey::load(&path_a).unwrap();
    assert_eq!(loaded_a.key_id(), host1.key_id());
    assert_ne!(path_a, path_b);
}

#[test]
fn bus_import_all_directories() {
    let (_cluster, mut store) = open_store();
    let host_a = temp_dir("host-a");
    let host_b = temp_dir("host-b");
    Store::open(&host_a).unwrap();
    Store::open(&host_b).unwrap();

    write_queue(
        &host_a,
        &record("event-a", "sess-a", "TitleA", "body-a", 2_000, 1),
    );
    write_seen(&host_a, "event-a", 2_000);
    write_dead(
        &host_a,
        &record("event-d", "sess-d", "TitleD", "body-d", 500, 9),
    );
    write_seen(&host_a, "event-d", 500);
    fs::create_dir_all(host_a.join("routes/secrets")).unwrap();
    fs::write(
        host_a.join("routes/dynamic-routes.json"),
        r#"{"version":1,"routes":[{"session_title":"Server","url":"https://example.com/a","secret":"hmac-secret-must-not-import-9f3c"}]}"#,
    )
    .unwrap();
    fs::write(host_a.join("routes/secrets/canary"), SECRET_CANARY).unwrap();
    fs::write(host_a.join("seen/notarealdigest"), "1500\n").unwrap();

    write_queue(
        &host_b,
        &record("event-a", "sess-a", "TitleA", "body-a", 1_000, 3),
    );
    write_seen(&host_b, "event-a", 1_000);
    write_queue(
        &host_b,
        &record("event-b", "sess-b", "TitleB", "body-b", 1_500, 0),
    );
    write_seen(&host_b, "event-b", 1_500);
    fs::create_dir_all(host_b.join("routes")).unwrap();
    fs::write(
        host_b.join("routes/dynamic-routes.json"),
        r#"{"version":1,"routes":[{"session_id":"sess-b","url":"https://example.com/b"}]}"#,
    )
    .unwrap();

    let first = store
        .import_all_directories(&[&host_a, &host_b], 10_000)
        .unwrap();
    assert_eq!(first.unmatched_seen, 1);

    let a = store.get_event("event-a").unwrap().expect("event-a");
    assert_eq!(a.record.first_seen_unix_ms, 1_000);
    assert_eq!(a.record.attempts, 3);
    assert_eq!(a.state, EventState::Pending);
    assert_eq!(store.get_seen("event-a").unwrap(), Some(1_000));

    let b = store.get_event("event-b").unwrap().expect("event-b");
    assert_eq!(b.record.first_seen_unix_ms, 1_500);
    assert_eq!(b.state, EventState::Pending);

    let d = store.get_event("event-d").unwrap().expect("event-d");
    assert_eq!(d.state, EventState::Dead);
    assert_eq!(d.record.first_seen_unix_ms, 500);
    assert_eq!(d.record.attempts, 9);
    assert!(store.get_dead("event-d").unwrap().is_some());

    let routes = store.list_routes().unwrap();
    assert_eq!(routes.len(), 2);
    assert!(routes.iter().any(|(kind, key, url)| kind == "session_title"
        && key == "Server"
        && url == "https://example.com/a"));
    assert!(routes.iter().any(|(kind, key, url)| kind == "session_id"
        && key == "sess-b"
        && url == "https://example.com/b"));
    let dump = format!("{routes:?}");
    assert!(
        !dump.contains(SECRET_CANARY),
        "dynamic_routes must not store HMAC secrets: {dump}"
    );
    assert_eq!(
        fs::read_to_string(host_a.join("routes/secrets/canary")).unwrap(),
        SECRET_CANARY
    );

    let seen = store.count_seen().unwrap();
    let events = store.count_events().unwrap();
    let dead = store.count_dead().unwrap();
    let n_routes = store.count_routes().unwrap();
    store
        .import_all_directories(&[&host_a, &host_b], 10_000)
        .unwrap();
    assert_eq!(store.count_seen().unwrap(), seen);
    assert_eq!(store.count_events().unwrap(), events);
    assert_eq!(store.count_dead().unwrap(), dead);
    assert_eq!(store.count_routes().unwrap(), n_routes);
}

#[test]
fn binary_and_route_cli_usage_mention_set_secret() {
    let bin = env!("CARGO_BIN_EXE_surmount-bus-relay");
    let out = Command::new(bin)
        .output()
        .expect("run surmount-bus-relay with no args");
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        combined.contains("set-secret"),
        "binary USAGE must name set-secret: {combined}"
    );

    let route = Command::new(bin)
        .arg("route")
        .output()
        .expect("run surmount-bus-relay route with no subcommand");
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&route.stdout),
        String::from_utf8_lossy(&route.stderr)
    );
    assert!(
        combined.contains("set-secret"),
        "route_cli USAGE must name set-secret: {combined}"
    );
}

#[test]
fn dynamic_routes_survive_json_file_delete_on_postgres() {
    let (_cluster, mut store) = open_store();
    let conninfo = store.conninfo().to_string();
    let state = temp_dir("json-pg");
    let url = "https://example.com/json-pg-hook";
    let prefixes = [String::from("https://example.com/")];
    let json_path = state.join("routes").join("dynamic-routes.json");

    let mut table = DynamicTable::load_postgres(&state, &mut store).expect("load_postgres");
    table
        .add(
            RouteKey::SessionTitle("JsonPgSurvive".to_string()),
            url.to_string(),
            Some(JSON_PG_HMAC_SECRET.as_bytes()),
            false,
            &prefixes,
        )
        .expect("add persists to postgres and a restricted secret file");

    let pg_rows = store.list_routes().expect("list_routes after persist");
    let dump = format!("{pg_rows:?}");
    assert!(
        !dump.contains(JSON_PG_HMAC_SECRET),
        "bus.dynamic_routes must not store HMAC secrets"
    );
    assert!(
        pg_rows
            .iter()
            .any(|(kind, key, row_url)| kind == "session_title"
                && key == "JsonPgSurvive"
                && row_url == url),
        "postgres must hold the route URL after persist: {dump}"
    );

    let secrets_dir = state.join("routes").join("secrets");
    let secret_files: Vec<_> = fs::read_dir(&secrets_dir)
        .expect("secrets dir")
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name();
            let name = name.to_str()?;
            if name.starts_with('.') {
                None
            } else {
                Some(entry.path())
            }
        })
        .collect();
    assert_eq!(
        secret_files.len(),
        1,
        "one restricted per-route secret file"
    );
    let mode = fs::metadata(&secret_files[0]).expect("secret meta").mode() & 0o777;
    assert_eq!(mode, 0o600, "per-route HMAC file must be 0600");

    if json_path.exists() {
        fs::remove_file(&json_path).expect("delete leftover dynamic-routes.json");
    }
    assert!(
        !json_path.exists(),
        "dynamic-routes.json must stay absent after delete"
    );

    let mut store2 = PgStore::connect(&conninfo).expect("reconnect same conninfo");
    let reloaded = DynamicTable::load_postgres(&state, &mut store2).expect("load_postgres again");
    assert!(
        !json_path.exists(),
        "load_postgres must not recreate dynamic-routes.json"
    );

    let static_cfg = relay_config(&state, Vec::new(), None);
    let resolved = resolve_merged(&static_cfg, &reloaded, "", "JsonPgSurvive")
        .expect("route URL must survive json delete");
    assert_eq!(resolved.url, url);

    let per_route = SigningKey::from_file_contents(JSON_PG_HMAC_SECRET.as_bytes())
        .expect("per-route signing key");
    let body = b"{\"v\":1,\"event\":\"idle\"}";
    let now = 1_700_000_000_u64;
    let header = signature_header(
        resolved
            .signing_key
            .as_ref()
            .expect("per-route HMAC loaded"),
        now,
        body,
    );
    assert!(
        verify_signature_header(&per_route, &header, body, now, 300),
        "HMAC must still use the per-route secret after json delete"
    );
}
