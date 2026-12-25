//! CLI contracts from the former script/test-deploy-host.sh harness.
//! Synthetic fixtures only. Never assert secret payload bytes in output.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

const PLANTED: &str = "synthetic-not-a-real-cert";

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_surmount-deploy-host")
}

fn testdata() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata/deploy-host")
}

fn good_hl() -> PathBuf {
    testdata().join("good-host-local")
}

fn cmd() -> Command {
    let mut c = Command::new(bin());
    for k in [
        "SURMOUNT_DEPLOY_TARGET",
        "SURMOUNT_HOST_LOCAL_DIR",
        "SURMOUNT_DEPLOY_FLAKE_ATTR",
        "SURMOUNT_DEPLOY_REMOTE_DIR",
        "SURMOUNT_DEPLOY_INSTALL_SECRETS",
        "SURMOUNT_SECRETS_STAGING",
        "SURMOUNT_SECRETS_FROM_SECRET_SERVICE",
        "SURMOUNT_SECRETS_HOST_ID",
        "SURMOUNT_SECRETS_TARGET",
        "SURMOUNT_DEPLOY_SECRETS_INSTALL",
        "SURMOUNT_DEPLOY_REPO_ROOT",
        "SURMOUNT_DEPLOY_SSH_IDENTITY",
        "SURMOUNT_DEPLOY_SSH",
    ] {
        c.env_remove(k);
    }
    c
}

fn combined(out: &Output) -> String {
    let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
    s.push_str(&String::from_utf8_lossy(&out.stderr));
    s
}

