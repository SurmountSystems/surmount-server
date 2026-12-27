//! Contract: delivery to a local mock receiver. Signed raw body, route
//! precedence (session_id, then session_title, then fallback, else drop),
//! retry with backoff, dead after the retry window, resume after restart,
//! and parallel deliveries.

use std::collections::BTreeSet;
use std::time::Duration;

use surmount_bus_relay::config::{RelayConfig, check_url};
use surmount_bus_relay::event::validate_line;
use surmount_bus_relay::relay::backoff_delay_ms;
use surmount_bus_relay::signature::{SIGNATURE_HEADER, verify_signature_header};
use surmount_bus_relay::store::Store;
use surmount_bus_relay::testing::{
    MockReceiver, ReceivedRequest, TempDir, event_line, id_route, ingest_lines, relay_config,
    start_relay, test_key, title_route, wait_until,
};
use surmount_bus_relay::time::{unix_now_millis, unix_now_secs};

const WAIT: Duration = Duration::from_secs(10);

fn assert_signed(request: &ReceivedRequest) {
    let header = request.header(SIGNATURE_HEADER).expect("signature header");
    assert!(header.starts_with("t=") && header.contains(",v1="));
    let now = u64::try_from(unix_now_secs()).expect("clock after 1970");
    let key = test_key().expect("key");
    assert!(verify_signature_header(
        &key,
        header,
        &request.body,
        now,
        300
    ));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn delivers_signed_raw_body_to_the_title_route() {
    let dir = TempDir::new("deliver").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let config = relay_config(
        &dir.path().join("state"),
        vec![title_route("Server", receiver.url("/hook"))],
        None,
    );
    let socket = dir.path().join("ingest.sock");
    let relay = start_relay(config, test_key().expect("key"), &socket)
        .await
        .expect("relay");
    let line = event_line("sess-1", "Server", "turn-1", "plan_ready", unix_now_secs());
    let (replies, _) = ingest_lines(&socket, format!("{line}\n"))
        .await
        .expect("ingest");
    assert_eq!(replies, vec!["ok sess-1:turn-1:plan_ready"]);

    assert!(wait_until(WAIT, || receiver.requests().len() == 1).await);
    let request = receiver.requests().remove(0);
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, "/hook");
    assert_eq!(request.header("content-type"), Some("application/json"));
    assert_eq!(request.body, line.as_bytes());
    assert_signed(&request);

    let key = "sess-1:turn-1:plan_ready";
    assert!(wait_until(WAIT, || !relay.store().queue_path(key).exists()).await);
    assert!(relay.store().seen_path(key).is_file());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn session_id_route_wins_over_title_route() {
    let dir = TempDir::new("route-id").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let config = relay_config(
        &dir.path().join("state"),
        vec![
            title_route("Server", receiver.url("/by-title")),
            id_route("sess-9", receiver.url("/by-id")),
        ],
        Some(receiver.url("/fallback")),
    );
    let socket = dir.path().join("ingest.sock");
    let _relay = start_relay(config, test_key().expect("key"), &socket)
        .await
        .expect("relay");
    let now = unix_now_secs();
    let by_id = event_line("sess-9", "Server", "turn-1", "idle", now);
    let by_title = event_line("sess-1", "Server", "turn-1", "idle", now);
    let fallback = event_line("sess-2", "Chief of Staff", "turn-1", "idle", now);
    let (replies, _) = ingest_lines(&socket, format!("{by_id}\n{by_title}\n{fallback}\n"))
        .await
        .expect("ingest");
    assert_eq!(replies.len(), 3);
    assert!(wait_until(WAIT, || receiver.requests().len() == 3).await);
    let mut routed: Vec<(String, Vec<u8>)> = receiver
        .requests()
        .into_iter()
        .map(|request| (request.path, request.body))
        .collect();
    routed.sort();
    assert_eq!(
        routed,
        vec![
            ("/by-id".to_string(), by_id.into_bytes()),
            ("/by-title".to_string(), by_title.into_bytes()),
            ("/fallback".to_string(), fallback.into_bytes()),
        ]
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn unrouted_event_without_fallback_is_dropped() {
    let dir = TempDir::new("route-drop").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let config = relay_config(
        &dir.path().join("state"),
        vec![title_route("Server", receiver.url("/hook"))],
        None,
    );
    let socket = dir.path().join("ingest.sock");
    let relay = start_relay(config, test_key().expect("key"), &socket)
        .await
        .expect("relay");
    let line = event_line("sess-3", "Elsewhere", "turn-1", "idle", unix_now_secs());
    let (replies, _) = ingest_lines(&socket, format!("{line}\n"))
        .await
        .expect("ingest");
    assert_eq!(replies, vec!["ok sess-3:turn-1:idle"]);
    let key = "sess-3:turn-1:idle";
    assert!(wait_until(WAIT, || !relay.store().queue_path(key).exists()).await);
    assert!(!relay.store().dead_path(key).exists());
    assert!(receiver.requests().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn retries_with_backoff_then_delivers() {
    let dir = TempDir::new("retry").expect("temp dir");
    let receiver = MockReceiver::start(vec![500, 503], 200).expect("receiver");
    let config = relay_config(
        &dir.path().join("state"),
        vec![title_route("Server", receiver.url("/hook"))],
        None,
    );
    let socket = dir.path().join("ingest.sock");
    let relay = start_relay(config, test_key().expect("key"), &socket)
        .await
        .expect("relay");
    let line = event_line(
        "sess-1",
        "Server",
        "turn-1",
        "pending_approval",
        unix_now_secs(),
    );
    ingest_lines(&socket, format!("{line}\n"))
        .await
        .expect("ingest");
    let key = "sess-1:turn-1:pending_approval";
    assert!(wait_until(WAIT, || !relay.store().queue_path(key).exists()).await);
    let requests = receiver.requests();
    assert_eq!(requests.len(), 3);
    for request in &requests {
        assert_eq!(request.body, line.as_bytes());
        assert_signed(request);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gives_up_after_the_retry_window_and_records_dead() {
    let dir = TempDir::new("dead").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 500).expect("receiver");
    let mut config = relay_config(
        &dir.path().join("state"),
        vec![title_route("Server", receiver.url("/hook"))],
        None,
    );
    // Window must outlast one loopback POST under a loaded sandbox. 300 ms
    // expired during the first POST, so attempt 1 was already Dead.
    config.max_retry_ms = 2_000;
    config.retry_base_ms = 50;
    config.retry_cap_ms = 100;
    let socket = dir.path().join("ingest.sock");
    let relay = start_relay(config, test_key().expect("key"), &socket)
        .await
        .expect("relay");
    let line = event_line("sess-1", "Server", "turn-1", "session_end", unix_now_secs());
    ingest_lines(&socket, format!("{line}\n"))
        .await
        .expect("ingest");
    let key = "sess-1:turn-1:session_end";
    assert!(wait_until(WAIT, || relay.store().dead_path(key).is_file()).await);
    assert!(!relay.store().queue_path(key).exists());
    assert!(receiver.requests().len() >= 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn queued_records_resume_after_restart() {
    let dir = TempDir::new("resume").expect("temp dir");
    let state = dir.path().join("state");
    let receiver = MockReceiver::start(Vec::new(), 200).expect("receiver");
    let now = unix_now_secs();
    let line = event_line("sess-1", "Server", "turn-1", "idle", now);
    {
        // Acked before a crash: queued on disk, never delivered.
        let store = Store::open(&state).expect("open");
        let event = validate_line(&line, now).expect("valid");
        store.admit(&event, unix_now_millis()).expect("admit");
    }
    let config = relay_config(
        &state,
        vec![title_route("Server", receiver.url("/hook"))],
        None,
    );
    let socket = dir.path().join("ingest.sock");
    let relay = start_relay(config, test_key().expect("key"), &socket)
        .await
        .expect("relay");
    assert!(wait_until(WAIT, || receiver.requests().len() == 1).await);
    assert_eq!(receiver.requests()[0].body, line.as_bytes());
    let key = "sess-1:turn-1:idle";
    assert!(wait_until(WAIT, || !relay.store().queue_path(key).exists()).await);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn parallel_events_all_land_once() {
    let dir = TempDir::new("parallel").expect("temp dir");
    let receiver = MockReceiver::start(Vec::new(), 202).expect("receiver");
    let config = relay_config(
        &dir.path().join("state"),
        vec![title_route("Server", receiver.url("/hook"))],
        None,
    );
    let socket = dir.path().join("ingest.sock");
    let _relay = start_relay(config, test_key().expect("key"), &socket)
        .await
        .expect("relay");
    let now = unix_now_secs();
    let lines: Vec<String> = (0..16)
        .map(|turn| event_line("sess-1", "Server", &format!("turn-{turn}"), "idle", now))
        .collect();
    let input: String = lines.iter().map(|line| format!("{line}\n")).collect();
    let (replies, _) = ingest_lines(&socket, input).await.expect("ingest");
    assert!(replies.iter().all(|reply| reply.starts_with("ok ")));
    assert!(wait_until(WAIT, || receiver.requests().len() == 16).await);
    let bodies: BTreeSet<Vec<u8>> = receiver.requests().into_iter().map(|r| r.body).collect();
    let expected: BTreeSet<Vec<u8>> = lines.into_iter().map(String::into_bytes).collect();
    assert_eq!(bodies, expected);
}

#[test]
fn backoff_doubles_from_base_to_cap() {
    assert_eq!(backoff_delay_ms(0, 5_000, 3_600_000), 5_000);
    assert_eq!(backoff_delay_ms(1, 5_000, 3_600_000), 5_000);
    assert_eq!(backoff_delay_ms(2, 5_000, 3_600_000), 10_000);
    assert_eq!(backoff_delay_ms(3, 5_000, 3_600_000), 20_000);
    assert_eq!(backoff_delay_ms(10, 5_000, 3_600_000), 2_560_000);
    assert_eq!(backoff_delay_ms(11, 5_000, 3_600_000), 3_600_000);
    assert_eq!(backoff_delay_ms(u32::MAX, 5_000, 3_600_000), 3_600_000);
}

fn base_config() -> RelayConfig {
    relay_config(
        std::path::Path::new("/var/lib/surmount-bus-relay"),
        vec![title_route(
            "Server",
            "https://example.invalid/hook".to_string(),
        )],
        None,
    )
}

#[test]
fn config_validation_refuses_bad_routes_and_tuning() {
    base_config().validate().expect("base config is valid");
    let mut both = base_config();
    both.routes[0].session_id = Some("sess-1".to_string());
    assert!(both.validate().is_err());
    let mut neither = base_config();
    neither.routes[0].session_title = None;
    assert!(neither.validate().is_err());
    let mut plain_http = base_config();
    plain_http.routes[0].url = "http://example.invalid/hook".to_string();
    assert!(plain_http.validate().is_err());
    let mut fallback = base_config();
    fallback.fallback_url = Some("ftp://example.invalid".to_string());
    assert!(fallback.validate().is_err());
    let mut credential = base_config();
    credential.key_credential = "../key".to_string();
    assert!(credential.validate().is_err());
    let mut parallel = base_config();
    parallel.max_parallel_deliveries = 0;
    assert!(parallel.validate().is_err());
    let mut relative = base_config();
    relative.state_dir = "state".into();
    assert!(relative.validate().is_err());
    assert!(check_url("https://api2.cursor.sh/automations/webhook/x").is_ok());
    assert!(check_url("http://127.0.0.1:9/hook").is_ok());
    assert!(check_url("https://exa mple.invalid").is_err());
}

#[test]
fn config_json_from_nix_shape_parses() {
    let json = r#"{"routes":[{"session_id":null,"session_title":"Server","url":"https://example.invalid/hook"}],"fallback_url":null,"state_dir":"/var/lib/surmount-bus-relay","key_credential":"webhook-key","ed25519_credential":"ed25519-key","datastore":"postgresql","postgres":{"socket":"/run/postgresql","database":"surmount","schema":"bus","tables":{"seen":"bus.seen","events":"bus.events","dead":"bus.dead","dynamic_routes":"bus.dynamic_routes"}},"max_retry_ms":86400000,"retry_base_ms":5000,"retry_cap_ms":3600000,"max_parallel_deliveries":8,"request_timeout_ms":30000,"dynamic_url_prefixes":["https://api2.cursor.sh/automations/webhook/"]}"#;
    let config = RelayConfig::from_json(json).expect("Nix unit JSON parses");
    assert_eq!(config.datastore.as_deref(), Some("postgresql"));
    assert_eq!(config.ed25519_credential.as_deref(), Some("ed25519-key"));
    assert_eq!(config.key_credential, "webhook-key");
    let pg = config.postgres.as_ref().expect("postgres");
    assert_eq!(pg.socket, "/run/postgresql");
    assert_eq!(pg.database, "surmount");
    assert_eq!(pg.schema, "bus");
    assert_eq!(pg.tables.seen, "bus.seen");
    assert_eq!(pg.tables.events, "bus.events");
    assert_eq!(pg.tables.dead, "bus.dead");
    assert_eq!(pg.tables.dynamic_routes, "bus.dynamic_routes");
    assert!(pg.user.is_none());
    assert!(pg.port.is_none());
    let route = config
        .resolve("any-session", "Server")
        .expect("title route");
    assert_eq!(route.label, "session_title#0");
    assert!(config.resolve("any-session", "Other").is_none());
    assert!(RelayConfig::from_json(&json.replace("\"routes\"", "\"extra\":1,\"routes\"")).is_err());
}
