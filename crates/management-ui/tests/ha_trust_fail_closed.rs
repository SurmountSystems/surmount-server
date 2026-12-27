//! Host HA public-pin trust must fail closed (missing file, invalid JSON,
//! empty keys). Empty host trust must not load `{directory}/trust.json` as
//! a fallback.
//!
//! Product: `load_host_ha_trust` / `load_host_ha_trust_from_path` /
//! `start_onion_discovery` in `crates/management-ui/src/onion_discovery.rs`.
//! Path-include because `pub mod onion_discovery` is not on the library crate.
//! Never print key bytes. Do not redo the five Heartwood named tests.

#[path = "../src/onion_discovery.rs"]
mod onion_discovery;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use onion_discovery::{
    DirectoryRecordSpec, OnionDiscoveryConfig, TrustStore, load_host_ha_trust,
    load_host_ha_trust_from_path, mint_directory_signing_key, public_pin_trust,
    signed_directory_json, start_onion_discovery, write_trust_json,
};

fn unique_root(tag: &str) -> PathBuf {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!(
        "surmount-ha-trust-{}-{}-{}-{}",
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

fn assert_fail_closed_err(err: &str, kind: &str) {
    assert!(
        err.contains("fail-closed"),
        "{kind} error must say fail-closed: {err}"
    );
    assert!(
        err.contains("never prints key bytes"),
        "{kind} error must not claim to print key bytes: {err}"
    );
    assert!(
        !err.contains("BEGIN"),
        "{kind} error must not include PEM armor: {err}"
    );
    assert!(
        !err.contains("{not-valid"),
        "{kind} error must not echo invalid JSON bytes: {err}"
    );
}

#[test]
fn load_host_ha_trust_missing_file_fails_closed() {
    let root = TempRoot(unique_root("missing"));
    let missing = root.0.join("trust.json");
    assert!(!missing.exists(), "fixture path must not exist");
    let err = load_host_ha_trust_from_path(&missing)
        .expect_err("missing host trust file must fail closed");
    assert_fail_closed_err(&err, "missing file");
    assert!(
        err.contains("missing") || err.contains("unreadable"),
        "missing file error must name missing/unreadable: {err}"
    );
}

#[test]
fn load_host_ha_trust_invalid_json_fails_closed() {
    let root = TempRoot(unique_root("invalid"));
    let path = root.0.join("trust.json");
    fs::write(&path, "{not-valid-json").expect("write invalid JSON");
    let err =
        load_host_ha_trust_from_path(&path).expect_err("invalid host trust JSON must fail closed");
    assert_fail_closed_err(&err, "invalid JSON");
    assert!(
        err.contains("not valid JSON"),
        "invalid JSON error must name that: {err}"
    );
}

#[test]
fn load_host_ha_trust_valid_json_ok() {
    let root = TempRoot(unique_root("valid"));
    let path = root.0.join("trust.json");
    fs::write(
        &path,
        "{\"keys\":{\"surmount-1\":\"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=\"}}",
    )
    .expect("write valid non-empty pins");
    load_host_ha_trust_from_path(&path).expect("valid host trust JSON must load");
}

#[test]
fn load_host_ha_trust_empty_keys_fails_closed() {
    let root = TempRoot(unique_root("empty-keys"));
    let path = root.0.join("trust.json");
    fs::write(&path, "{\"keys\":{}}").expect("write empty keys");
    let err =
        load_host_ha_trust_from_path(&path).expect_err("empty host trust keys must fail closed");
    assert_fail_closed_err(&err, "empty keys");
    assert!(
        err.contains("empty"),
        "empty keys error must name empty: {err}"
    );
}

#[test]
fn load_host_ha_trust_secret_path_fails_closed() {
    let path = Path::new("/var/lib/surmount/arti-directory/signing.key");
    let err = load_host_ha_trust_from_path(path)
        .expect_err("secret-looking HA trust path must fail closed");
    assert_fail_closed_err(&err, "secret path");
}

#[test]
fn load_host_ha_trust_env_missing_file_fails_closed() {
    let root = TempRoot(unique_root("env-missing"));
    let missing = root.0.join("trust.json");
    // SAFETY: this integration test binary is the only user of this env var.
    unsafe {
        std::env::set_var("SURMOUNT_HA_TRUST_STORE", &missing);
    }
    let err = load_host_ha_trust().expect_err("missing SURMOUNT_HA_TRUST_STORE must fail closed");
    unsafe {
        std::env::remove_var("SURMOUNT_HA_TRUST_STORE");
    }
    assert_fail_closed_err(&err, "env missing file");
}

const ONION_1: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion";

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[test]
fn empty_host_trust_does_not_load_directory_trust_json() {
    let root = TempRoot(unique_root("no-fallback"));
    let live = root.0.join("onion-public");
    fs::create_dir_all(&live).expect("directory");
    let signing = mint_directory_signing_key();
    let now = unix_now();
    write_trust_json(&live, &public_pin_trust(&signing));
    let json = signed_directory_json(
        &signing,
        now.saturating_sub(10),
        now.saturating_add(3600),
        &[DirectoryRecordSpec {
            node: "surmount-1".into(),
            onion: ONION_1.into(),
            clearnet_hosts: vec!["example.test".into()],
            virtual_port: 80,
            protocol: "http".into(),
            restricted: false,
        }],
    )
    .expect("sign directory");
    fs::write(live.join("directory.json"), json).expect("write directory.json");

    let handle = start_onion_discovery(OnionDiscoveryConfig::empty(), live, TrustStore::empty());
    assert!(
        handle.snapshot().lookup("example.test").is_none(),
        "empty host trust must not load directory/trust.json as fallback"
    );
    let err = handle
        .last_reload_error()
        .expect("empty host trust must fail closed instead of loading directory/trust.json");
    assert!(
        !err.contains("BEGIN"),
        "empty-trust error must not include PEM armor: {err}"
    );
}