fn temp_dir(label: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "surmount-deploy-host-{label}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

fn write_exec(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    write_exec_via_child_sh(&path, body);
    path
}

/// Write an executable fixture from a child sh, not from this process.
/// Tests run in parallel threads: if this process held the write fd, a
/// sibling test's fork could inherit it and the exec of the fixture would
/// fail with ETXTBSY (Text file busy). The child sh exits before this
/// returns, so no fd to the fixture is left in any process that forks.
fn write_exec_via_child_sh(path: &Path, body: &str) {
    let status = std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(r#"printf '%s' "$2" > "$1" && chmod 0755 "$1""#)
        .arg("sh")
        .arg(path)
        .arg(body)
        .status()
        .unwrap();
    assert!(
        status.success(),
        "writing {} failed: {status}",
        path.display()
    );
}

fn secrets_stub() -> PathBuf {
    let dir = temp_dir("secrets-stub");
    write_exec(
        &dir,
        "secrets-install-host",
        "#!/bin/sh\nprintf ran > \"$(dirname \"$0\")/ran\"\necho secrets-install-host \"$@\"\nexit 0\n",
    )
}

fn secrets_stub_ran(stub: &Path) -> bool {
    stub.parent().unwrap().join("ran").is_file()
}

#[test]
fn help_exits_0_and_mentions_dry_run() {
    let out = cmd().arg("--help").output().unwrap();
    assert!(out.status.success());
    let s = combined(&out);
    assert!(s.contains("--dry-run"), "{s}");
    assert!(s.contains("--install-secrets"), "{s}");
    assert!(s.contains("nix build"), "{s}");
    assert!(!s.contains("nixos-rebuild"), "{s}");
    assert!(!s.contains("python"), "{s}");
    assert!(!s.contains("do not rsync"), "{s}");
    assert!(!s.contains("Print planned commands"), "{s}");
}

#[test]
fn missing_target_fails_loud() {
    let out = cmd().arg("--dry-run").output().unwrap();
    assert!(!out.status.success());
}

#[test]
fn option_shaped_target_rejected() {
    let out = cmd()
        .args(["--dry-run", "--target", "-oProxyCommand=true"])
        .arg("--host-local")
        .arg(good_hl())
        .output()
        .unwrap();
    assert!(!out.status.success());
}

#[test]
fn dry_run_good_host_local_builds_and_does_not_switch() {
    let (mut c, ssh_log_path, rsync_log_path) = hermetic_cmd();
    let out = c
        .args(["--dry-run", "--target", "example.test"])
        .arg("--host-local")
        .arg(good_hl())
        .output()
        .unwrap();
    let s = combined(&out);
    let ssh_log = fs::read_to_string(&ssh_log_path).unwrap_or_default();
    let rsync_log = fs::read_to_string(&rsync_log_path).unwrap_or_default();
    assert!(out.status.success(), "{s}");
    assert_dry_run_builds(&ssh_log, &s);
    assert!(
        rsync_log.lines().filter(|line| !line.is_empty()).count() >= 2,
        "dry-run must rsync the public tree and host-local: {rsync_log}"
    );
    assert!(
        rsync_log.contains("secrets.yaml")
            || rsync_log.contains(".agekey")
            || rsync_log.contains("secrets/"),
        "{rsync_log}"
    );
    assert!(rsync_log.contains("host-local"), "{rsync_log}");
    assert!(rsync_log.contains("example.test"), "{rsync_log}");
    assert!(
        !s.contains("does not mention authorizedKeys"),
        "known-name layout auto-wires keys and must not warn: {s}"
    );
    assert!(!s.to_ascii_lowercase().contains("post-switch smoke"), "{s}");
    assert!(!ssh_log.contains("post-switch-smoke"), "{ssh_log}");
}

#[test]
fn root_target_dry_run_mentions_laptop_identity() {
    let home = temp_dir("ssh-home");
    fs::create_dir_all(home.join(".ssh")).unwrap();
    fs::write(home.join(".ssh/id_ed25519"), "synthetic-not-a-real-key\n").unwrap();
    let (mut c, ssh_log_path, _) = hermetic_cmd();
    let out = c
        .env("HOME", &home)
        .args(["--dry-run", "--target", "root@example.test"])
        .arg("--host-local")
        .arg(good_hl())
        .output()
        .unwrap();
    let s = combined(&out);
    let ssh_log = fs::read_to_string(&ssh_log_path).unwrap_or_default();
    assert!(out.status.success(), "{s}");
    assert_dry_run_builds(&ssh_log, &s);
    assert!(ssh_log.contains("id_ed25519"), "{ssh_log}");
    assert!(ssh_log.contains("ServerAliveInterval=30"), "{ssh_log}");
}

#[test]
fn empty_authorized_keys_fails_lockout() {
    let hl = testdata().join("empty-keys-host-local");
    let out = cmd()
        .args(["--dry-run", "--target", "example.test"])
        .arg("--host-local")
        .arg(&hl)
        .output()
        .unwrap();
    assert!(!out.status.success());
}

#[test]
fn short_placeholder_key_fails_lockout() {
    let hl = testdata().join("short-placeholder-keys-host-local");
    let out = cmd()
        .args(["--dry-run", "--target", "example.test"])
        .arg("--host-local")
        .arg(&hl)
        .output()
        .unwrap();
    assert!(!out.status.success());
}

fn refuse_into(dest: &Path) {
    let out = cmd()
        .args(["--dry-run", "--target", "example.test"])
        .arg("--host-local")
        .arg(good_hl())
        .arg("--sync-host-local-into")
        .arg(dest)
        .output()
        .unwrap();
    assert!(
        !out.status.success(),
        "expected refuse for {}: {}",
        dest.display(),
        combined(&out)
    );
}

#[test]
fn refuse_host_local_into_hosts_and_secrets_paths() {
    let tmp = temp_dir("tracked");
    fs::create_dir_all(tmp.join("hosts/mail-vps")).unwrap();
    refuse_into(&tmp.join("hosts/mail-vps"));
    refuse_into(&tmp.join("no-such-parent/hosts/mail-vps"));
    refuse_into(&tmp.join("no-such-parent/secrets/foo"));
    fs::create_dir_all(tmp.join("secrets/private")).unwrap();
    refuse_into(&tmp.join("secrets/private"));
    fs::create_dir_all(tmp.join("hosts/via-link")).unwrap();
    let link = tmp.join("innocent-link");
    std::os::unix::fs::symlink(tmp.join("hosts/via-link"), &link).unwrap();
    refuse_into(&link);

    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tracked = repo.join("hosts/mail-vps");
    if tracked.is_dir() {
        refuse_into(&tracked);
        let out = cmd()
            .current_dir(&repo)
            .args(["--dry-run", "--target", "example.test"])
            .arg("--host-local")
            .arg(good_hl())
            .args(["--sync-host-local-into", "hosts/mail-vps"])
            .output()
            .unwrap();
        assert!(!out.status.success(), "{}", combined(&out));
    }
}

#[test]
fn default_dry_run_does_not_plan_secrets_install() {
    let (mut c, ssh_log_path, _) = hermetic_cmd();
    let out = c
        .args(["--dry-run", "--target", "example.test"])
        .arg("--host-local")
        .arg(good_hl())
        .output()
        .unwrap();
    let s = combined(&out);
    let ssh_log = fs::read_to_string(&ssh_log_path).unwrap_or_default();
    assert!(out.status.success(), "{s}");
    assert_dry_run_builds(&ssh_log, &s);
    let low = s.to_ascii_lowercase();
    assert!(
        !low.contains("secrets-install-host") && !low.contains("would run secrets-install"),
        "{s}"
    );
}

#[test]
fn dry_run_build_failure_does_not_switch_or_run_smoke() {
    let (mut c, ssh_log_path, _) = hermetic_cmd();
    let out = c
        .env("SURMOUNT_TEST_REBUILD_EXIT", "1")
        .args(["--dry-run", "--target", "example.test"])
        .arg("--host-local")
        .arg(good_hl())
        .output()
        .unwrap();
    let s = combined(&out);
    let ssh_log = fs::read_to_string(&ssh_log_path).unwrap_or_default();
    assert!(!out.status.success(), "{s}");
    assert_one_bash_s(&ssh_log);
    assert!(!ssh_log.contains("nixos-rebuild"), "{ssh_log}");
    assert!(!ssh_log.contains("python"), "{ssh_log}");
    assert!(!ssh_log.contains("switch-to-configuration"), "{ssh_log}");
    assert!(
        !ssh_log.contains("/nix/var/nix/profiles/system"),
        "{ssh_log}"
    );
    assert!(!ssh_log.contains("post-switch-smoke"), "{ssh_log}");
    assert!(s.contains("nix build failed"), "{s}");
    assert!(s.contains("the running generation was not switched"), "{s}");
    assert!(!s.contains("deploy-host: nix build finished"), "{s}");
    assert!(!s.contains("nixos-rebuild"), "{s}");
    assert!(!s.to_ascii_lowercase().contains("post-switch smoke"), "{s}");
}

#[test]
fn install_secrets_without_source_fails() {
    let out = cmd()
        .args(["--dry-run", "--target", "example.test"])
        .arg("--host-local")
        .arg(good_hl())
        .args(["--install-secrets", "--secrets-host-id", "mail-lab"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let s = combined(&out).to_ascii_lowercase();
    assert!(
        s.contains("source") || s.contains("staging") || s.contains("secret-service"),
        "{s}"
    );
}

#[test]
fn install_secrets_without_host_id_fails() {
    let stg = temp_dir("empty-stage");
    let out = cmd()
        .args(["--dry-run", "--target", "example.test"])
        .arg("--host-local")
        .arg(good_hl())
        .arg("--install-secrets")
        .arg("--secrets-staging")
        .arg(&stg)
        .output()
        .unwrap();
    assert!(!out.status.success());
}

#[test]
fn missing_secrets_staging_path_fails_without_payload_leak() {
    let out = cmd()
        .args(["--dry-run", "--target", "example.test"])
        .arg("--host-local")
        .arg(good_hl())
        .args([
            "--install-secrets",
            "--secrets-host-id",
            "mail-lab",
            "--secrets-staging",
            "/no/such/surmount-s4-staging-dir",
        ])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let s = combined(&out);
    let low = s.to_ascii_lowercase();
    assert!(
        low.contains("staging dir missing") || low.contains("not a directory"),
        "{s}"
    );
    assert!(!s.contains(PLANTED));
}

#[test]
fn refuse_in_tree_secrets_staging_no_payload_leak() {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let stg = repo.join(format!(".surmount-s4-in-tree-stage-{}", std::process::id()));
    let item = stg.join("item1");
    fs::create_dir_all(&item).unwrap();
    fs::write(
        item.join("attributes"),
        "surmount.kind=tls-cert\nsurmount.host=mail-lab\nsurmount.path=/run/surmount-secrets/tls/cert.pem\n",
    )
    .unwrap();
    fs::write(item.join("secret"), format!("{PLANTED}\n")).unwrap();
    let out = cmd()
        .args(["--dry-run", "--target", "example.test"])
        .arg("--host-local")
        .arg(good_hl())
        .args(["--install-secrets", "--secrets-host-id", "mail-lab"])
        .arg("--secrets-staging")
        .arg(&stg)
        .output()
        .unwrap();
    let _ = fs::remove_dir_all(&stg);
    assert!(!out.status.success());
    let s = combined(&out);
    let low = s.to_ascii_lowercase();
    assert!(
        low.contains("outside the public git")
            || low.contains("refuse") && low.contains("staging")
            || low.contains("work tree"),
        "{s}"
    );
    assert!(!s.contains(PLANTED), "{s}");
}

fn plant_stage() -> PathBuf {
    let stg = temp_dir("s4-stage");
    let item = stg.join("item1");
    fs::create_dir_all(&item).unwrap();
    fs::write(
        item.join("attributes"),
        "surmount.kind=tls-cert\nsurmount.host=mail-lab\nsurmount.path=/run/surmount-secrets/tls/cert.pem\n",
    )
    .unwrap();
    fs::write(item.join("secret"), format!("{PLANTED}\n")).unwrap();
    stg
}

#[test]
fn opt_in_dry_run_plans_bridge_without_payload() {
    let stub = secrets_stub();
    let stg = plant_stage();
    let (mut c, ssh_log_path, _) = hermetic_cmd();
    let out = c
        .env("SURMOUNT_DEPLOY_SECRETS_INSTALL", &stub)
        .args(["--dry-run", "--target", "example.test"])
        .arg("--host-local")
        .arg(good_hl())
        .args([
            "--install-secrets",
            "--secrets-host-id",
            "mail-lab",
            "--secrets-require-kind",
            "tls-cert",
        ])
        .arg("--secrets-staging")
        .arg(&stg)
        .output()
        .unwrap();
    let s = combined(&out);
    let ssh_log = fs::read_to_string(&ssh_log_path).unwrap_or_default();
    assert!(out.status.success(), "{s}");
    assert!(s.contains("would run secrets-install-host"), "{s}");
    assert!(s.contains("--from-staging"), "{s}");
    assert!(s.contains("mail-lab"), "{s}");
    assert!(s.contains("example.test"), "{s}");
    assert!(
        s.contains("--require-kind") && s.contains("tls-cert"),
        "{s}"
    );
    assert_dry_run_builds(&ssh_log, &s);
    assert!(!secrets_stub_ran(&stub), "dry-run must not install secrets");
    assert!(!s.contains(PLANTED), "{s}");
}

#[test]
fn env_install_secrets_plans_bridge() {
    let stub = secrets_stub();
    let stg = plant_stage();
    let (mut c, ssh_log_path, _) = hermetic_cmd();
    let out = c
        .env("SURMOUNT_DEPLOY_SECRETS_INSTALL", &stub)
        .env("SURMOUNT_DEPLOY_INSTALL_SECRETS", "1")
        .env("SURMOUNT_SECRETS_STAGING", &stg)
        .env("SURMOUNT_SECRETS_HOST_ID", "mail-lab")
        .args(["--dry-run", "--target", "example.test"])
        .arg("--host-local")
        .arg(good_hl())
        .output()
        .unwrap();
    let s = combined(&out);
    let ssh_log = fs::read_to_string(&ssh_log_path).unwrap_or_default();
    assert!(out.status.success(), "{s}");
    assert!(s.contains("would run secrets-install-host"), "{s}");
    assert_dry_run_builds(&ssh_log, &s);
    assert!(!secrets_stub_ran(&stub), "dry-run must not install secrets");
    assert!(!s.contains(PLANTED));
}

#[test]
fn secret_service_only_plans_without_staging() {
    let stub = secrets_stub();
    let (mut c, ssh_log_path, _) = hermetic_cmd();
    let out = c
        .env("SURMOUNT_DEPLOY_SECRETS_INSTALL", &stub)
        .args(["--dry-run", "--target", "example.test"])
        .arg("--host-local")
        .arg(good_hl())
        .args([
            "--install-secrets",
            "--secrets-from-secret-service",
            "--secrets-host-id",
            "mail-lab",
        ])
        .output()
        .unwrap();
    let s = combined(&out);
    let ssh_log = fs::read_to_string(&ssh_log_path).unwrap_or_default();
    assert!(out.status.success(), "{s}");
    assert!(s.contains("would run secrets-install-host"), "{s}");
    assert!(s.contains("--from-secret-service"), "{s}");
    assert!(!s.contains("--from-staging"), "{s}");
    assert_dry_run_builds(&ssh_log, &s);
    assert!(!secrets_stub_ran(&stub), "dry-run must not install secrets");
}

#[test]
fn both_sources_refused() {
    let stg = plant_stage();
    let out = cmd()
        .args(["--dry-run", "--target", "example.test"])
        .arg("--host-local")
        .arg(good_hl())
        .args([
            "--install-secrets",
            "--secrets-from-secret-service",
            "--secrets-host-id",
            "mail-lab",
        ])
        .arg("--secrets-staging")
        .arg(&stg)
        .output()
        .unwrap();
    assert!(!out.status.success());
}

#[test]
fn unknown_require_kind_fails() {
    let stub = secrets_stub();
    let stg = plant_stage();
    let out = cmd()
        .env("SURMOUNT_DEPLOY_SECRETS_INSTALL", &stub)
        .args(["--dry-run", "--target", "example.test"])
        .arg("--host-local")
        .arg(good_hl())
        .args([
            "--install-secrets",
            "--secrets-host-id",
            "mail-lab",
            "--secrets-require-kind",
            "not-a-real-kind",
        ])
        .arg("--secrets-staging")
        .arg(&stg)
        .output()
        .unwrap();
    assert!(!out.status.success());
}

#[test]
fn vaultwarden_admin_and_namecheap_allowlisted() {
    let stub = secrets_stub();
    let stg = plant_stage();
    for kind in ["vaultwarden-admin", "namecheap-api"] {
        let (mut c, ssh_log_path, _) = hermetic_cmd();
        let out = c
            .env("SURMOUNT_DEPLOY_SECRETS_INSTALL", &stub)
            .args(["--dry-run", "--target", "example.test"])
            .arg("--host-local")
            .arg(good_hl())
            .args([
                "--install-secrets",
                "--secrets-host-id",
                "mail-lab",
                "--secrets-require-kind",
                kind,
            ])
            .arg("--secrets-staging")
            .arg(&stg)
            .output()
            .unwrap();
        let s = combined(&out);
        let ssh_log = fs::read_to_string(&ssh_log_path).unwrap_or_default();
        assert!(out.status.success(), "{kind}: {s}");
        assert!(s.contains("would run secrets-install-host"), "{s}");
        assert!(s.contains("--require-kind") && s.contains(kind), "{s}");
        assert_dry_run_builds(&ssh_log, &s);
        assert!(!secrets_stub_ran(&stub), "dry-run must not install secrets");
        assert!(!s.contains(PLANTED), "{s}");
    }
}

fn fake_ssh(dir: &Path) -> (PathBuf, PathBuf) {
    let log = dir.join("ssh.log");
    let script = write_exec(
        dir,
        "fake-ssh",
        r#"#!/bin/sh
log="$SURMOUNT_TEST_SSH_LOG"
printf '%s\n' "$*" >> "$log"
last=""
for a in "$@"; do
  last=$a
done
# Last argument -s is the bash -s argv. The POSIX script is not an argument.
case "$last" in
  -s)
    exit "${SURMOUNT_TEST_REBUILD_EXIT:-0}"
    ;;
  *post-switch-smoke*|*surmount-deploy-host-post-switch-smoke*)
    exit "${SURMOUNT_TEST_SMOKE_EXIT:-0}"
    ;;
  *)
    exit "${SURMOUNT_TEST_OTHER_EXIT:-0}"
    ;;
esac
"#,
    );
    (script, log)
}

fn lines_containing(log: &str, needle: &str) -> usize {
    log.lines().filter(|line| line.contains(needle)).count()
}

/// Fake rsync plus the fake ssh, so a dry-run test does not touch the network.
fn hermetic_cmd() -> (Command, PathBuf, PathBuf) {
    let dir = temp_dir("hermetic");
    let (ssh, ssh_log) = fake_ssh(&dir);
    let rsync_log = dir.join("rsync.log");
    write_exec(
        &dir,
        "rsync",
        "#!/bin/sh\nlog=\"$SURMOUNT_TEST_RSYNC_LOG\"\nprintf '%s\\n' \"$*\" >> \"$log\"\nexit 0\n",
    );
    let mut c = cmd();
    let path = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".to_string());
    c.env("PATH", format!("{}:{path}", dir.display()));
    c.env("SURMOUNT_DEPLOY_SSH", &ssh);
    c.env("SURMOUNT_TEST_SSH_LOG", &ssh_log);
    c.env("SURMOUNT_TEST_RSYNC_LOG", &rsync_log);
    (c, ssh_log, rsync_log)
}

/// Remote argv for the build and the switch. The POSIX script is not an
/// argument, so the ssh log does not carry that script text.
const BASH_S_ARGV: &str = "/run/current-system/sw/bin/bash -s";

fn assert_one_bash_s(log: &str) {
    assert!(log.contains(BASH_S_ARGV), "{log}");
    assert_eq!(lines_containing(log, BASH_S_ARGV), 1, "{log}");
    assert!(!log.contains("fish"), "{log}");
    assert!(!log.contains("set deploy_host_gccarch_feature"), "{log}");
}

fn assert_dry_run_builds(ssh_log: &str, out: &str) {
    assert_one_bash_s(ssh_log);
    assert!(!ssh_log.contains("nixos-rebuild"), "{ssh_log}");
    assert!(!ssh_log.contains("python"), "{ssh_log}");
    assert!(!ssh_log.contains("switch-to-configuration"), "{ssh_log}");
    assert!(
        !ssh_log.contains("/nix/var/nix/profiles/system"),
        "{ssh_log}"
    );
    assert!(!ssh_log.contains("post-switch-smoke"), "{ssh_log}");
    assert!(
        !ssh_log.contains("surmount-deploy-host-post-switch-smoke"),
        "{ssh_log}"
    );
    assert!(
        out.contains("deploy-host: nix build finished; the running generation was not switched"),
        "{out}"
    );
    assert!(!out.contains("nixos-rebuild"), "{out}");
    assert!(!out.contains("switch-to-configuration"), "{out}");
}

fn deploy_with_fake_ssh(rebuild_exit: &str, smoke_exit: &str) -> (Output, String) {
    let dir = temp_dir("fake-ssh");
    let (script, log) = fake_ssh(&dir);
    let out = cmd()
        .env("SURMOUNT_DEPLOY_SSH", &script)
        .env("SURMOUNT_TEST_SSH_LOG", &log)
        .env("SURMOUNT_TEST_REBUILD_EXIT", rebuild_exit)
        .env("SURMOUNT_TEST_SMOKE_EXIT", smoke_exit)
        .args([
            "--target",
            "example.test",
            "--skip-sync",
            "--skip-host-local-check",
        ])
        .output()
        .unwrap();
    let logged = fs::read_to_string(&log).unwrap_or_default();
    (out, logged)
}

#[test]
fn switch_ssh_drop_does_not_start_a_second_switch() {
    let (out, log) = deploy_with_fake_ssh("255", "0");
    let s = combined(&out);
    assert!(!out.status.success(), "{s}");
    assert!(s.contains("connection failed"), "{s}");
    assert!(s.contains("not starting a second switch"), "{s}");
    assert_one_bash_s(&log);
    assert_eq!(lines_containing(&log, "nixos-rebuild"), 0, "{log}");
    assert!(!log.contains("python"), "{log}");
    assert_eq!(lines_containing(&log, "post-switch-smoke"), 0, "{log}");
}

#[test]
fn rebuild_exit_runs_smoke_once_and_is_not_a_connection_failure() {
    let (out, log) = deploy_with_fake_ssh("1", "0");
    let s = combined(&out);
    assert!(!out.status.success(), "{s}");
    assert!(s.contains("nix build failed"), "{s}");
    assert!(!s.contains("nixos-rebuild"), "{s}");
    assert!(!s.contains("connection failed"), "{s}");
    assert_one_bash_s(&log);
    assert_eq!(lines_containing(&log, "nixos-rebuild"), 0, "{log}");
    assert!(!log.contains("python"), "{log}");
    assert_eq!(lines_containing(&log, "post-switch-smoke"), 1, "{log}");
}

#[test]
fn finished_rebuild_runs_smoke_and_can_succeed() {
    let (out, log) = deploy_with_fake_ssh("0", "0");
    let s = combined(&out);
    assert!(out.status.success(), "{s}");
    assert_one_bash_s(&log);
    assert!(!log.contains("nixos-rebuild"), "{log}");
    assert!(!log.contains("python"), "{log}");
    assert_eq!(lines_containing(&log, "nixos-rebuild"), 0, "{log}");
    assert_eq!(lines_containing(&log, "post-switch-smoke"), 1, "{log}");
}

/// Root on surmount-1 logs in with fish. Fish cannot parse
/// `if ...; then ...; fi`. The remote smoke command must be an explicit
/// `bash -c` so the login shell is not the parser. A bare if is the
/// failure. `bash -s` stays the switch script, not this command.
#[test]
fn post_switch_smoke_remote_command_is_explicit_bash_not_a_bare_if() {
    let (out, log) = deploy_with_fake_ssh("0", "0");
    let s = combined(&out);
    assert!(out.status.success(), "{s}");
    let smoke_lines: Vec<&str> = log
        .lines()
        .filter(|line| line.contains("surmount-deploy-host-post-switch-smoke"))
        .collect();
    assert_eq!(
        smoke_lines.len(),
        1,
        "expected one remote smoke command: {log}"
    );
    let line = smoke_lines[0];
    let if_at = line
        .find("if command -v")
        .expect("smoke command contains if");
    let before = &line[..if_at];
    assert!(
        before.contains("/run/current-system/sw/bin/bash -c"),
        "bare if/fi is parsed by the login shell; invoke bash -c before the if: {line}"
    );
    assert!(
        !line.contains("/run/current-system/sw/bin/bash -s"),
        "do not send the smoke command as bash -s: {line}"
    );
}

#[test]
fn smoke_ssh_drop_does_not_start_a_second_switch() {
    let (out, log) = deploy_with_fake_ssh("0", "255");
    let s = combined(&out);
    assert!(!out.status.success(), "{s}");
    assert!(s.contains("connection failed"), "{s}");
    assert!(s.contains("not starting a second switch"), "{s}");
    assert_one_bash_s(&log);
    assert_eq!(lines_containing(&log, "nixos-rebuild"), 0, "{log}");
    assert!(!log.contains("python"), "{log}");
    assert_eq!(lines_containing(&log, "post-switch-smoke"), 3, "{log}");
}

/// Fake ssh that records whether the booted generation moved.
/// The last argument `-s` is the bash invocation of the switch. That arm
/// prints `synthetic-rebuild-error: switch exit 1` on stderr and
/// `synthetic-built-generation:` / `synthetic-booted-generation:` on stdout.
/// A later `readlink` or `surmount-test-booted-generation` prints the booted number.
fn fake_ssh_generation(dir: &Path) -> (PathBuf, PathBuf) {
    let log = dir.join("ssh.log");
    let script = write_exec(
        dir,
        "fake-ssh-generation",
        r#"#!/bin/sh
log="$SURMOUNT_TEST_SSH_LOG"
state="$SURMOUNT_TEST_GENERATION_STATE"
printf '%s\n' "$*" >> "$log"
last=""
for a in "$@"; do
  last=$a
done
# Last argument -s is the bash -s argv. The POSIX script is not an argument.
case "$last" in
  -s)
    echo "synthetic-rebuild-error: switch exit 1" >&2
    if [ "${SURMOUNT_TEST_GENERATION_CHANGED:-0}" = "1" ]; then
      printf '%s\n' 67 > "$state/booted"
      printf '%s\n' 67 > "$state/built"
      echo "synthetic-built-generation: 67"
      echo "synthetic-booted-generation: 67"
    else
      printf '%s\n' 66 > "$state/booted"
      printf '%s\n' unchanged > "$state/built"
      echo "synthetic-built-generation: unchanged"
      echo "synthetic-booted-generation: 66"
    fi
    exit "${SURMOUNT_TEST_REBUILD_EXIT:-1}"
    ;;
  *post-switch-smoke*|*surmount-deploy-host-post-switch-smoke*)
    exit "${SURMOUNT_TEST_SMOKE_EXIT:-0}"
    ;;
  *readlink*|*surmount-test-booted-generation*)
    cat "$state/booted"
    exit 0
    ;;
  *)
    exit "${SURMOUNT_TEST_OTHER_EXIT:-0}"
    ;;
