//! Hermetic `ensure` contracts. Fake `nix-store` and `nix` on PATH only.
//! Never a live nix-daemon.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

const NAME: &str = "surmount-builder-2";

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_surmount-nix-store-key")
}

fn temp_dir(label: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "surmount-nix-store-key-{label}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

/// Write an executable fixture from a child sh, not from this process.
/// Tests run in parallel threads: if this process held the write fd, a
/// sibling test's fork could inherit it and the exec of the fixture would
/// fail with ETXTBSY (Text file busy). The child sh exits before this
/// returns, so no fd to the fixture is left in any process that forks.
fn write_exec_via_child_sh(path: impl AsRef<Path>, body: impl AsRef<str>) {
    let path = path.as_ref();
    let status = Command::new("/bin/sh")
        .arg("-c")
        .arg(r#"printf '%s' "$2" > "$1" && chmod 0755 "$1""#)
        .arg("sh")
        .arg(path)
        .arg(body.as_ref())
        .status()
        .unwrap();
    assert!(
        status.success(),
        "writing {} failed: {status}",
        path.display()
    );
}

const FAKE_NIX_STORE: &str = r#"#!/bin/sh
set -eu
state=${SURMOUNT_NIX_STORE_KEY_FAKE_STATE:?}
printf '%s\n' "$*" >> "$state/nix-store.argv"
if [ "${1-}" = "--generate-binary-cache-key" ]; then
  name=$2
  secret=$3
  public=$4
  printf '%s\n' "$name:c2VjcmV0" > "$secret"
  printf '%s\n' "$name:cHVibGlj" > "$public"
  printf '%s\n' generate >> "$state/generate.marker"
  exit 0
fi
printf '%s\n' "unexpected nix-store argv: $*" >&2
exit 1
"#;

const FAKE_NIX: &str = r#"#!/bin/sh
set -eu
state=${SURMOUNT_NIX_STORE_KEY_FAKE_STATE:?}
printf '%s\n' "$*" >> "$state/nix.argv"
if [ "${1-}" = "key" ] && [ "${2-}" = "convert-secret-to-public" ]; then
  IFS= read -r line || true
  name=${line%%:*}
  printf '%s\n' "$name:cHVibGlj"
  printf '%s\n' convert >> "$state/convert.marker"
  exit 0
fi
printf '%s\n' "unexpected nix argv: $*" >&2
exit 1
"#;

struct Fixture {
    root: PathBuf,
    secret: PathBuf,
    public: PathBuf,
}

fn install_fakes(root: &Path) {
    let bin_dir = root.join("bin");
    let state = root.join("state");
    fs::create_dir_all(&bin_dir).unwrap();
    fs::create_dir_all(&state).unwrap();
    write_exec_via_child_sh(bin_dir.join("nix-store"), FAKE_NIX_STORE);
    write_exec_via_child_sh(bin_dir.join("nix"), FAKE_NIX);
}

fn fixture(label: &str) -> Fixture {
    let root = temp_dir(label);
    let keys = root.join("keys");
    fs::create_dir_all(&keys).unwrap();
    install_fakes(&root);
    Fixture {
        secret: keys.join("secret"),
        public: keys.join("public"),
        root,
    }
}

fn run_ensure(fix: &Fixture) -> Output {
    run_ensure_paths(fix, &fix.secret, &fix.public)
}

fn run_ensure_paths(fix: &Fixture, secret: &Path, public: &Path) -> Output {
    let bin_dir = fix.root.join("bin");
    let state = fix.root.join("state");
    Command::new(bin())
        .args([
            "ensure",
            "--name",
            NAME,
            "--secret",
            secret.to_str().expect("utf-8 secret path"),
            "--public",
            public.to_str().expect("utf-8 public path"),
        ])
        .env("PATH", &bin_dir)
        .env("SURMOUNT_NIX_STORE_KEY_FAKE_STATE", &state)
        .env_remove("NIX_REMOTE")
        .output()
        .expect("run surmount-nix-store-key")
}

fn captured(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn generate_count(fix: &Fixture) -> usize {
    let p = fix.root.join("state/generate.marker");
    match fs::read_to_string(p) {
        Ok(s) => s.lines().filter(|l| *l == "generate").count(),
        Err(_) => 0,
    }
}

fn convert_count(fix: &Fixture) -> usize {
    let p = fix.root.join("state/convert.marker");
    match fs::read_to_string(p) {
        Ok(s) => s.lines().filter(|l| *l == "convert").count(),
        Err(_) => 0,
    }
}

fn file_mode(path: &Path) -> u32 {
    fs::symlink_metadata(path).expect("metadata").mode() & 0o7777
}

#[test]
fn ensure_creates_when_absent() {
    let fix = fixture("creates");
    let out = run_ensure(&fix);
    assert!(
        out.status.success(),
        "stderr={} stdout={}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    let secret = fs::read_to_string(&fix.secret).expect("read secret");
    let public = fs::read_to_string(&fix.public).expect("read public");
    assert!(secret.starts_with(&format!("{NAME}:")), "secret={secret:?}");
    assert!(public.starts_with(&format!("{NAME}:")), "public={public:?}");
    assert_eq!(generate_count(&fix), 1);
    assert_eq!(convert_count(&fix), 0);
    let argv = fs::read_to_string(fix.root.join("state/nix-store.argv")).expect("argv");
    assert!(
        argv.contains("--generate-binary-cache-key"),
        "nix-store argv={argv:?}"
    );
}

#[test]
fn ensure_second_call_leaves_secret_bytes_unchanged() {
    let fix = fixture("bytes");
    let first = run_ensure(&fix);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let unique = b"unique-secret-bytes-must-not-change\n";
    // Secret is 0400 after ensure; owner-write is required to plant unique bytes.
    fs::set_permissions(&fix.secret, fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(&fix.secret, unique).expect("overwrite secret for uniqueness");
    let second = run_ensure(&fix);
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    let after = fs::read(&fix.secret).expect("read secret after second ensure");
    assert_eq!(after, unique);
}

#[test]
fn ensure_does_not_call_generate_when_secret_exists() {
    let fix = fixture("nogen");
    let first = run_ensure(&fix);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert_eq!(generate_count(&fix), 1);
    let second = run_ensure(&fix);
    assert!(
        second.status.success(),
        "{}",
        String::from_utf8_lossy(&second.stderr)
    );
    assert_eq!(generate_count(&fix), 1);
    let argv = fs::read_to_string(fix.root.join("state/nix-store.argv")).expect("argv");
    let generate_argv = argv
        .lines()
        .filter(|l| l.contains("--generate-binary-cache-key"))
        .count();
    assert_eq!(generate_argv, 1);
}

#[test]
fn ensure_refuses_store_path_destination() {
    let fix = fixture("store");
    let store_secret = PathBuf::from(
        "/nix/store/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-surmount-nix-store-key-test-secret",
    );
    let store_public = PathBuf::from(
        "/nix/store/ffffffffffffffffffffffffffffffff-surmount-nix-store-key-test-public",
    );
    let secret_out = run_ensure_paths(&fix, &store_secret, &fix.public);
    assert!(!secret_out.status.success());
    let secret_err = captured(&secret_out);
    assert!(
        secret_err.contains("/nix/store"),
        "stderr+stdout={secret_err}"
    );
    assert_eq!(generate_count(&fix), 0);

    let public_out = run_ensure_paths(&fix, &fix.secret, &store_public);
    assert!(!public_out.status.success());
    let public_err = captured(&public_out);
    assert!(
        public_err.contains("/nix/store"),
        "stderr+stdout={public_err}"
    );
    assert_eq!(generate_count(&fix), 0);
    assert!(!fix.secret.exists());
    assert!(!fix.public.exists());
}

#[test]
fn ensure_refuses_symlink_secret() {
    let fix = fixture("symlink");
    let target = fix.root.join("keys/target");
    fs::write(&target, b"pre-existing-target\n").expect("write symlink target");
    symlink(&target, &fix.secret).expect("symlink secret");
    let out = run_ensure(&fix);
    assert!(!out.status.success());
    let err = captured(&out).to_ascii_lowercase();
    assert!(err.contains("symlink"), "stderr+stdout={err}");
    assert_eq!(generate_count(&fix), 0);
    let target_bytes = fs::read(&target).expect("read target");
    assert_eq!(target_bytes, b"pre-existing-target\n");
    assert!(!fix.public.exists());
}

#[test]
fn ensure_sets_modes_0400_0444() {
    let fix = fixture("modes");
    let out = run_ensure(&fix);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(file_mode(&fix.secret), 0o400);
    assert_eq!(file_mode(&fix.public), 0o444);
}

#[test]
fn ensure_refuses_overwrite_flag() {
    let fix = fixture("force");
    let bin_dir = fix.root.join("bin");
    let state = fix.root.join("state");
    let out = Command::new(bin())
        .args([
            "ensure",
            "--name",
            NAME,
            "--secret",
            fix.secret.to_str().unwrap(),
            "--public",
            fix.public.to_str().unwrap(),
            "--force",
        ])
        .env("PATH", &bin_dir)
        .env("SURMOUNT_NIX_STORE_KEY_FAKE_STATE", &state)
        .output()
        .expect("run with --force");
    assert!(!out.status.success());
    let err = captured(&out);
    assert!(
        err.contains("overwrite") || err.contains("--force"),
        "stderr+stdout={err}"
    );
    assert_eq!(generate_count(&fix), 0);
}

#[test]
fn ensure_derives_public_without_generate() {
    let fix = fixture("convert");
    fs::write(&fix.secret, format!("{NAME}:c2VjcmV0\n")).expect("seed secret");
    let out = run_ensure(&fix);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(generate_count(&fix), 0);
    assert_eq!(convert_count(&fix), 1);
    let public = fs::read_to_string(&fix.public).expect("read public");
    assert!(public.starts_with(&format!("{NAME}:")), "public={public:?}");
    let secret = fs::read_to_string(&fix.secret).expect("read secret");
    assert_eq!(secret, format!("{NAME}:c2VjcmV0\n"));
    assert_eq!(file_mode(&fix.secret), 0o400);
    assert_eq!(file_mode(&fix.public), 0o444);
}

#[test]
fn ensure_mkdir_conventional_parent_modes() {
    let root = temp_dir("parents");
    install_fakes(&root);
    let secret = root.join("lib/surmount/secrets/builder.secret");
    let public = root.join("lib/surmount/secrets/builder.public");
    let fix = Fixture {
        root,
        secret,
        public,
    };
    let out = run_ensure(&fix);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let surmount = fix.root.join("lib/surmount");
    let secrets = fix.root.join("lib/surmount/secrets");
    assert_eq!(file_mode(&surmount), 0o755);
    assert_eq!(file_mode(&secrets), 0o700);
}
