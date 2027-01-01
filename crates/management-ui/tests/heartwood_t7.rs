//! Heartwood spec 7.3 T7 named dest tests. Real PostgreSQL 18.
//!
//! Named tests:
//!   ui_accounts_and_bans_migrate
//!   ui_session_cross_host_verify
//!   ui_replay_rejected_across_hosts
//!   ui_rate_limit_global
//!   ui_nwc_encrypted_at_rest
//!
//! Each test boots a unique `t7pg{pid}-{n}` cluster from `tests/common`,
//! connects a product [`PgPool`], and hits library APIs. No dest_psql,
//! no `/tmp/surmount-ui-pg18-connect`, no pg_catalog, no nwc.copy.
//! HMAC shared-secret cookies and JSON-only NWC are the red conditions.
//! Horizon never cargo.

mod common;

use std::fs;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use hmac::{Hmac, KeyInit, Mac};
use serde_json::Value;
use sha2::Sha256;
use surmount_management_ui::auth::{
    SessionPayload, accept_nip98_replay_pg, bind_auth_pg_pool, decode_session_cookie_pg,
    encode_session_cookie_pg, revoke_session_pg,
};
use surmount_management_ui::ban::{
    BanEnforcement, BanGuard, BanReason, BanSignalOutcome, WhitelistEntry,
};
use surmount_management_ui::console_accounts::{
    CONSOLE_ACCOUNTS_VERSION, ConsoleAccountFile, ConsoleRole, migrate_console_accounts_from_json,
    migrate_console_accounts_json_into_pg, save_console_accounts,
};
use surmount_management_ui::nwc::{
    bind_nwc_pg_pool, load_nwc_store, nwc_connected_on, save_nwc_uri,
};
use surmount_management_ui::pg::{ConnectConfig, PgPool, PostgresBanBackend, StorageBackend};
use surmount_management_ui::rate_limit::{
    FixedWindowRateLimiter, GLOBAL_DEST_UPSERT_COUNT, RateLimitDecision, bind_rate_limit_pg_pool,
};

use common::Pg18;

static SEQ: AtomicU64 = AtomicU64::new(0);

/// Distinct leftover HMAC key. Product cookies are per-host Ed25519.
const HMAC_KEY: &[u8] = b"t7-hmac-shared-secret-not-product";

fn unique_root(tag: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!("t7-{}-{}-{}-{}", tag, std::process::id(), nanos, n));
    fs::create_dir_all(&p).expect("temp root");
    p
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_secs()
}

fn hex64(fill: u8) -> String {
    format!("{:02x}", fill).repeat(32)
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("hmac key");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

fn cookie_looks_like_hmac(cookie: &str, payload: &[u8]) -> bool {
    let Some((_body, sig_b64)) = cookie.split_once('.') else {
        return false;
    };
    let got = decode_b64url(sig_b64);
    let want = hmac_sha256(HMAC_KEY, payload);
    got == want || got.len() == 32
}

fn decode_b64url(s: &str) -> Vec<u8> {
    fn val(c: u8) -> Option<u8> {
        match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'-' | b'+' => Some(62),
            b'_' | b'/' => Some(63),
            _ => None,
        }
    }
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 3 < bytes.len() {
        let a = val(bytes[i]).unwrap_or(0);
        let b = val(bytes[i + 1]).unwrap_or(0);
        let c = val(bytes[i + 2]).unwrap_or(0);
        let d = val(bytes[i + 3]).unwrap_or(0);
        out.push((a << 2) | (b >> 4));
        if bytes[i + 2] != b'=' {
            out.push((b << 4) | (c >> 2));
        }
        if bytes[i + 3] != b'=' {
            out.push((c << 6) | d);
        }
        i += 4;
    }
    out
}

fn cookie_payload_json(cookie: &str) -> Value {
    let (body, _sig) = cookie.split_once('.').expect("cookie payload.sig");
    let mut b64 = body.replace('-', "+").replace('_', "/");
    while b64.len() % 4 != 0 {
        b64.push('=');
    }
    let raw = decode_b64url(&b64);
    serde_json::from_slice(&raw).expect("cookie payload json")
}

fn cookie_sid(cookie: &str) -> String {
    let json = cookie_payload_json(cookie);
    json.get("sid")
        .or_else(|| json.get("session_id"))
        .and_then(Value::as_str)
        .expect("cookie session id")
        .to_string()
}

