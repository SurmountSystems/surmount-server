//! Named 1C onion discovery reload tests (spec 4.5 / L2-1C).
//!
//! Product module: `crates/management-ui/src/onion_discovery.rs`.
//! Path-include because `pub mod onion_discovery` is not on the library crate
//! (`src/lib.rs`). Do not import `surmount_management_ui::onion_discovery`.

#[path = "../src/onion_discovery.rs"]
mod onion_discovery;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri};
use ed25519_dalek::SigningKey;
use onion_discovery::{
    ALT_SVC, DEFAULT_ONION_PORT, DirectoryRecordSpec, ONION_LOCATION, OnionDiscoveryConfig,
    OnionDiscoveryHandle, OnionHeaders, OnionMapping, alt_svc_value, apply_onion_discovery_headers,
    match_onion_host_rewrite, merge_alt_svc_token, mint_directory_signing_key,
    onion_location_value, public_pin_trust, signed_directory_json, start_onion_discovery,
    write_trust_json,
};

const ONION_1: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion";
const ONION_2: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb.onion";
const ONION_3: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccc.onion";

fn unique_root(tag: &str) -> PathBuf {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!(
        "surmount-onion-reload-{}-{}-{}-{}",
        tag,
        std::process::id(),
        nanos,
        n
    ));
    fs::create_dir_all(&p).expect("temp root");
    p
}

struct TempRoot(PathBuf);

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn write_signed_dir(
    dir: &Path,
    signing: &SigningKey,
    issued_at: i64,
    expires_at: i64,
    records: &[DirectoryRecordSpec],
) {
    fs::create_dir_all(dir).expect("directory");
    let trust = public_pin_trust(signing);
    write_trust_json(dir, &trust);
    let json = signed_directory_json(signing, issued_at, expires_at, records).expect("sign");
    fs::write(dir.join("directory.json"), json).expect("write directory.json");
}

fn spec(node: &str, onion: &str, host: &str, port: u16) -> DirectoryRecordSpec {
    DirectoryRecordSpec {
        node: node.to_string(),
        onion: onion.to_string(),
        clearnet_hosts: vec![host.to_string()],
        virtual_port: port,
        protocol: "http".into(),
        restricted: false,
    }
}

fn wait_until(timeout: Duration, mut pred: impl FnMut() -> bool) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if pred() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    pred()
}

fn wait_mapped(handle: &OnionDiscoveryHandle, host: &str) -> onion_discovery::OnionMapping {
    let mut found = None;
    let ok = wait_until(Duration::from_secs(2), || {
        if let Some(m) = handle.snapshot().lookup(host).cloned() {
            found = Some(m);
            true
        } else {
            false
        }
    });
    assert!(ok, "timed out waiting for first signed-directory load");
    found.expect("mapped after start")
}

#[test]
fn discovery_alt_svc_matches_onion_port_80() {
    assert_eq!(DEFAULT_ONION_PORT, 80);
    let mapping = OnionMapping::auto_derived("example.test", &format!("http://{ONION_1}"))
        .expect("auto_derived");
    assert_eq!(mapping.onion_port, 80);
    assert_eq!(mapping.onion_authority, format!("{ONION_1}:80"));
    let alt = alt_svc_value(&mapping).expect("alt-svc");
    assert!(
        alt.contains(&format!("{ONION_1}:80")),
        "must advertise served onion port 80: {alt}"
    );
    assert!(!alt.contains(":443"), "must not advertise 443: {alt}");
    assert!(
        alt.contains("h2c="),
        "must emit h2c on onion port 80: {alt}"
    );
    assert!(
        alt.contains("http/1.1="),
        "must emit http/1.1 on onion port 80: {alt}"
    );
    assert!(
        !alt.contains("persist=1"),
        "onion Alt-Svc must omit persist=1: {alt}"
    );
    assert!(alt.contains("ma=60"), "onion Alt-Svc max-age is 60: {alt}");
    let uri: Uri = "/health".parse().unwrap();
    let loc = onion_location_value(&mapping, &uri).expect("Onion-Location");
    assert!(
        !loc.contains(":443"),
        "Onion-Location must not advertise 443: {loc}"
    );
    assert!(
        loc.starts_with("http://"),
        "Onion-Location is served HTTP on port 80: {loc}"
    );
    let _cfg = OnionDiscoveryConfig::from_mappings(true, true, [mapping]);
}

