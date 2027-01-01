//! Generation-exit contract formerly in generation_exit_contract.sh.
//! Smoke 0 plus a nonzero switch stays a process failure. Synthetic
//! fixtures only.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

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
        "surmount-generation-exit-{label}-{}-{}",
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

fn lines_containing(log: &str, needle: &str) -> usize {
    log.lines().filter(|line| line.contains(needle)).count()
}

const BASH_S_ARGV: &str = "/run/current-system/sw/bin/bash -s";

fn assert_one_bash_s(log: &str) {
    assert!(log.contains(BASH_S_ARGV), "{log}");
    assert_eq!(lines_containing(log, BASH_S_ARGV), 1, "{log}");
}

fn deploy_with_generation_exit(changed: &str, rebuild_exit: &str) -> (Output, String, PathBuf) {
    let dir = temp_dir("generation");
    let state = dir.join("state");
    fs::create_dir_all(&state).unwrap();
    fs::write(state.join("booted"), "66\n").unwrap();
    let ssh = write_exec(
        &dir,
        "fake-ssh",
        r#"#!/bin/sh
log="$SURMOUNT_TEST_SSH_LOG"
printf '%s\n' "$*" >> "$log"
state="$SURMOUNT_TEST_GEN_STATE"
last=""
for a in "$@"; do
  last=$a
done
case "$last" in
  -s)
    if [ "${SURMOUNT_TEST_CHANGED:-0}" = 1 ]; then
      printf '67\n' > "$state/booted"
    fi
    echo "synthetic-rebuild-error: switch exit ${SURMOUNT_TEST_REBUILD_EXIT:-1}" >&2
    exit "${SURMOUNT_TEST_REBUILD_EXIT:-1}"
    ;;
  *post-switch-smoke*|*surmount-deploy-host-post-switch-smoke*)
    exit 0
    ;;
  *)
    if [ -f "$state/booted" ]; then
      cat "$state/booted"
    fi
    exit 0
    ;;
esac
"#,
    );
    for name in ["nix", "rsync", "git", "ssh", "scp", "jq", "gnutar", "bash"] {
        write_exec(&dir, name, "#!/bin/sh\nexit 0\n");
    }
    let ssh_log = dir.join("ssh.log");
    let mut c = cmd();
    let path = std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".to_string());
    c.env("PATH", format!("{}:{path}", dir.display()));
    c.env("SURMOUNT_DEPLOY_SSH", &ssh);
    c.env("SURMOUNT_TEST_SSH_LOG", &ssh_log);
    c.env("SURMOUNT_TEST_GEN_STATE", &state);
    c.env("SURMOUNT_TEST_CHANGED", changed);
    c.env("SURMOUNT_TEST_REBUILD_EXIT", rebuild_exit);
    let out = c
        .args(["--target", "example.test"])
        .arg("--host-local")
        .arg(good_hl())
        .output()
        .unwrap();
    let log = fs::read_to_string(&ssh_log).unwrap_or_default();
    (out, log, dir)
}

#[test]
fn generation_exit_contract_sh_is_gone() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/generation_exit_contract.sh");
    assert!(
        !path.exists(),
        "generation_exit_contract.sh must be deleted; unique remaining is this Rust test"
    );
}

#[test]
fn smoke_exit_0_and_changed_generation_stays_process_failure_when_switch_nonzero() {
    let (out, log, dir) = deploy_with_generation_exit("1", "1");
    let s = combined(&out);
    assert!(!out.status.success(), "{s}");
    assert_one_bash_s(&log);
    assert!(
        s.contains("nix build failed") || s.contains("synthetic-rebuild-error"),
        "{s}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn smoke_exit_0_and_unchanged_generation_stays_exit_1_with_rebuild_error() {
    let (out, log, dir) = deploy_with_generation_exit("0", "1");
    let s = combined(&out);
    assert!(!out.status.success(), "{s}");
    assert_one_bash_s(&log);
    assert!(s.contains("synthetic-rebuild-error: switch exit 1"), "{s}");
    let _ = fs::remove_dir_all(&dir);
}