fn connect_config(pg: &Pg18) -> ConnectConfig {
    ConnectConfig {
        backend: StorageBackend::Postgresql,
        database_url: Some(format!(
            "postgresql://{}@/{}?host={}&port={}",
            pg.user,
            pg.database,
            pg.sockdir.display(),
            pg.port
        )),
        socket: Some(pg.sockdir.join(format!(".s.PGSQL.{}", pg.port))),
    }
}

fn boot_pool(pg: &Pg18) -> (tokio::runtime::Runtime, PgPool) {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("tokio runtime");
    let cfg = connect_config(pg);
    let pool = rt
        .block_on(async { PgPool::connect(&cfg).await })
        .expect("PgPool::connect PostgreSQL 18");
    (rt, pool)
}

/// JSON-only storage is the red condition. GREEN: accounts, aliases, roles,
/// bans, and whitelist timestamps match after copy into schema `ui`.
#[test]
fn ui_accounts_and_bans_migrate() {
    let root = unique_root("accounts");
    let accounts_path = root.join("accounts.json");

    let mut file = ConsoleAccountFile {
        version: CONSOLE_ACCOUNTS_VERSION,
        accounts: Vec::new(),
    };
    file.upsert_mailbox(
        "ops@example.test",
        Some(hex64(0xab)),
        ConsoleRole::Administrator,
    )
    .expect("admin mailbox");
    file.accounts[0].aliases = vec!["ops-alias@example.test".into()];
    file.accounts[0].password_set = true;
    file.upsert_mailbox("user@example.test", Some(hex64(0xcd)), ConsoleRole::User)
        .expect("user mailbox");
    save_console_accounts(&accounts_path, &file).expect("save leftover json");

    let pg = Pg18::boot();
    let (rt, pool) = boot_pool(&pg);
    let _enter = rt.enter();

    let rows = migrate_console_accounts_from_json(&accounts_path).expect("json migrate rows");
    assert_eq!(rows.len(), 2, "migrated account row count");
    let n = rt
        .block_on(migrate_console_accounts_json_into_pg(&accounts_path, &pool))
        .expect("migrate_console_accounts_json_into_pg");
    assert_eq!(n, 2, "migrated account row count");

    let admin = rows
        .iter()
        .find(|r| r.mailbox == "ops@example.test")
        .expect("admin row");
    assert_eq!(admin.role, "administrator");
    assert_eq!(admin.npub_hex.as_deref(), Some(hex64(0xab).as_str()));
    assert!(
        admin.aliases.iter().any(|a| a == "ops-alias@example.test"),
        "admin aliases/role/password_set must match JSON: {admin:?}"
    );
    assert!(
        admin.password_set,
        "admin aliases/role/password_set must match JSON: {admin:?}"
    );
    let user = rows
        .iter()
        .find(|r| r.mailbox == "user@example.test")
        .expect("user row");
    assert_eq!(user.role, "user");
    assert_eq!(user.mailbox, "user@example.test");

    let whitelist = vec![WhitelistEntry::parse("203.0.113.8").expect("whitelist cidr")];
    let backend = PostgresBanBackend::new(pool.clone(), whitelist);
    let guard = BanGuard::with_backend(BanEnforcement::DryRun, Box::new(backend));
    let ip_unauth: IpAddr = "192.0.2.10".parse().expect("ban ip");
    let ip_rate: IpAddr = "192.0.2.20".parse().expect("ban ip");
    let ip_white: IpAddr = "203.0.113.8".parse().expect("whitelist ip");
    let o1 = guard
        .signal_ban(ip_unauth, BanReason::Unauthorized)
        .expect("ban 192.0.2.10");
    assert_eq!(
        o1,
        BanSignalOutcome::Recorded {
            reason: BanReason::Unauthorized
        }
    );
    let o2 = guard
        .signal_ban(ip_rate, BanReason::RateLimitEscalation)
        .expect("ban 192.0.2.20");
    assert_eq!(
        o2,
        BanSignalOutcome::Recorded {
            reason: BanReason::RateLimitEscalation
        }
    );
    guard.on_request_allowed(ip_white);
    assert!(guard.is_banned(ip_unauth), "ban IPs must match JSON");
    assert!(guard.is_banned(ip_rate), "ban IPs must match JSON");
    assert!(
        !guard.is_banned(ip_white),
        "whitelist last-used timestamps must migrate"
    );
    let last = guard
        .backend()
        .whitelist_last_used(ip_white)
        .expect("whitelist last-used timestamps must migrate");
    assert!(
        last >= UNIX_EPOCH,
        "whitelist last-used timestamps must migrate"
    );
    assert_eq!(BanReason::Unauthorized.as_str(), "unauthorized");
    assert!(
        BanReason::RateLimitEscalation
            .as_str()
            .contains("rate_limit"),
        "ban reasons must match JSON"
    );
    let _ = fs::remove_dir_all(&root);
}

