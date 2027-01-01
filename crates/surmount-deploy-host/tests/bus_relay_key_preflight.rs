//! Activation-time key and secret preflights: same class as bootloader/unit
//! preflights. Dry-run never runs `<toplevel>/activate`, `ExecStartPre=`,
//! `LoadCredential=`, or mandatory `EnvironmentFile=`, so the pipeline must
//! fail closed on missing, symlinked, empty, wrong-size, wrong-owner, or
//! bad-mode secret files before live activation on both `surmount-2` and
//! `mail-vps` (`surmount-1`).
//!
//! These tests run the generated bash against temp fixtures. They do not
//! SSH and they do not require live `/run/current-system`.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

use surmount_deploy_host::bus_relay_key_preflight::{
    BUS_RELAY_ED25519_KEY_PATH, BUS_RELAY_ED25519_SEED_BYTES, BUS_RELAY_MAX_KEY_BYTES,
    BUS_RELAY_WEBHOOK_KEY_PATH, activation_secrets_preflight_script,
    activation_secrets_preflight_script_owned, bus_relay_key_preflight_script,
    bus_relay_key_preflight_script_owned,
};

const WEBHOOK_KEY_BYTES: &[u8] = &[b'a'; 64];
const ED25519_SEED_BYTES: &[u8] = &[b'b'; 32];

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

fn write_file_mode(path: &Path, bytes: &[u8], mode: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, bytes).unwrap();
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

fn run_bus_owned(
    toplevel: &Path,
    webhook: &Path,
    ed25519: &Path,
    uid: u32,
    gid: u32,
) -> (bool, String) {
    run_script(&bus_relay_key_preflight_script_owned(
        &toplevel.to_string_lossy(),
        &webhook.to_string_lossy(),
        &ed25519.to_string_lossy(),
        uid,
        gid,
    ))
}

fn run_activation_owned(toplevel: &Path, uid: u32, gid: u32) -> (bool, String) {
    run_script(&activation_secrets_preflight_script_owned(
        &toplevel.to_string_lossy(),
        uid,
        gid,
    ))
}