esac
"#,
    );
    (script, log)
}

fn deploy_with_generation_exit(changed: &str, rebuild_exit: &str) -> (Output, String, PathBuf) {
    let dir = temp_dir("fake-ssh-gen");
    let state = dir.join("state");
    fs::create_dir_all(&state).unwrap();
    fs::write(state.join("booted"), "66\n").unwrap();
    fs::write(state.join("built"), "unchanged\n").unwrap();
    let (script, log) = fake_ssh_generation(&dir);
    let out = cmd()
        .env("SURMOUNT_DEPLOY_SSH", &script)
        .env("SURMOUNT_TEST_SSH_LOG", &log)
        .env("SURMOUNT_TEST_GENERATION_STATE", &state)
        .env("SURMOUNT_TEST_GENERATION_CHANGED", changed)
        .env("SURMOUNT_TEST_REBUILD_EXIT", rebuild_exit)
        .env("SURMOUNT_TEST_SMOKE_EXIT", "0")
        .args([
            "--target",
            "example.test",
            "--skip-sync",
            "--skip-host-local-check",
        ])
        .output()
        .unwrap();
    let logged = fs::read_to_string(&log).unwrap_or_default();
    (out, logged, state)
}

fn deploy_with_generation(changed: &str) -> (Output, String, PathBuf) {
    deploy_with_generation_exit(changed, "1")
}