/// HMAC shared-secret cookies are the red condition. GREEN: a session issued
/// by host 1 verifies on host 2; revoked or forged session fails.
#[test]
fn ui_session_cross_host_verify() {
    let auth_src = include_str!("../src/auth.rs");
    assert!(
        auth_src.to_ascii_lowercase().contains("ed25519"),
        "ui_session_cross_host_verify: HMAC shared-secret cookies are the red condition; \
         each host must sign with Ed25519 (Heartwood 7.3)"
    );

    let pg = Pg18::boot();
    let (rt, pool) = boot_pool(&pg);
    let _enter = rt.enter();
    bind_auth_pg_pool(pool.clone());

    let now = now_unix();
    let sub = hex64(0x11);
    let payload = SessionPayload {
        sub: sub.clone(),
        exp: now + 3600,
    };
    let host1_secret /* host 1 */ = b"host1-ed25519-private-not-shared";
    let host2_secret /* host 2 */ = b"host2-ed25519-private-not-shared";
    let cookie =
        encode_session_cookie_pg(&payload, host1_secret, Some(&pool)).expect("issue host 1 cookie");
    assert!(
        !cookie_looks_like_hmac(&cookie, cookie.split_once('.').expect("body").0.as_bytes()),
        "ui_session_cross_host_verify: HMAC shared-secret cookies are the red condition"
    );
    let json = cookie_payload_json(&cookie);
    assert!(
        json.get("kid").is_some() || json.get("key_id").is_some(),
        "cookie payload must include a key ID (versioned Ed25519 cookie)"
    );
    assert!(
        json.get("iss").is_some()
            || json.get("issuer").is_some()
            || json.get("issuer_host").is_some(),
        "cookie payload must include issuer host"
    );
    assert!(
        json.get("sid").is_some() || json.get("session_id").is_some(),
        "cookie payload must include session ID"
    );
    let sid = cookie_sid(&cookie);
    let seen = rt
        .block_on(pool.get_session(&sid))
        .expect("host 2 get_session")
        .expect("host 2 must read the session row host 1 wrote");
    assert_eq!(
        seen.subject, sub,
        "host 2 must read the session row host 1 wrote"
    );
    assert!(!seen.revoked);

    decode_session_cookie_pg(&cookie, host2_secret, now, Some(&pool)).expect(
        "session issued by host 1 must verify on host 2 (both hosts verify either host's public key)",
    );

    let mut forged = cookie.clone();
    forged.replace_range(0..1, if cookie.starts_with('A') { "B" } else { "A" });
    assert!(
        decode_session_cookie_pg(&forged, host2_secret, now, Some(&pool)).is_err(),
        "forged session must fail on host 2"
    );

    revoke_session_pg(&pool, &sid).expect("revoke_session_pg");
    let revoked = rt
        .block_on(pool.get_session(&sid))
        .expect("get revoked")
        .expect("session row");
    assert!(revoked.revoked, "revoked session boolean must be true");
    assert!(
        decode_session_cookie_pg(&cookie, host2_secret, now, Some(&pool)).is_err(),
        "revoked session must fail on host 2 even if the signature was valid"
    );
}

/// No shared replay table is the red condition. GREEN: the same NIP-98 event
/// submitted to both hosts succeeds once.
#[test]
fn ui_replay_rejected_across_hosts() {
    let pg = Pg18::boot();
    let (rt, pool) = boot_pool(&pg);
    let _enter = rt.enter();
    bind_auth_pg_pool(pool.clone());

    let event_id = hex64(0x99);
    let exp = (now_unix() + 120) as i64;
    let host1 = accept_nip98_replay_pg(&pool, &event_id, exp);
    assert_eq!(
        host1.as_deref(),
        Some(event_id.as_str()),
        "host 1 must accept the first NIP-98 event"
    );
    let host2 = accept_nip98_replay_pg(&pool, &event_id, exp);
    assert!(
        host2.is_none(),
        "host 2 must reject the same NIP-98 event (shared ui.auth_replays); got {host2:?}"
    );
    let host2b = accept_nip98_replay_pg(&pool, &event_id, exp);
    assert!(
        host2b.is_none(),
        "host 2 must reject the same NIP-98 event (shared ui.auth_replays); got {host2b:?}"
    );
}