/// HA-ROUTING: Onion Alt-Svc advertises only port 80, never 443.
/// Equivalent of `main.rs` `assert_both_onion_discovery` / disable-flags
/// leftover that still expects `:443` (other L3; do not edit main.rs).
#[test]
fn discovery_headers_never_advertise_onion_443() {
    let mapping = OnionMapping::auto_derived("example.test", &format!("http://{ONION_1}"))
        .expect("auto_derived");
    let cfg = OnionDiscoveryConfig::from_mappings(true, true, [mapping]);
    let uri: Uri = "/health".parse().unwrap();
    let mut headers = HeaderMap::new();
    assert!(apply_onion_discovery_headers(
        &mut headers,
        &cfg,
        true,
        false,
        "example.test",
        &uri,
        StatusCode::OK,
    ));
    let loc = headers
        .get(&ONION_LOCATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(
        !loc.contains(":443"),
        "Onion-Location must not advertise 443: {loc}"
    );
    let alt = headers
        .get(&ALT_SVC)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(
        alt.contains(&format!("{ONION_1}:80")),
        "must advertise served onion port 80: {alt}"
    );
    assert!(!alt.contains(":443"), "must not advertise 443: {alt}");
    assert!(
        alt.contains("h2c="),
        "must emit h2c on onion port 80: {alt}"
    );
    assert!(
        alt.contains("http/1.1="),
        "must emit http/1.1 on onion port 80: {alt}"
    );
    assert!(
        !alt.contains("persist=1"),
        "onion Alt-Svc must omit persist=1: {alt}"
    );
    assert!(alt.contains("ma=60"), "onion Alt-Svc max-age is 60: {alt}");
}

/// Named contract: onion Alt-Svc never advertises closed onion port 443.
///
/// Clearnet HTTP/3 may still emit `h3=":443"`. The onion token is `:80`.
#[test]
fn discovery_alt_svc_never_advertises_onion_port_443() {
    assert_eq!(DEFAULT_ONION_PORT, 80);
    let mapping = OnionMapping::auto_derived("example.test", &format!("http://{ONION_1}"))
        .expect("auto_derived");
    assert_eq!(mapping.onion_port, 80);
    assert_eq!(mapping.onion_authority, format!("{ONION_1}:80"));
    let alt = alt_svc_value(&mapping).expect("alt-svc");
    assert!(
        !alt.contains(":443"),
        "auto-derived onion Alt-Svc must not advertise 443: {alt}"
    );
    assert!(
        alt.contains(&format!("{ONION_1}:80")),
        "auto-derived onion Alt-Svc must advertise port 80: {alt}"
    );
    assert!(
        !alt.contains("h2=\""),
        "onion Alt-Svc is h2c/http1.1, not h2: {alt}"
    );
    assert!(
        !alt.contains("persist=1"),
        "onion Alt-Svc omits persist=1: {alt}"
    );

    let remapped = OnionMapping::try_new(
        "example.test",
        ONION_1,
        443,
        vec!["h2c".into(), "http/1.1".into()],
        "http",
        OnionHeaders {
            ma_seconds: 60,
            onion_location_enabled: true,
            alt_svc_enabled: true,
        },
    )
    .expect("legacy 443 remaps to 80");
    assert_eq!(remapped.onion_port, 80);
    let remapped_alt = alt_svc_value(&remapped).expect("alt-svc");
    assert!(
        !remapped_alt.contains(":443"),
        "legacy 443 remap must not advertise 443: {remapped_alt}"
    );
    assert!(
        remapped_alt.contains(&format!("{ONION_1}:80")),
        "legacy 443 remap must advertise port 80: {remapped_alt}"
    );
    let uri: Uri = "/health".parse().unwrap();
    let loc = onion_location_value(&remapped, &uri).expect("Onion-Location");
    assert!(
        !loc.contains(":443"),
        "Onion-Location must not advertise 443: {loc}"
    );
}

/// Named contract: leftover onion Alt-Svc `:443` is rewritten to served port 80.
/// Clearnet HTTP/3 `h3=":443"` stays. Closed onion virtual port 443 is never advertised.
#[test]
fn discovery_merged_alt_svc_never_keeps_onion_port_443() {
    let leftover_onion = format!("h2=\"{ONION_1}:443\"; ma=86400; persist=1");
    let leftover_with_h3 = format!("h3=\":443\"; ma=86400, {leftover_onion}");
    let mapping = OnionMapping::auto_derived("example.test", &format!("http://{ONION_1}"))
        .expect("auto_derived");
    let cfg = OnionDiscoveryConfig::from_mappings(true, true, [mapping]);
    let uri: Uri = "/health".parse().unwrap();

    let mut headers = HeaderMap::new();
    headers.insert(
        ALT_SVC.clone(),
        HeaderValue::from_str(&leftover_with_h3).expect("leftover Alt-Svc"),
    );
    assert!(apply_onion_discovery_headers(
        &mut headers,
        &cfg,
        true,
        false,
        "example.test",
        &uri,
        StatusCode::OK,
    ));
    let alt = headers
        .get(&ALT_SVC)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(
        alt.contains("h3=\":443\""),
        "clearnet HTTP/3 Alt-Svc stays on UDP 443: {alt}"
    );
    assert!(
        alt.contains(&format!("{ONION_1}:80")),
        "must advertise served onion port 80: {alt}"
    );
    assert!(
        !alt.contains(".onion:443"),
        "must not advertise closed onion port 443: {alt}"
    );
    assert!(
        alt.contains("h2c=") && alt.contains("http/1.1="),
        "must emit h2c and http/1.1 on onion port 80: {alt}"
    );

    let mut extra_headers = HeaderMap::new();
    extra_headers.insert(
        ALT_SVC.clone(),
        HeaderValue::from_static("h3=\":443\"; ma=86400"),
    );
    assert!(merge_alt_svc_token(&mut extra_headers, &leftover_onion));
    let extra_alt = extra_headers
        .get(&ALT_SVC)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(
        extra_alt.contains("h3=\":443\""),
        "clearnet HTTP/3 Alt-Svc stays on UDP 443: {extra_alt}"
    );
    assert!(
        extra_alt.contains(&format!("{ONION_1}:80")),
        "must advertise served onion port 80: {extra_alt}"
    );
    assert!(
        !extra_alt.contains(".onion:443"),
        "must not advertise closed onion port 443: {extra_alt}"
    );
}

/// Named contract: location-off still advertises Alt-Svc on port 80, never 443.
#[test]
fn discovery_alt_svc_when_location_disabled_is_port_80_not_443() {
    let mapping = OnionMapping::auto_derived("example.test", &format!("http://{ONION_1}"))
        .expect("auto_derived");
    let cfg = OnionDiscoveryConfig::from_mappings(false, true, [mapping]);
    let uri: Uri = "/health".parse().unwrap();
    let mut headers = HeaderMap::new();
    assert!(apply_onion_discovery_headers(
        &mut headers,
        &cfg,
        true,
        false,
        "example.test",
        &uri,
        StatusCode::OK,
    ));
    assert!(
        headers.get(&ONION_LOCATION).is_none(),
        "Onion-Location stays off when the global switch is false"
    );
    let alt = headers
        .get(&ALT_SVC)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(
        alt.contains(&format!("{ONION_1}:80")),
        "must advertise served onion port 80: {alt}"
    );
    assert!(!alt.contains(":443"), "must not advertise 443: {alt}");
}

/// Named contract: try_new remaps legacy onion port 443 to served port 80.
#[test]
fn try_new_remaps_legacy_onion_port_443_to_80() {
    let mapping = OnionMapping::try_new(
        "example.test",
        ONION_1,
        443,
        vec!["h2c".into(), "http/1.1".into()],
        "http",
        OnionHeaders {
            ma_seconds: 60,
            onion_location_enabled: true,
            alt_svc_enabled: true,
        },
    )
    .expect("legacy 443 remaps to 80");
    assert_eq!(mapping.onion_port, 80);
    assert_eq!(mapping.onion_authority, format!("{ONION_1}:80"));
    let alt = alt_svc_value(&mapping).expect("alt-svc");
    assert!(!alt.contains(":443"), "must not advertise 443: {alt}");
    assert!(
        alt.contains(&format!("{ONION_1}:80")),
        "must advertise served onion port 80: {alt}"
    );
    let uri: Uri = "/".parse().unwrap();
    let loc = onion_location_value(&mapping, &uri).expect("Onion-Location");
    assert!(
        !loc.contains(":443"),
        "Onion-Location must not advertise 443: {loc}"
    );
}

#[test]
fn discovery_reloads_after_atomic_directory_replace() {
    let root = TempRoot(unique_root("replace"));
    let live = root.0.join("onion-public");
    let signing = mint_directory_signing_key();
    let now = unix_now();
    write_signed_dir(
        &live,
        &signing,
        now.saturating_sub(10),
        now.saturating_add(3600),
        &[spec("surmount-1", ONION_1, "example.test", 80)],
    );

    let handle = start_onion_discovery(
        OnionDiscoveryConfig::empty(),
        live.clone(),
        public_pin_trust(&signing),
    );
    let first_map = wait_mapped(&handle, "example.test");
    assert_eq!(first_map.onion_host, ONION_1);

    let next = root.0.join("onion-public.next");
    write_signed_dir(
        &next,
        &signing,
        now.saturating_sub(5),
        now.saturating_add(3700),
        &[spec("surmount-1", ONION_3, "example.test", 80)],
    );
    let backup = root.0.join("onion-public.bak");
    fs::rename(&live, &backup).expect("rename live aside");
    fs::rename(&next, &live).expect("atomic directory replace");
    let ok = wait_until(Duration::from_secs(2), || {
        handle
            .snapshot()
            .lookup("example.test")
            .is_some_and(|m| m.onion_host == ONION_3)
    });
    assert!(
        ok,
        "replaced directory must change discovery without restarting the process"
    );
    let second_map = handle
        .snapshot()
        .lookup("example.test")
        .cloned()
        .expect("mapped after replace");
    assert_eq!(
        second_map.onion_host, ONION_3,
        "replaced directory must change discovery without restarting the process"
    );
    assert_ne!(second_map.onion_host, first_map.onion_host);
}

#[test]
fn discovery_invalid_reload_keeps_last_valid_until_expiry() {
    let root = TempRoot(unique_root("expiry"));
    let live = root.0.join("onion-public");
    let signing = mint_directory_signing_key();
    let now = unix_now();
    let expires_at = now.saturating_add(3600);
    write_signed_dir(
        &live,
        &signing,
        now.saturating_sub(10),
        expires_at,
        &[spec("surmount-1", ONION_1, "example.test", 80)],
    );

    let handle = start_onion_discovery(
        OnionDiscoveryConfig::empty(),
        live.clone(),
        public_pin_trust(&signing),
    );
    let _ = wait_mapped(&handle, "example.test");
    assert_eq!(
        handle
            .snapshot()
            .lookup("example.test")
            .map(|m| m.onion_host.as_str()),
        Some(ONION_1)
    );

    fs::write(live.join("directory.json"), "{not-valid-json").expect("corrupt");
    let ok = wait_until(Duration::from_secs(2), || {
        handle.invalid_reload_count() >= 1
    });
    assert!(ok, "invalid directory must not apply");
    let err = handle
        .last_reload_error()
        .expect("invalid directory must not apply");
    assert!(!err.is_empty(), "invalid reload returns an error string");
    assert!(
        handle.invalid_reload_count() >= 1,
        "invalid reload increments the error metric"
    );
    let kept = handle.snapshot();
    assert_eq!(
        kept.lookup("example.test").map(|m| m.onion_host.as_str()),
        Some(ONION_1),
        "invalid update keeps last valid until expiry"
    );
    assert!(!kept.is_fail_closed());

    handle.set_now_unix(expires_at);
    let closed = handle.snapshot();
    assert!(
        closed.is_fail_closed() || closed.lookup("example.test").is_none(),
        "after expiry, discovery fails closed instead of serving stale mappings"
    );
    let still_closed = handle.snapshot();
    assert!(
        still_closed.is_fail_closed() || still_closed.lookup("example.test").is_none(),
        "invalid directory after expiry stays fail-closed"
    );
}

#[test]
fn discovery_recognizes_both_node_onions() {
    let root = TempRoot(unique_root("both"));
    let live = root.0.join("onion-public");
    let signing = mint_directory_signing_key();
    let now = unix_now();
    write_signed_dir(
        &live,
        &signing,
        now.saturating_sub(10),
        now.saturating_add(3600),
        &[
            spec("surmount-1", ONION_1, "example.test", 80),
            spec("surmount-2", ONION_2, "example.test", 80),
        ],
    );

    let handle = start_onion_discovery(
        OnionDiscoveryConfig::empty(),
        live,
        public_pin_trust(&signing),
    );
    let mapping = wait_mapped(&handle, "example.test");
    let snap = handle.snapshot();
    assert!(
        mapping.onion_host == ONION_1 || mapping.onion_host == ONION_2,
        "primary onion is one of the two nodes: {}",
        mapping.onion_host
    );
    assert_eq!(
        match_onion_host_rewrite(ONION_1, &snap).as_deref(),
        Some("example.test"),
        "surmount-1 onion must rewrite to the clearnet host"
    );
    assert_eq!(
        match_onion_host_rewrite(ONION_2, &snap).as_deref(),
        Some("example.test"),
        "surmount-2 onion must rewrite to the same clearnet host"
    );
}

/// Named contract: a signed directory that still lists virtual port 443
/// remaps to served onion HTTP port 80 and never advertises `:443`.
#[test]
fn directory_virtual_port_443_remaps_to_onion_port_80() {
    let root = TempRoot(unique_root("legacy443"));
    let live = root.0.join("onion-public");
    let signing = mint_directory_signing_key();
    let now = unix_now();
    write_signed_dir(
        &live,
        &signing,
        now.saturating_sub(10),
        now.saturating_add(3600),
        &[spec("surmount-1", ONION_1, "example.test", 443)],
    );
    let handle = start_onion_discovery(
        OnionDiscoveryConfig::empty(),
        live,
        public_pin_trust(&signing),
    );
    let mapping = wait_mapped(&handle, "example.test");
    assert_eq!(mapping.onion_port, 80);
    assert_eq!(mapping.onion_authority, format!("{ONION_1}:80"));
    let alt = alt_svc_value(&mapping).expect("alt-svc");
    assert!(
        alt.contains(&format!("{ONION_1}:80")),
        "must advertise served onion port 80: {alt}"
    );
    assert!(!alt.contains(":443"), "must not advertise 443: {alt}");
}
