//! CLI wiring tests owned by 1b-3. Does not duplicate 1b-1/1b-2 named tests.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_onion_keys::types::{EX_CONFIG, looks_like_private_key_material};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_surmount-onion-keys")
}

fn temp_dir(label: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "surmount-onion-keys-cli-{label}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn cli_help_lists_init_verify_publish_migrate() {
    let out = Command::new(bin()).arg("--help").output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{text}");
    assert!(text.contains("init"));
    assert!(text.contains("verify"));
    assert!(text.contains("publish"));
    assert!(text.contains("migrate"));
    assert!(!looks_like_private_key_material(&text));
}

#[test]
fn cli_missing_config_exits_78() {
    let dir = temp_dir("missing-config");
    let missing = dir.join("no-such-config.json");
    let out = Command::new(bin())
        .args(["verify", "--config"])
        .arg(&missing)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let code = out.status.code().expect("exit code");
    assert_eq!(code, EX_CONFIG, "{text}");
    assert!(!looks_like_private_key_material(&text));
    assert!(!text.contains("BEGIN OPENSSH"));
}

#[test]
fn cli_existing_without_expected_onion_exits_78() {
    let dir = temp_dir("no-expected");
    let cfg = dir.join("service.json");
    fs::write(
        &cfg,
        r#"{
            "node": "surmount-2",
            "service": "mail-smtp",
            "nickname": "mail-smtp",
            "access": "public",
            "identity": { "mode": "existing" },
            "state_dir": "/var/lib/surmount/secrets/arti-services/mail-smtp/state"
        }"#,
    )
    .unwrap();
    let out = Command::new(bin())
        .args(["verify", "--config"])
        .arg(&cfg)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let code = out.status.code().expect("exit code");
    assert_eq!(code, EX_CONFIG, "{text}");
    assert!(!looks_like_private_key_material(&text));
}