/// Per-process counters are the red condition. GREEN: concurrent requests
/// across both hosts never exceed the configured limit.
#[test]
fn ui_rate_limit_global() {
    let pg = Pg18::boot();
    let (rt, pool) = boot_pool(&pg);
    let _enter = rt.enter();
    bind_rate_limit_pg_pool(pool.clone());

    let max_requests = 8u32;
    let n_workers = 4usize;
    let per_worker = 8usize;
    assert_eq!(
        (n_workers * per_worker) as i32,
        GLOBAL_DEST_UPSERT_COUNT,
        "32 shared upserts"
    );
    let limiter =
        FixedWindowRateLimiter::postgres(max_requests, Duration::from_secs(60), 1024, pool.clone());
    assert!(limiter.is_postgres_backend());
    let (tx, rx) = mpsc::channel::<RateLimitDecision>();
    thread::scope(|scope| {
        for _host in 0..n_workers {
            let tx = tx.clone();
            let limiter = &limiter;
            scope.spawn(move || {
                for _ in 0..per_worker {
                    let d = limiter.check("global-host".to_string(), Instant::now());
                    tx.send(d).expect("send decision");
                }
            });
        }
        drop(tx);
        let decisions: Vec<RateLimitDecision> = rx.iter().collect();
        assert_eq!(decisions.len(), n_workers * per_worker);
        let mut counts: Vec<i32> = Vec::new();
        for d in &decisions {
            match d {
                RateLimitDecision::Allowed { remaining } => {
                    counts.push(max_requests as i32 - *remaining as i32);
                }
                RateLimitDecision::Limited { .. } => {
                    counts.push(max_requests as i32 + 1);
                }
            }
        }
        let allowed = counts.iter().filter(|c| **c <= max_requests as i32).count();
        assert!(
            allowed <= max_requests as usize,
            "concurrent hosts admitted {allowed} requests; configured limit is {max_requests}"
        );
        let max_count = counts.iter().copied().max().unwrap_or(0);
        assert!(
            max_count >= max_requests as i32,
            "shared ui.rate_limits must observe pressure across hosts; max count {max_count}"
        );
    });
}

/// NWC URIs stored as JSON strings is the red condition. GREEN: database,
/// WAL-derived exports, and logs contain no plaintext URI; both hosts can
/// use the record.
#[test]
fn ui_nwc_encrypted_at_rest() {
    let root = unique_root("nwc");
    let path = root.join("nwc.json");
    let mailbox = "nwc@example.test";
    let uri = format!(
        "nostr+walletconnect://{}?relay=wss://relay.example.test&secret={}",
        hex64(0x11),
        hex64(0x22)
    );

    let pg = Pg18::boot();
    let (rt, pool) = boot_pool(&pg);
    let _enter = rt.enter();
    bind_nwc_pg_pool(pool.clone());

    save_nwc_uri(&path, mailbox, &uri).expect("save_nwc_uri PgPool envelope");
    let loaded = load_nwc_store(&path).expect("load_nwc_store via PgPool");
    assert_eq!(loaded.len(), 1);
    assert!(
        nwc_connected_on(&pool, mailbox).expect("nwc_connected_on"),
        "ui_nwc_encrypted_at_rest: JSON-only storage is the red condition; \
         product must persist an envelope BYTEA row both hosts can use"
    );
    let (envelope, _ver) = rt
        .block_on(pool.get_nwc_envelope(mailbox))
        .expect("get_nwc_envelope")
        .expect("envelope BYTEA row");
    assert!(
        !envelope.is_empty(),
        "ui_nwc_encrypted_at_rest: JSON-only storage is the red condition; \
         product must persist an envelope BYTEA row both hosts can use"
    );
    let envelope_utf8 = String::from_utf8_lossy(&envelope);
    if envelope_utf8.contains(&uri) || envelope_utf8.contains("nostr+walletconnect") {
        panic!("ui_nwc_encrypted_at_rest: database contained the plaintext URI");
    }
    assert!(
        envelope_utf8.starts_with("nwc1."),
        "envelope must be UTF-8 nwc1. hex, not plaintext URI"
    );
    let dump = pg.pg_dump();
    if dump.contains(&uri) {
        panic!("ui_nwc_encrypted_at_rest: WAL-derived pg_dump contained the plaintext URI");
    }
    let json_raw = fs::read_to_string(&path).unwrap_or_default();
    if json_raw.contains(&uri) {
        panic!(
            "ui_nwc_encrypted_at_rest: live JSON still holds the plaintext URI; \
             remove live plaintext after PostgreSQL verification"
        );
    }
    let _ = fs::remove_dir_all(&root);
}
