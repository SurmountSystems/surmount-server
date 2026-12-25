//! Bus-relay webhook key preflight: same class as bootloader/unit
//! preflights. Dry-run never runs activation or ExecStartPre, so the
//! pipeline must fail closed on a missing or bad-mode key when the
//! candidate toplevel has `surmount-bus-relay.service`.
//!
//! These tests run the generated bash against temp fixtures. They do not
//! SSH and they do not require live `/run/current-system`.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

// Compiles without lib.rs until Wire-1 adds `mod bus_relay_key_preflight`.
#[path = "../src/bus_relay_key_preflight.rs"]
mod bus_relay_key_preflight;

use bus_relay_key_preflight::{
    BUS_RELAY_WEBHOOK_KEY_PATH, bus_relay_key_preflight_script,
    bus_relay_key_preflight_script_owned,
};

const KEY_BYTES: &[u8] = b"0123456789abcdef0123456789abcdef-test\n";

fn tmp(prefix: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "{prefix}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn fake_toplevel(root: &Path, with_bus_relay_unit: bool) -> PathBuf {
    let tl = root.join("nixos-system-surmount-2-bus-relay");
    let sys = tl.join("etc/systemd/system");
    fs::create_dir_all(&sys).unwrap();
    fs::write(
        sys.join("unrelated.service"),
        "[Service]\nExecStart=/bin/true\n",
    )
    .unwrap();
    if with_bus_relay_unit {
        fs::write(
            sys.join("surmount-bus-relay.service"),
            "[Service]\nType=simple\nExecStart=/bin/true\n",
        )
        .unwrap();
    }
    tl
}

fn write_key(path: &Path, mode: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, KEY_BYTES).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn owner(path: &Path) -> (u32, u32) {
    let meta = fs::symlink_metadata(path).unwrap();
    (meta.uid(), meta.gid())
}

fn run_script(script: &str) -> (bool, String) {
    let out = Command::new("bash")
        .arg("-c")
        .arg(format!("set -euo pipefail\n{script}"))
        .output()
        .unwrap();
    (
        out.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

fn run_owned(toplevel: &Path, key: &Path, uid: u32, gid: u32) -> (bool, String) {
    run_script(&bus_relay_key_preflight_script_owned(
        &toplevel.to_string_lossy(),
        &key.to_string_lossy(),
        uid,
        gid,
    ))
}

#[test]
fn missing_key_file_fails_closed_when_unit_is_present() {
    let root = tmp("s2-bus-key-missing");
    let tl = fake_toplevel(&root, true);
    let key = root.join("secrets/surmount-bus-relay.webhook.sec");
    let (ok, msg) = run_owned(&tl, &key, 0, 0);
    assert!(!ok, "missing key file must fail closed: {msg}");
    assert!(
        msg.contains("missing") || msg.contains("No such file"),
        "fail must name the missing key: {msg}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn owner_not_root_fails_closed_when_unit_is_present() {
    let root = tmp("s2-bus-key-owner");
    let tl = fake_toplevel(&root, true);
    let key = root.join("secrets/surmount-bus-relay.webhook.sec");
    write_key(&key, 0o400);
    let (uid, gid) = owner(&key);
    let (ok, msg) = run_owned(&tl, &key, uid.wrapping_add(1), gid);
    assert!(
        !ok,
        "owner not matching expected uid must fail closed: {msg}"
    );
    assert!(
        msg.contains("owner"),
        "fail must name the owner mismatch: {msg}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn mode_0644_fails_closed_when_unit_is_present() {
    let root = tmp("s2-bus-key-mode");
    let tl = fake_toplevel(&root, true);
    let key = root.join("secrets/surmount-bus-relay.webhook.sec");
    write_key(&key, 0o644);
    let (uid, gid) = owner(&key);
    let (ok, msg) = run_owned(&tl, &key, uid, gid);
    assert!(!ok, "mode 0644 must fail closed: {msg}");
    assert!(
        msg.contains("mode") && (msg.contains("644") || msg.contains("0644")),
        "fail must name mode 0644: {msg}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn absent_unit_skips_even_when_key_is_missing() {
    let root = tmp("s2-bus-key-skip");
    let tl = fake_toplevel(&root, false);
    let key = root.join("secrets/does-not-exist.sec");
    let (ok, msg) = run_owned(&tl, &key, 0, 0);
    assert!(
        ok,
        "absent surmount-bus-relay.service must skip, not fail: {msg}"
    );
    assert!(
        msg.contains("skip") || msg.contains("no surmount-bus-relay.service"),
        "skip line must be printed: {msg}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn production_script_checks_the_live_host_key_path() {
    let script =
        bus_relay_key_preflight_script("/nix/var/nix/gcroots/per-user/root/surmount-2-toplevel");
    assert!(
        script.contains(BUS_RELAY_WEBHOOK_KEY_PATH),
        "production script must check {BUS_RELAY_WEBHOOK_KEY_PATH}: {script}"
    );
    assert!(
        !script.contains("/run/current-system"),
        "script must not require live /run/current-system: {script}"
    );
    assert!(
        script.contains("surmount-bus-relay.service"),
        "script must look for the unit in the rooted toplevel: {script}"
    );
}
