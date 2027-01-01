//! CLI contracts for `init-key`: flag order, refuse/overwrite, and no key
//! bytes on stdout or stderr.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::process::{Command, Output};

use surmount_bus_relay::keyfile::{KEY_FILE_MODE, init_key};
use surmount_bus_relay::testing::TempDir;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_surmount-bus-relay")
}

fn run_init_key(args: &[&str]) -> Output {
    Command::new(bin())
        .args(args)
        .output()
        .expect("run surmount-bus-relay")
}

fn captured(out: &Output) -> (String, String) {
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn assert_parse_accepted(out: &Output) {
    let (stdout, stderr) = captured(out);
    let combined = format!("{stdout}{stderr}");
    assert!(
        !combined.contains("--force needs a value"),
        "parse_flags must treat --force as a switch"
    );
    assert!(
        !combined.contains("unknown argument --force"),
        "init-key must allow --force"
    );
    assert!(
        !combined.contains("missing --path"),
        "parse_flags must keep --path when --force is also present"
    );
}

fn assert_no_key_hex(out: &Output, key: &[u8]) {
    let leak = (!key.is_empty()
        && (out.stdout.windows(key.len()).any(|w| w == key)
            || out.stderr.windows(key.len()).any(|w| w == key)))
        || contains_64_lower_hex(&out.stdout)
        || contains_64_lower_hex(&out.stderr);
    assert!(!leak, "captured stdout/stderr must not contain the key hex");
}

fn contains_64_lower_hex(bytes: &[u8]) -> bool {
    let mut run = 0usize;
    for b in bytes {
        if matches!(b, b'0'..=b'9' | b'a'..=b'f') {
            run += 1;
            if run >= 64 {
                return true;
            }
        } else {
            run = 0;
        }
    }
    false
}

fn key_layout(tag: &str) -> (TempDir, std::path::PathBuf) {
    let dir = TempDir::new(tag).expect("temp dir");
    let path = dir
        .path()
        .join("surmount")
        .join("secrets")
        .join("surmount-bus-relay.webhook.sec");
    (dir, path)
}

#[test]
fn parse_flags_force_then_path() {
    let (_dir, path) = key_layout("cli-force-path");
    let path_s = path.to_str().expect("utf-8 path");
    let out = run_init_key(&["init-key", "--force", "--path", path_s]);
    assert_parse_accepted(&out);
    if path.exists() {
        let key = fs::read(&path).expect("read key");
        assert_no_key_hex(&out, &key);
        assert_eq!(
            fs::metadata(&path).expect("meta").mode() & 0o7777,
            KEY_FILE_MODE
        );
    } else {
        assert_no_key_hex(&out, b"");
    }
}

#[test]
fn parse_flags_path_then_force() {
    let (_dir, path) = key_layout("cli-path-force");
    let path_s = path.to_str().expect("utf-8 path");
    let out = run_init_key(&["init-key", "--path", path_s, "--force"]);
    assert_parse_accepted(&out);
    if path.exists() {
        let key = fs::read(&path).expect("read key");
        assert_no_key_hex(&out, &key);
        assert_eq!(
            fs::metadata(&path).expect("meta").mode() & 0o7777,
            KEY_FILE_MODE
        );
    } else {
        assert_no_key_hex(&out, b"");
    }
}

#[test]
fn init_key_cli_stdout_stderr_omit_key_hex() {
    let (_dir, path) = key_layout("cli-no-hex");
    init_key(&path, false, None).expect("library mint");
    let key = fs::read(&path).expect("read key");
    let path_s = path.to_str().expect("utf-8 path");

    let refused = run_init_key(&["init-key", "--path", path_s]);
    assert!(!refused.status.success());
    let (_, refused_err) = captured(&refused);
    assert!(
        refused_err.contains("already exists") || refused_err.contains("--force"),
        "refuse overwrite without --force"
    );
    assert_no_key_hex(&refused, &key);

    let forced = run_init_key(&["init-key", "--path", path_s, "--force"]);
    assert_parse_accepted(&forced);
    let after = fs::read(&path).expect("read after force");
    assert_no_key_hex(&forced, &key);
    assert_no_key_hex(&forced, &after);
}