#[test]
fn missing_key_file_fails_closed_when_unit_is_present() {
    let root = tmp("s2-bus-key-missing");
    let tl = fake_toplevel(&root, true);
    let webhook = root.join("secrets/surmount-bus-relay.webhook.sec");
    let ed25519 = root.join("secrets/surmount-bus-relay.ed25519");
    write_file_mode(&ed25519, ED25519_SEED_BYTES, 0o400);
    let (uid, gid) = owner(&ed25519);
    let (ok, msg) = run_bus_owned(&tl, &webhook, &ed25519, uid, gid);
    assert!(!ok, "missing webhook key file must fail closed: {msg}");
    assert!(
        msg.contains("missing") || msg.contains("No such file"),
        "fail must name the missing key: {msg}"
    );
    assert!(
        msg.contains("surmount-bus-relay init-key --path"),
        "fail must name the exact init-key provisioning command: {msg}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn missing_ed25519_key_fails_closed_when_webhook_is_present() {
    let root = tmp("s2-bus-ed25519-missing");
    let tl = fake_toplevel(&root, true);
    let webhook = root.join("secrets/surmount-bus-relay.webhook.sec");
    let ed25519 = root.join("secrets/surmount-bus-relay.ed25519");
    write_file_mode(&webhook, WEBHOOK_KEY_BYTES, 0o400);
    let (uid, gid) = owner(&webhook);
    let (ok, msg) = run_bus_owned(&tl, &webhook, &ed25519, uid, gid);
    assert!(
        !ok,
        "missing surmount-bus-relay.ed25519 must fail closed (SER-40): {msg}"
    );
    assert!(
        msg.contains("surmount-bus-relay.ed25519") && msg.contains("missing"),
        "fail must name the missing ed25519 file: {msg}"
    );
    assert!(
        msg.contains("surmount-bus-relay init-ed25519 --path"),
        "fail must name the exact init-ed25519 provisioning command: {msg}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn missing_both_bus_relay_keys_reports_both_provisioning_commands() {
    let root = tmp("s2-bus-both-missing");
    let tl = fake_toplevel(&root, true);
    let webhook = root.join("secrets/surmount-bus-relay.webhook.sec");
    let ed25519 = root.join("secrets/surmount-bus-relay.ed25519");
    let (ok, msg) = run_bus_owned(&tl, &webhook, &ed25519, 0, 0);
    assert!(!ok, "missing both keys must fail closed: {msg}");
    assert!(
        msg.contains("surmount-bus-relay init-key --path")
            && msg.contains("surmount-bus-relay init-ed25519 --path"),
        "fail must name both provisioning commands in one dry-run: {msg}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn owner_not_root_fails_closed_when_unit_is_present() {
    let root = tmp("s2-bus-key-owner");
    let tl = fake_toplevel(&root, true);
    let webhook = root.join("secrets/surmount-bus-relay.webhook.sec");
    let ed25519 = root.join("secrets/surmount-bus-relay.ed25519");
    write_file_mode(&webhook, WEBHOOK_KEY_BYTES, 0o400);
    write_file_mode(&ed25519, ED25519_SEED_BYTES, 0o400);
    let (uid, gid) = owner(&webhook);
    let (ok, msg) = run_bus_owned(&tl, &webhook, &ed25519, uid.wrapping_add(1), gid);
    assert!(
        !ok,
        "owner not matching expected uid must fail closed: {msg}"
    );
    assert!(
        msg.contains("owner") && msg.contains("webhook-key") && msg.contains("ed25519-key"),
        "fail must name owner mismatch on both keys: {msg}"
    );
    let (ok_gid, msg_gid) = run_bus_owned(&tl, &webhook, &ed25519, uid, gid.wrapping_add(1));
    assert!(
        !ok_gid,
        "group not matching expected gid must fail closed: {msg_gid}"
    );
    assert!(
        msg_gid.contains("owner"),
        "fail must name group mismatch: {msg_gid}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn mode_0644_fails_closed_for_webhook_and_ed25519() {
    let root = tmp("s2-bus-key-mode");
    let tl = fake_toplevel(&root, true);
    let webhook = root.join("secrets/surmount-bus-relay.webhook.sec");
    let ed25519 = root.join("secrets/surmount-bus-relay.ed25519");
    write_file_mode(&webhook, WEBHOOK_KEY_BYTES, 0o644);
    write_file_mode(&ed25519, ED25519_SEED_BYTES, 0o400);
    let (uid, gid) = owner(&webhook);
    let (ok, msg) = run_bus_owned(&tl, &webhook, &ed25519, uid, gid);
    assert!(!ok, "webhook mode 0644 must fail closed: {msg}");
    assert!(
        msg.contains("mode") && (msg.contains("644") || msg.contains("0644")),
        "fail must name mode 0644: {msg}"
    );

    fs::set_permissions(&webhook, fs::Permissions::from_mode(0o400)).unwrap();
    fs::set_permissions(&ed25519, fs::Permissions::from_mode(0o644)).unwrap();
    let (ok_ed, msg_ed) = run_bus_owned(&tl, &webhook, &ed25519, uid, gid);
    assert!(!ok_ed, "ed25519 mode 0644 must fail closed: {msg_ed}");
    assert!(
        msg_ed.contains("ed25519") && msg_ed.contains("644") && msg_ed.contains("0400"),
        "fail must name ed25519 mode 0644 and want 0400: {msg_ed}"
    );

    fs::set_permissions(&ed25519, fs::Permissions::from_mode(0o600)).unwrap();
    let (ok_600, msg_600) = run_bus_owned(&tl, &webhook, &ed25519, uid, gid);
    assert!(!ok_600, "ed25519 mode 0600 must fail closed: {msg_600}");
    assert!(
        msg_600.contains("600") && msg_600.contains("0400"),
        "fail must name mode 600 vs 0400: {msg_600}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn symlink_empty_and_wrong_size_bus_relay_keys_fail_closed() {
    let root = tmp("s2-bus-key-edge");
    let tl = fake_toplevel(&root, true);
    let webhook = root.join("secrets/surmount-bus-relay.webhook.sec");
    let ed25519 = root.join("secrets/surmount-bus-relay.ed25519");
    let real_ed = root.join("secrets/real.ed25519");
    write_file_mode(&webhook, WEBHOOK_KEY_BYTES, 0o400);
    write_file_mode(&real_ed, ED25519_SEED_BYTES, 0o400);
    std::os::unix::fs::symlink(&real_ed, &ed25519).unwrap();
    let (uid, gid) = owner(&webhook);

    let (ok_sym, msg_sym) = run_bus_owned(&tl, &webhook, &ed25519, uid, gid);
    assert!(!ok_sym, "symlink ed25519 must fail closed: {msg_sym}");
    assert!(
        msg_sym.contains("symlink"),
        "fail must reject symlink: {msg_sym}"
    );

    fs::remove_file(&ed25519).unwrap();
    write_file_mode(&ed25519, b"", 0o400);
    let (ok_empty, msg_empty) = run_bus_owned(&tl, &webhook, &ed25519, uid, gid);
    assert!(!ok_empty, "empty ed25519 must fail closed: {msg_empty}");
    assert!(
        msg_empty.contains("empty"),
        "fail must name empty file: {msg_empty}"
    );

    fs::set_permissions(&ed25519, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&ed25519, WEBHOOK_KEY_BYTES).unwrap();
    fs::set_permissions(&ed25519, fs::Permissions::from_mode(0o400)).unwrap();
    let (ok_len, msg_len) = run_bus_owned(&tl, &webhook, &ed25519, uid, gid);
    assert!(
        !ok_len,
        "64-byte ed25519 (not 32 raw bytes) must fail closed: {msg_len}"
    );
    assert!(
        msg_len.contains(&BUS_RELAY_ED25519_SEED_BYTES.to_string())
            && msg_len.contains("init-ed25519"),
        "fail must name 32 raw bytes and init-ed25519: {msg_len}"
    );

    fs::set_permissions(&ed25519, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&ed25519, ED25519_SEED_BYTES).unwrap();
    fs::set_permissions(&ed25519, fs::Permissions::from_mode(0o400)).unwrap();

    fs::set_permissions(&webhook, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&webhook, vec![b'a'; (BUS_RELAY_MAX_KEY_BYTES + 1) as usize]).unwrap();
    fs::set_permissions(&webhook, fs::Permissions::from_mode(0o400)).unwrap();
    let (ok_big, msg_big) = run_bus_owned(&tl, &webhook, &ed25519, uid, gid);
    assert!(!ok_big, "oversized webhook key must fail closed: {msg_big}");
    assert!(
        msg_big.contains(&BUS_RELAY_MAX_KEY_BYTES.to_string()),
        "fail must name max size: {msg_big}"
    );

    fs::set_permissions(&webhook, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&webhook, WEBHOOK_KEY_BYTES).unwrap();
    fs::set_permissions(&webhook, fs::Permissions::from_mode(0o400)).unwrap();
    let (ok_pass, msg_pass) = run_bus_owned(&tl, &webhook, &ed25519, uid, gid);
    assert!(
        ok_pass,
        "valid 0400 webhook + 32-byte ed25519 must pass: {msg_pass}"
    );
    assert!(
        msg_pass.contains("bus-relay-key-preflight:") && msg_pass.contains("0400"),
        "pass line must confirm both keys: {msg_pass}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn unit_load_credential_overrides_default_paths_and_activatable_unwraps_system_symlink() {
    let root = tmp("s2-bus-custom-activatable");
    let tl = root.join("nixos-system-mail-vps");
    let sys = tl.join("etc/systemd/system");
    fs::create_dir_all(&sys).unwrap();
    fs::write(tl.join("system"), "x86_64-linux\n").unwrap();

    let custom_webhook = root.join("custom/hmac.sec");
    let custom_ed25519 = root.join("custom/host.ed25519");
    fs::write(
        sys.join("surmount-bus-relay.service"),
        format!(
            "[Service]\nType=simple\nLoadCredential={}:{}\nLoadCredential={}:{}\nExecStart=/bin/true\n",
            "webhook-key",
            custom_webhook.display(),
            "ed25519-key",
            custom_ed25519.display()
        ),
    )
    .unwrap();

    // Mimic deploy-rs activatable profile (mail-vps passes &activatable).
    let activatable = root.join("activatable-nixos-system-mail-vps");
    fs::create_dir_all(&activatable).unwrap();
    std::os::unix::fs::symlink(tl.join("system"), activatable.join("system")).unwrap();

    write_file_mode(&custom_webhook, WEBHOOK_KEY_BYTES, 0o400);
    let (uid, gid) = owner(&custom_webhook);
    let unused_default = root.join("unused-default");
    let (ok_fail, msg_fail) =
        run_bus_owned(&activatable, &unused_default, &unused_default, uid, gid);
    assert!(
        !ok_fail,
        "custom LoadCredential ed25519 missing via activatable must fail closed: {msg_fail}"
    );
    assert!(
        msg_fail.contains(custom_ed25519.to_string_lossy().as_ref())
            && msg_fail.contains("surmount-bus-relay init-ed25519 --path"),
        "fail must name custom ed25519 path and init-ed25519: {msg_fail}"
    );

    write_file_mode(&custom_ed25519, ED25519_SEED_BYTES, 0o400);
    let (ok_pass, msg_pass) =
        run_bus_owned(&activatable, &unused_default, &unused_default, uid, gid);
    assert!(
        ok_pass,
        "custom LoadCredential paths present via activatable must pass: {msg_pass}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn absent_unit_skips_even_when_key_is_missing() {
    let root = tmp("s2-bus-key-skip");
    let tl = fake_toplevel(&root, false);
    let webhook = root.join("secrets/does-not-exist.sec");
    let ed25519 = root.join("secrets/does-not-exist.ed25519");
    let (ok, msg) = run_bus_owned(&tl, &webhook, &ed25519, 0, 0);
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
fn production_script_checks_both_live_host_key_paths() {
    let script =
        bus_relay_key_preflight_script("/nix/var/nix/gcroots/per-user/root/surmount-2-toplevel");
    assert!(
        script.contains(BUS_RELAY_WEBHOOK_KEY_PATH),
        "production script must check {BUS_RELAY_WEBHOOK_KEY_PATH}: {script}"
    );
    assert!(
        script.contains(BUS_RELAY_ED25519_KEY_PATH),
        "production script must check {BUS_RELAY_ED25519_KEY_PATH}: {script}"
    );
    assert!(
        script.contains("init-key") && script.contains("init-ed25519"),
        "production script must name init-key and init-ed25519: {script}"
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

#[test]
fn activation_secrets_preflight_catches_surmount_deploy_secrets_missing_file_and_dir() {
    let root = tmp("act-deploy-secrets");
    let tl = fake_toplevel(&root, false);
    let cert = root.join("secrets/tls/cert.pem");
    let arti_dir = root.join("secrets/arti/onion-service");
    let check_script = root.join("fake-surmount-check-deploy-secrets");
    fs::write(
        &check_script,
        format!(
            "#!/bin/sh\nset -eu\nmissing=0\nif [ ! -f '{}' ]; then\n  missing=1\nfi\nif [ ! -d '{}' ]; then\n  missing=1\nfi\nexit $missing\n",
            cert.display(),
            arti_dir.display()
        ),
    )
    .unwrap();
    fs::write(
        tl.join("etc/systemd/system/surmount-deploy-secrets-check.service"),
        format!(
            "[Service]\nType=oneshot\nExecStart={}\n",
            check_script.display()
        ),
    )
    .unwrap();

    let (ok_fail, msg_fail) = run_activation_owned(&tl, 0, 0);
    assert!(
        !ok_fail,
        "missing surmountDeploySecrets paths must fail closed: {msg_fail}"
    );
    assert!(
        msg_fail.contains("surmountDeploySecrets")
            && msg_fail.contains(cert.to_string_lossy().as_ref())
            && msg_fail.contains(arti_dir.to_string_lossy().as_ref())
            && msg_fail.contains("just secrets-install-host"),
        "fail must name missing file, dir, and provisioning command: {msg_fail}"
    );

    write_file_mode(&cert, b"CERT\n", 0o640);
    fs::create_dir_all(&arti_dir).unwrap();
    let (ok_pass, msg_pass) = run_activation_owned(&tl, 0, 0);
    assert!(
        ok_pass,
        "present surmountDeploySecrets file and dir must pass: {msg_pass}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn activation_secrets_preflight_catches_activate_check_key_file_and_heartwood_exec_start_pre() {
    let root = tmp("act-check-key-file");
    let tl = fake_toplevel(&root, false);
    let ed25519 = root.join("secrets/surmount-bus-relay.ed25519");
    let radicle = root.join("heartwood/keys/radicle");

    fs::write(
        tl.join("activate"),
        format!(
            "#!/bin/sh\n/nix/store/fake-surmount-bus-relay/bin/surmount-bus-relay check-key-file --path {}\n",
            ed25519.display()
        ),
    )
    .unwrap();
    fs::write(
        tl.join("etc/systemd/system/surmount-heartwood.service"),
        format!(
            "[Service]\nExecStartPre=+/nix/store/fake-heartwood-ops/bin/surmount-heartwood-ops check-key-file --path '{}'\nExecStart=/bin/true\n",
            radicle.display()
        ),
    )
    .unwrap();

    let probe = root.join("probe-owner");
    write_file_mode(&probe, b"x", 0o400);
    let (uid, gid) = owner(&probe);

    let (ok_missing, msg_missing) = run_activation_owned(&tl, uid, gid);
    assert!(
        !ok_missing,
        "missing activate ed25519 and heartwood key must fail closed: {msg_missing}"
    );
    assert!(
        msg_missing.contains("surmount-bus-relay init-ed25519 --path")
            && msg_missing.contains("surmount-heartwood-ops init-key --path"),
        "fail must name both provisioning commands: {msg_missing}"
    );

    write_file_mode(&ed25519, ED25519_SEED_BYTES, 0o400);
    write_file_mode(&radicle, b"OPENSSH-TEST-KEY\n", 0o644);
    let (ok_mode, msg_mode) = run_activation_owned(&tl, uid, gid);
    assert!(
        !ok_mode,
        "heartwood key mode 0644 must fail closed: {msg_mode}"
    );
    assert!(
        msg_mode.contains("644") && msg_mode.contains("0600"),
        "fail must name heartwood mode 0644 vs 0600: {msg_mode}"
    );

    fs::set_permissions(&radicle, fs::Permissions::from_mode(0o600)).unwrap();
    let (ok_pass, msg_pass) = run_activation_owned(&tl, uid, gid);
    assert!(
        ok_pass,
        "valid ed25519 (0400) and heartwood (0600) keys must pass: {msg_pass}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn activation_secrets_preflight_checks_unit_creds_and_env_files() {
    let root = tmp("act-unit-creds-env");
    let tl = fake_toplevel(&root, false);
    let sys = tl.join("etc/systemd/system");

    let uptime_key = root.join("secrets/uptime-monitor/webhook.sec");
    let pg_pass = root.join("secrets/stalwart/pg.pass");
    let opt_recovery = root.join("secrets/stalwart/recovery.env");
    let httpd_env = root.join("secrets/radicle-httpd/database.env");
    let ui_session = root.join("secrets/ui/session-secret");

    fs::write(
        sys.join("surmount-uptime-monitor.service"),
        format!(
            "[Service]\nLoadCredential={}:{}\nExecStart=/bin/true\n",
            "webhook-key",
            uptime_key.display()
        ),
    )
    .unwrap();
    fs::write(
        sys.join("stalwart-mail.service"),
        format!(
            "[Service]\nLoadCredential={}:{}\nEnvironmentFile=-{}\nExecStart=/bin/true\n",
            "postgresql-password",
            pg_pass.display(),
            opt_recovery.display()
        ),
    )
    .unwrap();
    fs::write(
        sys.join("surmount-radicle-httpd.service"),
        format!(
            "[Service]\nEnvironmentFile={}\nExecStart=/bin/true\n",
            httpd_env.display()
        ),
    )
    .unwrap();
    fs::write(
        sys.join("surmount-management-ui.service"),
        format!(
            "[Unit]\nConditionPathExists={}\n[Service]\nEnvironmentFile={}\nExecStart=/bin/true\n",
            ui_session.display(),
            ui_session.display()
        ),
    )
    .unwrap();

    let probe = root.join("probe-owner");
    write_file_mode(&probe, b"x", 0o400);
    let (uid, gid) = owner(&probe);

    let (ok_fail, msg_fail) = run_activation_owned(&tl, uid, gid);
    assert!(
        !ok_fail,
        "missing mandatory LoadCredential and EnvironmentFile must fail closed: {msg_fail}"
    );
    assert!(
        msg_fail.contains(uptime_key.to_string_lossy().as_ref())
            && msg_fail.contains(pg_pass.to_string_lossy().as_ref())
            && msg_fail.contains(httpd_env.to_string_lossy().as_ref()),
        "fail must name all three missing mandatory unit secrets: {msg_fail}"
    );
    assert!(
        !msg_fail.contains(opt_recovery.to_string_lossy().as_ref()),
        "optional EnvironmentFile=- must not fail: {msg_fail}"
    );
    assert!(
        !msg_fail.contains(ui_session.to_string_lossy().as_ref()),
        "ConditionPathExists-guarded EnvironmentFile must not fail: {msg_fail}"
    );

    // Wrong mode on uptime-monitor webhook-key still fails closed.
    write_file_mode(&uptime_key, WEBHOOK_KEY_BYTES, 0o644);
    write_file_mode(&pg_pass, b"secret-pg-pass\n", 0o400);
    write_file_mode(&httpd_env, b"DATABASE_URL=postgresql://local/db\n", 0o600);
    let (ok_mode, msg_mode) = run_activation_owned(&tl, uid, gid);
    assert!(
        !ok_mode,
        "uptime-monitor webhook-key mode 0644 must fail closed: {msg_mode}"
    );
    assert!(
        msg_mode.contains("surmount-uptime-monitor.service") && msg_mode.contains("644"),
        "fail must name uptime-monitor mode 0644: {msg_mode}"
    );

    fs::set_permissions(&uptime_key, fs::Permissions::from_mode(0o400)).unwrap();
    let (ok_pass, msg_pass) = run_activation_owned(&tl, uid, gid);
    assert!(
        ok_pass,
        "valid mandatory secrets with absent optional/conditioned files must pass: {msg_pass}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn activation_secrets_preflight_catches_mail_tls_copy_destination_conflict() {
    let root = tmp("act-mail-tls-copy");
    let tl = fake_toplevel(&root, false);
    let src_cert = root.join("secrets/tls/cert.pem");
    let src_key = root.join("secrets/tls/key.pem");
    let dst = root.join("secrets/mail/tls");

    write_file_mode(&src_cert, b"CERT\n", 0o640);
    write_file_mode(&src_key, b"KEY\n", 0o600);
    write_file_mode(&dst, b"not-a-dir\n", 0o600);

    fs::write(
        tl.join("activate"),
        format!(
            "#!/bin/sh\n# surmount-mail-tls-copy\nsrcCert=\"{}\"\nsrcKey=\"{}\"\ndst=\"{}\"\n",
            src_cert.display(),
            src_key.display(),
            dst.display()
        ),
    )
    .unwrap();

    let (ok_fail, msg_fail) = run_activation_owned(&tl, 0, 0);
    assert!(
        !ok_fail,
        "regular file at surmount-mail-tls-copy dst must fail closed: {msg_fail}"
    );
    assert!(
        msg_fail.contains("surmount-mail-tls-copy") && msg_fail.contains("not a directory"),
        "fail must explain mail-tls-copy directory conflict: {msg_fail}"
    );

    fs::remove_file(&dst).unwrap();
    fs::create_dir_all(&dst).unwrap();
    let (ok_pass, msg_pass) = run_activation_owned(&tl, 0, 0);
    assert!(
        ok_pass,
        "directory at mail-tls-copy dst must pass: {msg_pass}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn activation_secrets_production_script_has_no_live_current_system_dependency() {
    let script = activation_secrets_preflight_script(
        "/nix/var/nix/gcroots/per-user/root/surmount-2-toplevel",
    );
    assert!(
        script.contains("activation-secrets-preflight:")
            && script.contains("surmountDeploySecrets")
            && script.contains("surmount-bus-relay init-ed25519 --path"),
        "production script must cover activation secrets and ed25519 remediation: {script}"
    );
    assert!(
        !script.contains("/run/current-system"),
        "script must not require live /run/current-system: {script}"
    );
}