#[test]
fn smoke_exit_0_and_changed_generation_stays_process_failure_when_switch_nonzero() {
    let (out, log, state) = deploy_with_generation("1");
    let s = combined(&out);
    let booted = fs::read_to_string(state.join("booted")).unwrap_or_default();
    assert!(
        booted.contains("67"),
        "fixture must move the booted generation to 67: {booted}"
    );
    assert!(
        !out.status.success(),
        "a non-zero switch must fail the process even when smoke exits 0 and the generation matches: {s}"
    );
    assert!(
        s.contains("nix build failed"),
        "nix build failure must stay visible: {s}"
    );
    assert!(
        s.contains("deploy-host: post-switch smoke exit=0"),
        "smoke still runs after a non-zero switch: {s}"
    );
    assert_one_bash_s(&log);
    assert_eq!(lines_containing(&log, "nixos-rebuild"), 0, "{log}");
    assert!(!log.contains("python"), "{log}");
    assert!(lines_containing(&log, "post-switch-smoke") >= 1, "{log}");
}

#[test]
fn smoke_exit_0_and_unchanged_generation_stays_exit_1_with_rebuild_error() {
    let (out, _log, state) = deploy_with_generation("0");
    let s = combined(&out);
    let booted = fs::read_to_string(state.join("booted")).unwrap_or_default();
    assert!(
        booted.contains("66"),
        "fixture must leave the booted generation at 66: {booted}"
    );
    assert!(
        !booted.contains("67"),
        "unchanged fixture must not publish 67: {booted}"
    );
    assert!(
        !out.status.success(),
        "smoke exit 0 must stay recipe exit 1 when the booted generation did not change: {s}"
    );
    assert!(
        s.contains("nix build failed"),
        "nix build failure must stay visible: {s}"
    );
    assert!(!s.contains("nixos-rebuild"), "{s}");
    assert!(
        s.contains("synthetic-rebuild-error: switch exit 1"),
        "rebuild error text must not be swallowed: {s}"
    );
    assert!(!s.contains("connection failed"), "{s}");
}

/// Switch exit 4 is what nixos-rebuild returns when switch-to-configuration
/// reports a failed unit. Smoke 0 and a matching generation must not make
/// that process look successful.
#[test]
fn crash_loop_switch_exit_4_smoke_0_is_not_process_success() {
    let (out, log, state) = deploy_with_generation_exit("1", "4");
    let s = combined(&out);
    let booted = fs::read_to_string(state.join("booted")).unwrap_or_default();
    assert!(
        booted.contains("67"),
        "fixture must move the booted generation to 67: {booted}"
    );
    assert!(
        s.contains("deploy-host: nix build exit=4"),
        "the switch exit must stay visible: {s}"
    );
    assert!(
        s.contains("deploy-host: post-switch smoke exit=0"),
        "smoke still runs after a non-zero switch: {s}"
    );
    assert!(
        !out.status.success(),
        "switch exit 4 must fail the process even when post-switch smoke exits 0 and the generation matches: {s}"
    );
    assert!(
        s.contains("nix build failed"),
        "a non-zero switch must be reported as a failed deploy: {s}"
    );
    assert_one_bash_s(&log);
    assert!(!log.contains("python"), "{log}");
    assert!(lines_containing(&log, "post-switch-smoke") >= 1, "{log}");
}
