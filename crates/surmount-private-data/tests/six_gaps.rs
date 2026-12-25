//! Dest-contracts for the six HB-1 secret-scan gaps.
//!
//! Fixtures are synthetic. Hits print class + path only.

use std::fs;
use std::io::Write;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_private_data::{
    Gate, Hit, SOURCE_STAMP, ZERO_OID, compiled_source_stamp, derive_source_stamp, format_hit,
    is_fixture_path, is_scanner_tool_path, scan_named,
};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_surmount-private-data")
}

fn crate_testdata() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata")
}

fn hook_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../script/git-hooks/pre-commit")
}

fn pre_push_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../script/git-hooks/pre-push")
}

fn source_stamp_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("source-stamp.txt")
}

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn load(name: &str) -> (String, Vec<u8>) {
    let p = crate_testdata().join(name);
    let bytes = fs::read(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()));
    (name.to_string(), bytes)
}

/// First non-comment line of a fixture: the synthetic payload that
/// `assert_no_payload` must never see echoed. Read from the fixture so the
/// secret-shaped literal lives in one file only.
fn fixture_payload(name: &str) -> String {
    let (_, bytes) = load(name);
    let text = String::from_utf8(bytes).expect("fixture is utf-8");
    let payload = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .unwrap_or_else(|| panic!("fixture {name} has no payload line"))
        .to_string();
    assert!(!payload.is_empty(), "fixture {name} payload is empty");
    payload
}

fn classes(hits: &[Hit]) -> Vec<&str> {
    hits.iter().map(|h| h.class).collect()
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root")
}

/// Prefixes that form a live secret, hash, SSH, or alphabet shape when a
/// following string is glued on. Built at runtime so this dest-test source is
/// not itself a plus/concat split.
fn split_secret_prefixes() -> &'static [&'static str] {
    &[
        "AKIA",
        "ASIA",
        "ghp_",
        "gho_",
        "ghu_",
        "ghr_",
        "ghs_",
        "github_pat_",
        "sk_live_",
        "xai-",
        "glpat-",
        "npm_",
        "AGE-SECRET-KEY-",
        "password = ",
        "sha256-",
        "sha512-",
        "ssh-ed25519",
        "ssh-rsa",
        "AAAAC3Nza",
        "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
    ]
}

fn quoted_prefix(prefix: &str) -> String {
    format!("\"{prefix}\"")
}

/// `"prefix` at the start of a double-quoted string, then `+` / `++` then `"`.
fn plus_split_of(text: &str, prefix: &str) -> bool {
    let start = format!("\"{prefix}");
    let mut from = 0;
    while let Some(off) = text[from..].find(&start) {
        let after_start = from + off + start.len();
        let Some(close) = text[after_start..].find('"') else {
            from += off + 1;
            continue;
        };
        let rest = text[after_start + close + 1..].trim_start();
        let rest = if let Some(r) = rest.strip_prefix("++") {
            r
        } else if let Some(r) = rest.strip_prefix('+') {
            r
        } else {
            from += off + 1;
            continue;
        };
        if rest.trim_start().starts_with('"') {
            return true;
        }
        from += off + 1;
    }
    false
}

/// `concat!("prefix...", "...")` including a longer first string that starts
/// with the prefix (SSH `AAAA`/`C3Nza` pieces).
fn concat_macro_split_of(text: &str, prefix: &str) -> bool {
    let start = format!("\"{prefix}");
    let mut from = 0;
    while let Some(off) = text[from..].find("concat!") {
        let after = from + off + "concat!".len();
        let rest = text[after..].trim_start();
        let Some(rest) = rest.strip_prefix('(') else {
            from += off + 1;
            continue;
        };
        let rest = rest.trim_start();
        if rest.starts_with(&start) {
            let after_start = &rest[start.len()..];
            if let Some(close) = after_start.find('"') {
                let after_q = after_start[close + 1..].trim_start();
                if let Some(after_comma) = after_q.strip_prefix(',')
                    && after_comma.trim_start().starts_with('"')
                {
                    return true;
                }
            }
        }
        from += off + 1;
    }
    false
}

fn split_secret_literal_hits(rel: &str, text: &str) -> Vec<String> {
    let mut hits = Vec::new();
    for prefix in split_secret_prefixes() {
        if plus_split_of(text, prefix) {
            hits.push(format!("{rel}: plus-split"));
        }
        if concat_macro_split_of(text, prefix) {
            hits.push(format!("{rel}: concat-split"));
        }
    }
    hits
}

fn run_paths(paths: &[&Path]) -> std::process::Output {
    let mut cmd = Command::new(bin());
    cmd.arg("--paths");
    for p in paths {
        cmd.arg(p);
    }
    cmd.output().expect("run --paths")
}

fn git_in(dir: &Path) -> Command {
    let mut c = Command::new("git");
    c.current_dir(dir);
    c.env("GIT_CONFIG_NOSYSTEM", "1");
    c.env("GIT_CONFIG_GLOBAL", "/dev/null");
    c.env("GIT_CONFIG_SYSTEM", "/dev/null");
    c.env("GIT_TERMINAL_PROMPT", "0");
    c.env("GNUPGHOME", dir.join(".gnupg"));
    c
}

static SEQ: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let p = std::env::temp_dir().join(format!("surmount-private-data-gaps-{label}-{n}-{nanos}"));
    fs::create_dir_all(&p).unwrap();
    p
}

fn git_init(dir: &Path) {
    assert!(
        git_in(dir)
            .args(["init", "-b", "main"])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        git_in(dir)
            .args(["config", "user.email", "test@example.invalid"])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        git_in(dir)
            .args(["config", "user.name", "Test"])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        git_in(dir)
            .args(["config", "commit.gpgsign", "false"])
            .status()
            .unwrap()
            .success()
    );
}

fn git_commit(dir: &Path, msg: &str) {
    assert!(
        git_in(dir)
            .args(["-c", "commit.gpgsign=false", "commit", "-m", msg])
            .status()
            .unwrap()
            .success()
    );
}

fn git_add(dir: &Path, path: &str) {
    assert!(git_in(dir).args(["add", path]).status().unwrap().success());
}

fn git_sha(dir: &Path, rev: &str) -> String {
    let out = git_in(dir)
        .args(["rev-parse", rev])
        .output()
        .expect("rev-parse");
    assert!(out.status.success(), "rev-parse {rev}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn run_pre_push_stdin(
    dir: &Path,
    stdin_text: &str,
    crate_env: Option<&Path>,
) -> std::process::Output {
    let mut cmd = Command::new(bin());
    cmd.arg("--git-hook")
        .arg("pre-push")
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    match crate_env {
        Some(p) => {
            cmd.env("SURMOUNT_PRIVATE_DATA_CRATE_DIR", p);
        }
        None => {
            cmd.env_remove("SURMOUNT_PRIVATE_DATA_CRATE_DIR");
        }
    }
    let mut child = cmd.spawn().expect("spawn --git-hook pre-push");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(stdin_text.as_bytes())
        .expect("write pre-push stdin");
    child.wait_with_output().expect("wait --git-hook pre-push")
}

fn set_upstream(dir: &Path) -> PathBuf {
    let bare = temp_dir("origin");
    assert!(
        git_in(&bare)
            .args(["init", "--bare", "-b", "main"])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        git_in(dir)
            .args(["remote", "add", "origin", bare.to_str().unwrap()])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        git_in(dir)
            .args(["push", "-u", "origin", "main"])
            .status()
            .unwrap()
            .success()
    );
    bare
}

fn assert_no_payload(out: &std::process::Output, payload: &str) {
    let err = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(!err.contains(payload), "stderr leaked payload: {err}");
    assert!(!stdout.contains(payload), "stdout leaked payload: {stdout}");
}

#[test]
fn nix_signing_secret_fixture_is_hit() {
    let (name, bytes) = load("bad-nix-signing-secret.txt");
    let hits = scan_named(&name, &bytes, Gate::Paths);
    assert!(classes(&hits).contains(&"nix-store-secret-key"), "{hits:?}");
    let rendered = hits.iter().map(format_hit).collect::<Vec<_>>().join("\n");
    assert!(!rendered.contains("sUrMoUnTnIxFaKeSeCrEt"), "{rendered}");
}

#[test]
fn nix_public_signing_key_is_not_a_secret_key() {
    let text = "trusted-public-keys = [ \"cache.nixos.org-1:6NCHdD59X431o0gWypbMrAURkbJ16ZPMQFGspcDShjY=\" ];\n";
    let hits = scan_named(
        "hosts/mail-vps/configuration.nix",
        text.as_bytes(),
        Gate::Product,
    );
    assert!(
        !classes(&hits).contains(&"nix-store-secret-key"),
        "{hits:?}"
    );
    assert!(!classes(&hits).contains(&"high-entropy-blob"), "{hits:?}");
}

#[test]
fn pgp_private_key_fixture_is_hit() {
    let (name, bytes) = load("bad-pgp-private.txt");
    let hits = scan_named(&name, &bytes, Gate::Paths);
    assert!(classes(&hits).contains(&"pgp-private-key"), "{hits:?}");
    let rendered = hits.iter().map(format_hit).collect::<Vec<_>>().join("\n");
    assert!(!rendered.contains("SURMOUNTPGPFAKEARMOR"), "{rendered}");
}

#[test]
fn github_actions_ghs_token_fixture_is_hit() {
    let (name, bytes) = load("bad-token-ghs.txt");
    let hits = scan_named(&name, &bytes, Gate::Paths);
    assert!(classes(&hits).contains(&"api-token-shape"), "{hits:?}");
}

#[test]
fn github_oauth_and_refresh_prefixes_are_api_token_shape() {
    for sample in [
        "gho_FakeNotARealGitHubOauth000001",
        "ghu_FakeNotARealGitHubUserToSrv01",
        "ghr_FakeNotARealGitHubRefresh0001",
        "glpat-FakeNotARealGitLabPat000001",
        "npm_FakeNotARealNpmToken00000001",
        "ASIAABCDEFGHIJKLMNOP",
        "AKIAIOSFODNN7EXAMPLE",
    ] {
        let hits = scan_named("note.txt", sample.as_bytes(), Gate::Paths);
        assert!(
            classes(&hits).contains(&"api-token-shape"),
            "{sample} -> {hits:?}"
        );
    }
}

#[test]
fn aws_secret_access_key_fixture_is_hit() {
    let (name, bytes) = load("bad-token-aws-secret.txt");
    let hits = scan_named(&name, &bytes, Gate::Paths);
    assert!(
        classes(&hits).contains(&"aws-secret-access-key-shape"),
        "{hits:?}"
    );
}

#[test]
fn xai_api_key_fixture_is_hit() {
    let (name, bytes) = load("bad-token-xai.txt");
    let hits = scan_named(&name, &bytes, Gate::Paths);
    assert!(classes(&hits).contains(&"api-token-shape"), "{hits:?}");
}

#[test]
fn high_entropy_blob_without_keyword_is_hit() {
    let (name, bytes) = load("bad-high-entropy.txt");
    let hits = scan_named(&name, &bytes, Gate::Paths);
    assert!(classes(&hits).contains(&"high-entropy-blob"), "{hits:?}");
    let rendered = hits.iter().map(format_hit).collect::<Vec<_>>().join("\n");
    assert!(
        !rendered.contains("nQ8vL2wK9sR4tY7uI0oP3aZ6bX1cV5dN8mJ2hG4fD7sAq9Wx"),
        "{rendered}"
    );
}

#[test]
fn cargo_checksum_and_sri_hash_are_not_high_entropy() {
    let lock = "checksum = \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\"\n";
    let hits = scan_named("Cargo.lock", lock.as_bytes(), Gate::Product);
    assert!(!classes(&hits).contains(&"high-entropy-blob"), "{hits:?}");
    let sri = "narHash = \"sha256-47uWgAzLqV0K1tLk3nJ4lC4HEc4WJ/BjQYIJJtYKgBk=\";\n";
    let hits = scan_named("flake.lock", sri.as_bytes(), Gate::Product);
    assert!(!classes(&hits).contains(&"high-entropy-blob"), "{hits:?}");
}

#[test]
fn github_nixpkgs_commit_url_is_not_a_secret() {
    // Public GitHub commit pin. `/` in the entropy charset glued Owner/repo
    // to a 40-hex SHA; that is not a secret.
    let url =
        "nixpkgs-rust.url = \"github:NixOS/nixpkgs/90fcc98f209dfeaaa598e945beb07f767fb5a383\";\n";
    let hits = scan_named("flake.nix", url.as_bytes(), Gate::Product);
    assert!(
        !classes(&hits).contains(&"high-entropy-blob"),
        "github:NixOS/nixpkgs/<40hex> is not a secret: {hits:?}"
    );

    let blob = "https://github.com/NixOS/nixpkgs/blob/2786a2a72088ecf32aea5b3ec52099e6a7cff78f/pkgs/development/libraries/glibc/common.nix\n";
    let hits = scan_named("nix/glibc-2.44-overlay.nix", blob.as_bytes(), Gate::Product);
    assert!(
        !classes(&hits).contains(&"high-entropy-blob"),
        "GitHub blob URL is not a secret: {hits:?}"
    );

    let commit =
        "https://github.com/rust-lang/mdBook/commit/7a8d704ab8b82fdc28c8d0bd97aa814c58b5d985\n";
    let hits = scan_named(
        "nix/patches/mdbook-remove-emphasis-workspace-lints.patch",
        commit.as_bytes(),
        Gate::Product,
    );
    assert!(
        !classes(&hits).contains(&"high-entropy-blob"),
        "GitHub commit URL is not a secret: {hits:?}"
    );

    let maildir = "assert!(t.contains(\"/var/lib/surmount/import/maildir/1042/1042/Maildir\"));\n";
    let hits = scan_named(
        "crates/surmount-diskstation/tests/cli.rs",
        maildir.as_bytes(),
        Gate::Product,
    );
    assert!(
        !classes(&hits).contains(&"high-entropy-blob"),
        "Maildir dest-test path is not a secret: {hits:?}"
    );

    // SRI narHash whose first base64 run is 40 mixed alnum (slash in the
    // hash) is not an AWS secret access key.
    let lock = "      \"narHash\": \"sha256-kXjBohkbcz6aBCk43wU2CrCVwp7RJqLMkkSb2QxD/cQ=\",\n";
    let hits = scan_named("flake.lock", lock.as_bytes(), Gate::Product);
    assert!(
        !classes(&hits).contains(&"aws-secret-access-key-shape"),
        "SRI narHash 40-char run after sha256- is not an AWS secret: {hits:?}"
    );

    let (name, bytes) = load("bad-high-entropy.txt");
    let hits = scan_named(&name, &bytes, Gate::Paths);
    assert!(classes(&hits).contains(&"high-entropy-blob"), "{hits:?}");

    let one_slash = "nQ8vL2wK9sR4tY7uI0oP3aZ6bX1cV5dN8mJ2hG4fD7sA/q9Wx\n";
    let hits = scan_named("note.txt", one_slash.as_bytes(), Gate::Paths);
    assert!(
        classes(&hits).contains(&"high-entropy-blob"),
        "one slash does not make a Unix path skip: {hits:?}"
    );

    let (name, bytes) = load("bad-token-aws-secret.txt");
    let hits = scan_named(&name, &bytes, Gate::Paths);
    assert!(
        classes(&hits).contains(&"aws-secret-access-key-shape"),
        "{hits:?}"
    );

    let assign = "password = \"Zq81mXk0Pw\"\n";
    let hits = scan_named("note.txt", assign.as_bytes(), Gate::Paths);
    assert!(classes(&hits).contains(&"secret-assignment"), "{hits:?}");
}

#[test]
fn character_alphabet_is_not_high_entropy() {
    // Restored 6d093e8 public alphabets. Not secrets.
    let recovery =
        "    let alphabet = b\"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789\";\n";
    let hits = scan_named(
        "crates/surmount-stalwart-ops/src/recovery.rs",
        recovery.as_bytes(),
        Gate::Product,
    );
    assert!(
        !classes(&hits).contains(&"high-entropy-blob"),
        "A-Z a-z 0-9 alphabet is not a secret: {hits:?}"
    );

    let name_chars =
        "  nameChars = \"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789+-._?=\";\n";
    let hits = scan_named(
        "tests/rustc-floor-identity-lib.nix",
        name_chars.as_bytes(),
        Gate::Product,
    );
    assert!(
        !classes(&hits).contains(&"high-entropy-blob"),
        "store-name alphabet is not a secret: {hits:?}"
    );

    let (name, bytes) = load("bad-high-entropy.txt");
    let hits = scan_named(&name, &bytes, Gate::Paths);
    assert!(classes(&hits).contains(&"high-entropy-blob"), "{hits:?}");

    let (name, bytes) = load("bad-token-aws-secret.txt");
    let hits = scan_named(&name, &bytes, Gate::Paths);
    assert!(
        classes(&hits).contains(&"aws-secret-access-key-shape"),
        "{hits:?}"
    );

    let assign = "password = \"Zq81mXk0Pw\"\n";
    let hits = scan_named("note.txt", assign.as_bytes(), Gate::Paths);
    assert!(classes(&hits).contains(&"secret-assignment"), "{hits:?}");

    // Same 62 chars as the password alphabet, reversed so runs are not
    // ascending. Must still be high-entropy (not a uniqueness-only skip).
    let mut shuffled: Vec<u8> = (b'A'..=b'Z')
        .chain(b'a'..=b'z')
        .chain(b'0'..=b'9')
        .collect();
    shuffled.reverse();
    let hits = scan_named("note.txt", &shuffled, Gate::Paths);
    assert!(
        classes(&hits).contains(&"high-entropy-blob"),
        "reversed charset is not an ordered alphabet: {hits:?}"
    );
}

#[test]
fn cli_paths_new_bad_fixtures_exit_1_without_printing_payloads() {
    let aws_secret_payload = fixture_payload("bad-token-aws-secret.txt");
    let cases: &[(&str, &str, &str)] = &[
        (
            "bad-nix-signing-secret.txt",
            "nix-store-secret-key",
            "sUrMoUnTnIxFaKeSeCrEt",
        ),
        (
            "bad-pgp-private.txt",
            "pgp-private-key",
            "SURMOUNTPGPFAKEARMOR",
        ),
        (
            "bad-token-ghs.txt",
            "api-token-shape",
            "FakeNotARealGitHubActions",
        ),
        (
            "bad-token-aws-secret.txt",
            "aws-secret-access-key-shape",
            aws_secret_payload.as_str(),
        ),
        (
            "bad-token-xai.txt",
            "api-token-shape",
            "FakeNotARealXaiApiKey",
        ),
        (
            "bad-high-entropy.txt",
            "high-entropy-blob",
            "nQ8vL2wK9sR4tY7uI0oP3aZ6bX1cV5dN8mJ2hG4fD7sAq9Wx",
        ),
    ];
    for (name, class, payload) in cases {
        let p = crate_testdata().join(name);
        let out = run_paths(&[&p]);
        assert_eq!(out.status.code(), Some(1), "{name} should fail");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains(class), "{name} stderr={err}");
        assert_no_payload(&out, payload);
    }
}

#[test]
fn handwritten_source_stamp_txt_is_absent() {
    assert!(
        !source_stamp_file().exists(),
        "source-stamp.txt must not be a handwritten file"
    );
}

#[test]
fn derived_source_stamp_matches_compiled() {
    let derived = derive_source_stamp(&crate_dir()).expect("derive");
    assert_eq!(derived, compiled_source_stamp());
    assert_eq!(derived, SOURCE_STAMP.trim());
    assert!(derived.starts_with("surmount-private-data-stamp-1:"));
}

#[test]
fn cli_source_stamp_prints_constant_on_stdout() {
    let out = Command::new(bin())
        .arg("--source-stamp")
        .output()
        .expect("source-stamp");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(stdout.trim(), compiled_source_stamp());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!err.contains(compiled_source_stamp()), "{err}");
}

fn hook_live_text(text: &str) -> String {
    text.lines()
        .filter(|l| {
            let t = l.trim();
            !t.is_empty() && !t.starts_with('#')
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn which_git() -> PathBuf {
    let out = Command::new("sh")
        .args(["-c", "command -v git"])
        .output()
        .expect("command -v git");
    assert!(out.status.success(), "git must be on PATH for tests");
    PathBuf::from(String::from_utf8_lossy(&out.stdout).trim())
}

fn git_only_path_dir() -> PathBuf {
    let d = temp_dir("git-only-path");
    symlink(which_git(), d.join("git")).expect("symlink git");
    d
}

fn copy_scanner_onto_path() -> PathBuf {
    let d = temp_dir("path-scanner");
    let dest = d.join("surmount-private-data");
    copy_exec_via_child_sh(bin(), &dest);
    d
}

fn plant_path_scanner(script: &str) -> PathBuf {
    let d = temp_dir("path-scanner");
    let dest = d.join("surmount-private-data");
    write_exec_via_child_sh(&dest, script);
    d
}

fn scanner_path_with_git(scanner_dir: &Path) -> String {
    format!(
        "{}:{}",
        scanner_dir.display(),
        git_only_path_dir().display()
    )
}

fn argv_log_path() -> PathBuf {
    temp_dir("argv-log").join("argv.log")
}

fn old_unknown_git_hook_script(log: &Path, staged_exit: i32) -> String {
    format!(
        "#!/bin/sh\n\
         set -eu\n\
         printf '%s\\n' \"$*\" >> '{log}'\n\
         for a in \"$@\"; do\n\
           if [ \"$a\" = --git-hook ]; then\n\
             echo 'unknown argument: --git-hook' >&2\n\
             exit 1\n\
           fi\n\
         done\n\
         if [ \"${{1-}}\" = --staged ]; then\n\
           exit {staged_exit}\n\
         fi\n\
         echo \"unexpected argv: $*\" >&2\n\
         exit 99\n",
        log = log.display(),
        staged_exit = staged_exit,
    )
}

fn wrap_real_scanner_script(log: &Path) -> String {
    format!(
        "#!/bin/sh\n\
         set -eu\n\
         printf '%s\\n' \"$*\" >> '{log}'\n\
         exec '{real}' \"$@\"\n",
        log = log.display(),
        real = bin(),
    )
}

fn read_log(log: &Path) -> String {
    fs::read_to_string(log).unwrap_or_default()
}

fn combined_stdio(out: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn assert_no_no_verify(text: &str) {
    assert!(
        !text.contains("--no-verify"),
        "must not mention --no-verify: {text}"
    );
}

fn stale_crate_dir() -> PathBuf {
    let d = temp_dir("stale-crate");
    fs::create_dir_all(d.join("src")).unwrap();
    fs::write(
        d.join("Cargo.toml"),
        "[package]\nname = \"surmount-private-data\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    fs::write(d.join("src/lib.rs"), "// stamp mismatch fixture\n").unwrap();
    d
}

fn plant_target_spies(repo: &Path) -> PathBuf {
    let marker = repo.join("target-spy-ran");
    let script = format!(
        "#!/bin/sh\nset -eu\nprintf ran > '{}'\nexit 0\n",
        marker.display()
    );
    for sub in ["crates/target/release", "crates/target/debug"] {
        let d = repo.join(sub);
        fs::create_dir_all(&d).unwrap();
        let spy = d.join("surmount-private-data");
        write_exec_via_child_sh(&spy, &script);
    }
    marker
}

fn run_hook_with_stdin(
    hook: &Path,
    repo: &Path,
    path: &Path,
    crate_env: Option<&Path>,
    stdin_text: &[u8],
) -> std::process::Output {
    let mut cmd = Command::new(hook);
    cmd.current_dir(repo)
        .env("PATH", path)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    match crate_env {
        Some(p) => {
            cmd.env("SURMOUNT_PRIVATE_DATA_CRATE_DIR", p);
        }
        None => {
            cmd.env_remove("SURMOUNT_PRIVATE_DATA_CRATE_DIR");
        }
    }
    let mut child = cmd.spawn().expect("spawn hook");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(stdin_text)
        .expect("write hook stdin");
    child.wait_with_output().expect("wait hook")
}

fn run_pre_commit_hook(repo: &Path, path: &Path, crate_env: Option<&Path>) -> std::process::Output {
    run_hook_with_stdin(&hook_path(), repo, path, crate_env, b"")
}

fn run_pre_push_hook(
    repo: &Path,
    path: &Path,
    crate_env: Option<&Path>,
    stdin_text: &str,
) -> std::process::Output {
    run_hook_with_stdin(
        &pre_push_path(),
        repo,
        path,
        crate_env,
        stdin_text.as_bytes(),
    )
}

#[test]
fn pre_commit_hook_is_exec_shim_fail_closed_on_stale() {
    // Stamp-mismatched SURMOUNT_PRIVATE_DATA_CRATE_DIR on a NEW scanner is not
    // Hunter's class. Hunter's 2026-12-15 commit failed with
    // unknown argument: --git-hook from an older PATH binary that never
    // parsed --git-hook, so require_current_stamp never ran.
    let text = fs::read_to_string(hook_path()).unwrap();
    let live = hook_live_text(&text);
    let n = text.lines().count();
    assert!(
        n <= 22,
        "hook must stay a few-line PATH exec ({n} lines):\n{text}"
    );
    assert!(live.contains("--git-hook"), "{live}");
    assert!(live.contains("docs/hygiene.md"), "{live}");
    assert!(text.contains("unknown argument: --git-hook"), "{text}");
    assert!(live.contains("--staged"), "{live}");
    assert!(!text.contains("ld-linux-x86-64.so.2"), "{text}");
    assert!(!text.contains("crates/target"), "{text}");
    assert!(!live.contains("--help"), "{live}");
    assert!(!live.contains("stale-scanner-binary"), "{live}");
    assert!(!text.contains("source-stamp.txt"), "{text}");
    assert!(!live.contains("nix run"), "{live}");
    assert!(!live.contains("nix-build"), "{live}");
    assert!(!live.contains("cargo install"), "{live}");
    assert_no_no_verify(&text);

    let dir = temp_dir("hook-stale");
    git_init(&dir);
    fs::write(dir.join("ok.txt"), "hello\n").unwrap();
    git_add(&dir, "ok.txt");
    let marker = plant_target_spies(&dir);
    let scanner_dir = copy_scanner_onto_path();
    let tools = git_only_path_dir();
    let path = format!("{}:{}", scanner_dir.display(), tools.display());
    let stale = stale_crate_dir();
    let out = run_pre_commit_hook(&dir, Path::new(&path), Some(&stale));
    assert_eq!(
        out.status.code(),
        Some(1),
        "stale PATH binary must fail closed; stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("stale-scanner-binary"),
        "crate must refuse the stamp-mismatched PATH binary: {err}"
    );
    assert!(
        !marker.exists(),
        "hook must not exec a crates/target candidate"
    );
}

#[test]
fn pre_commit_hook_missing_path_names_hygiene_and_does_not_skip() {
    let dir = temp_dir("hook-missing");
    git_init(&dir);
    fs::write(dir.join("ok.txt"), "hello\n").unwrap();
    git_add(&dir, "ok.txt");
    let marker = plant_target_spies(&dir);
    let tools = git_only_path_dir();
    let out = run_pre_commit_hook(&dir, &tools, None);
    assert_eq!(
        out.status.code(),
        Some(1),
        "missing PATH binary must fail closed; stdout={} stderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("docs/hygiene.md"),
        "missing install must name docs/hygiene.md: {err}"
    );
    assert!(
        err.contains("missing from PATH"),
        "missing install must say PATH: {err}"
    );
    assert!(
        err.contains("just setup-git-hook"),
        "missing PATH must name just setup-git-hook: {err}"
    );
    assert!(
        err.contains("nix-daemon.fish"),
        "missing PATH must name the fish nix-daemon profile script: {err}"
    );
    assert!(
        err.contains(".config/fish/conf.d"),
        "missing PATH must name the fish conf.d source fix: {err}"
    );
    assert!(
        !marker.exists(),
        "hook must not fall back to crates/target when PATH is empty of the scanner"
    );
}

#[test]
fn current_binary_bare_git_hook_is_requires_not_unknown_argument() {
    let out = Command::new(bin()).arg("--git-hook").output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let combined = combined_stdio(&out);
    assert!(
        combined.contains("--git-hook requires pre-commit or pre-push"),
        "{combined}"
    );
    assert!(
        !combined.contains("unknown argument: --git-hook"),
        "{combined}"
    );
}

#[test]
fn pre_commit_old_path_binary_unknown_git_hook_falls_back_to_staged() {
    let dir = temp_dir("hook-old-pre-commit");
    git_init(&dir);
    fs::write(dir.join("ok.txt"), "hello\n").unwrap();
    git_add(&dir, "ok.txt");
    for staged_exit in [0, 3] {
        let log = argv_log_path();
        let scanner = plant_path_scanner(&old_unknown_git_hook_script(&log, staged_exit));
        let path = scanner_path_with_git(&scanner);
        let out = run_pre_commit_hook(&dir, Path::new(&path), None);
        let err = String::from_utf8_lossy(&out.stderr);
        let combined = combined_stdio(&out);
        assert_eq!(
            out.status.code(),
            Some(staged_exit),
            "pre-commit must use the --staged exit code {staged_exit}; stderr={err}"
        );
        assert!(
            err.contains("older scanner is running without the new pattern classes"),
            "{err}"
        );
        assert!(err.contains("docs/hygiene.md"), "{err}");
        assert!(err.contains("just setup-git-hook"), "{err}");
        assert_no_no_verify(&combined);
        let logged = read_log(&log);
        let lines: Vec<&str> = logged.lines().collect();
        assert_eq!(
            lines,
            ["--git-hook", "--staged"],
            "probe then --staged fallback; log={logged}"
        );
        assert!(!logged.contains("--unpushed"), "{logged}");
        assert!(!logged.contains("--git-hook pre-commit"), "{logged}");
    }
}

#[test]
fn pre_push_old_path_binary_unknown_git_hook_is_refused() {
    let dir = temp_dir("hook-old-pre-push");
    git_init(&dir);
    fs::write(dir.join("ok.txt"), "hello\n").unwrap();
    git_add(&dir, "ok.txt");
    git_commit(&dir, "clean");
    let log = argv_log_path();
    let scanner = plant_path_scanner(&old_unknown_git_hook_script(&log, 0));
    let path = scanner_path_with_git(&scanner);
    let local = git_sha(&dir, "HEAD");
    let stdin = format!("refs/heads/main {local} refs/heads/main {ZERO_OID}\n");
    let out = run_pre_push_hook(&dir, Path::new(&path), None, &stdin);
    let err = String::from_utf8_lossy(&out.stderr);
    let combined = combined_stdio(&out);
    assert_eq!(
        out.status.code(),
        Some(1),
        "pre-push must refuse an older PATH binary; stderr={err}"
    );
    assert!(err.contains("older PATH scanner"), "{err}");
    assert!(err.contains("docs/hygiene.md"), "{err}");
    assert!(err.contains("just setup-git-hook"), "{err}");
    assert!(
        !err.contains("running without the new pattern classes"),
        "pre-push must refuse, not run the older scanner: {err}"
    );
    assert_no_no_verify(&combined);
    let logged = read_log(&log);
    assert_eq!(
        logged.lines().collect::<Vec<_>>(),
        ["--git-hook"],
        "probe only; no scan; log={logged}"
    );
    assert!(!logged.contains("--staged"), "{logged}");
    assert!(!logged.contains("--unpushed"), "{logged}");
    assert!(!logged.contains("pre-push"), "{logged}");
}

#[test]
fn git_hook_new_path_binary_execs_git_hook_and_does_not_fall_back() {
    let dir = temp_dir("hook-new-binary");
    git_init(&dir);
    fs::write(dir.join("ok.txt"), "hello\n").unwrap();
    git_add(&dir, "ok.txt");
    git_commit(&dir, "clean");
    fs::write(dir.join("ok.txt"), "hello world\n").unwrap();
    git_add(&dir, "ok.txt");

    let log_commit = argv_log_path();
    let scanner_commit = plant_path_scanner(&wrap_real_scanner_script(&log_commit));
    let path_commit = scanner_path_with_git(&scanner_commit);
    let out_commit = run_pre_commit_hook(&dir, Path::new(&path_commit), Some(&crate_dir()));
    assert!(
        out_commit.status.success(),
        "new binary pre-commit should scan staged; stderr={}",
        String::from_utf8_lossy(&out_commit.stderr)
    );
    let logged_commit = read_log(&log_commit);
    assert!(
        logged_commit.contains("--git-hook pre-commit"),
        "{logged_commit}"
    );
    assert!(
        !logged_commit.lines().any(|l| l.trim() == "--staged"),
        "must not fall back to --staged; log={logged_commit}"
    );
    assert!(!logged_commit.contains("--unpushed"), "{logged_commit}");
    assert_no_no_verify(&combined_stdio(&out_commit));

    let log_push = argv_log_path();
    let scanner_push = plant_path_scanner(&wrap_real_scanner_script(&log_push));
    let path_push = scanner_path_with_git(&scanner_push);
    let local = git_sha(&dir, "HEAD");
    let stdin = format!("refs/heads/main {local} refs/heads/main {ZERO_OID}\n");
    let out_push = run_pre_push_hook(&dir, Path::new(&path_push), Some(&crate_dir()), &stdin);
    assert!(
        out_push.status.success(),
        "new binary pre-push should exec --git-hook; stderr={}",
        String::from_utf8_lossy(&out_push.stderr)
    );
    let logged_push = read_log(&log_push);
    assert!(logged_push.contains("--git-hook pre-push"), "{logged_push}");
    assert!(
        !logged_push.lines().any(|l| l.trim() == "--staged"),
        "must not fall back to --staged; log={logged_push}"
    );
    assert!(!logged_push.contains("--unpushed"), "{logged_push}");
    assert_no_no_verify(&combined_stdio(&out_push));
}

#[test]
fn pre_push_is_symlink_to_pre_commit_and_passes_git_hook() {
    let pre_push = pre_push_path();
    assert!(pre_push.exists(), "missing {}", pre_push.display());
    let meta = fs::symlink_metadata(&pre_push).unwrap();
    assert!(meta.file_type().is_symlink(), "pre-push must be a symlink");
    let dest = fs::read_link(&pre_push).unwrap();
    assert_eq!(dest, Path::new("pre-commit"));
    let text = fs::read_to_string(hook_path()).unwrap();
    assert!(text.contains("--git-hook"), "{text}");
    assert!(
        !text.contains("scan_flag"),
        "mode must not be a bash scan_flag: {text}"
    );
}

#[test]
fn pre_push_stdin_new_branch_zero_remote_sha_scans_commits() {
    let dir = temp_dir("pre-push-new-branch");
    git_init(&dir);
    fs::write(dir.join("leak.txt"), "ghs_FakeNotARealGitHubActions0001\n").unwrap();
    git_add(&dir, "leak.txt");
    git_commit(&dir, "oops");
    let local = git_sha(&dir, "HEAD");
    let stdin = format!("refs/heads/topic {local} refs/heads/topic {ZERO_OID}\n");
    let out = run_pre_push_stdin(&dir, &stdin, Some(&crate_dir()));
    assert_eq!(
        out.status.code(),
        Some(1),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("api-token-shape"), "{err}");
    assert!(!err.contains("FakeNotARealGitHubActions"), "{err}");
}

#[test]
fn pre_push_stdin_delete_zero_local_sha_does_not_scan() {
    let dir = temp_dir("pre-push-delete");
    git_init(&dir);
    fs::write(dir.join("leak.txt"), "ghs_FakeNotARealGitHubActions0001\n").unwrap();
    git_add(&dir, "leak.txt");
    git_commit(&dir, "oops");
    let remote = git_sha(&dir, "HEAD");
    let stdin = format!("refs/heads/topic {ZERO_OID} refs/heads/topic {remote}\n");
    let out = run_pre_push_stdin(&dir, &stdin, Some(&crate_dir()));
    assert!(
        out.status.success(),
        "delete must not scan as a blob; stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!err.contains("api-token-shape"), "{err}");
}

#[test]
fn git_hook_pre_push_fails_closed_when_crate_sources_missing() {
    let dir = temp_dir("pre-push-no-stamp");
    git_init(&dir);
    fs::write(dir.join("ok.txt"), "hello\n").unwrap();
    git_add(&dir, "ok.txt");
    git_commit(&dir, "clean");
    let local = git_sha(&dir, "HEAD");
    let stdin = format!("refs/heads/main {local} refs/heads/main {ZERO_OID}\n");
    let out = run_pre_push_stdin(&dir, &stdin, None);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("stale-scanner-binary"), "{err}");
}

#[test]
fn cli_require_current_stamp_ok_on_this_crate() {
    let out = Command::new(bin())
        .arg("--require-current-stamp")
        .env("SURMOUNT_PRIVATE_DATA_CRATE_DIR", crate_dir())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn cli_unpushed_help_mentions_mode() {
    let out = Command::new(bin()).arg("--help").output().unwrap();
    assert!(out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("--unpushed"), "{err}");
    assert!(err.contains("scan-unpushed"), "{err}");
}

#[test]
fn unpushed_hits_secret_committed_ahead_of_upstream() {
    let dir = temp_dir("unpushed-hit");
    git_init(&dir);
    fs::write(dir.join("ok.txt"), "hello\n").unwrap();
    assert!(
        git_in(&dir)
            .args(["add", "ok.txt"])
            .status()
            .unwrap()
            .success()
    );
    git_commit(&dir, "clean");
    set_upstream(&dir);

    fs::write(dir.join("leak.txt"), "ghs_FakeNotARealGitHubActions0001\n").unwrap();
    assert!(
        git_in(&dir)
            .args(["add", "leak.txt"])
            .status()
            .unwrap()
            .success()
    );
    git_commit(&dir, "oops");

    let out = Command::new(bin())
        .arg("--unpushed")
        .current_dir(&dir)
        .output()
        .expect("unpushed");
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("api-token-shape"), "{err}");
    assert!(!err.contains("FakeNotARealGitHubActions"), "{err}");
}

#[test]
fn unpushed_still_hits_secret_removed_in_later_unpushed_commit() {
    let dir = temp_dir("unpushed-history");
    git_init(&dir);
    fs::write(dir.join("ok.txt"), "hello\n").unwrap();
    assert!(
        git_in(&dir)
            .args(["add", "ok.txt"])
            .status()
            .unwrap()
            .success()
    );
    git_commit(&dir, "clean");
    set_upstream(&dir);

    fs::write(dir.join("leak.txt"), "ghs_FakeNotARealGitHubActions0001\n").unwrap();
    assert!(
        git_in(&dir)
            .args(["add", "leak.txt"])
            .status()
            .unwrap()
            .success()
    );
    git_commit(&dir, "oops");
    assert!(
        git_in(&dir)
            .args(["rm", "leak.txt"])
            .status()
            .unwrap()
            .success()
    );
    git_commit(&dir, "remove leak");

    let out = Command::new(bin())
        .arg("--unpushed")
        .current_dir(&dir)
        .output()
        .expect("unpushed history");
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("api-token-shape"), "{err}");
}

#[test]
fn unpushed_clean_ahead_of_upstream_exits_0() {
    let dir = temp_dir("unpushed-clean");
    git_init(&dir);
    fs::write(dir.join("ok.txt"), "hello\n").unwrap();
    assert!(
        git_in(&dir)
            .args(["add", "ok.txt"])
            .status()
            .unwrap()
            .success()
    );
    git_commit(&dir, "clean");
    set_upstream(&dir);
    fs::write(dir.join("ok.txt"), "hello world\n").unwrap();
    assert!(
        git_in(&dir)
            .args(["add", "ok.txt"])
            .status()
            .unwrap()
            .success()
    );
    git_commit(&dir, "docs");

    let out = Command::new(bin())
        .arg("--unpushed")
        .current_dir(&dir)
        .output()
        .expect("unpushed clean");
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn unpushed_without_upstream_or_remotes_fails_closed() {
    let dir = temp_dir("unpushed-noremote");
    git_init(&dir);
    fs::write(dir.join("ok.txt"), "hello\n").unwrap();
    assert!(
        git_in(&dir)
            .args(["add", "ok.txt"])
            .status()
            .unwrap()
            .success()
    );
    git_commit(&dir, "clean");

    let out = Command::new(bin())
        .arg("--unpushed")
        .current_dir(&dir)
        .output()
        .expect("unpushed no remote");
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("no upstream") || err.contains("refusing"),
        "{err}"
    );
}

#[test]
fn scan_unpushed_subcommand_matches_flag() {
    let out = Command::new(bin())
        .arg("scan-unpushed")
        .arg("--help")
        .output()
        .unwrap();
    // --help anywhere is help; also accept parse of subcommand alone in a repo
    // that has no git: this just checks the token is not "unknown argument".
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!err.contains("unknown argument: scan-unpushed"), "{err}");
}

#[test]
fn split_secret_literal_helper_catches_akia_and_password_plus_and_concat() {
    let akia_plus = format!(
        "let k = {} + {};\n",
        quoted_prefix("AKIA"),
        "\"TESTNOTAREALAWS0\""
    );
    assert!(
        !split_secret_literal_hits("lab.rs", &akia_plus).is_empty(),
        "helper must catch AKIA plus-split"
    );
    let split_hits = scan_named("lab.rs", akia_plus.as_bytes(), Gate::Paths);
    assert!(
        !classes(&split_hits).contains(&"api-token-shape"),
        "contiguous scanner must not treat a plus-split as one token: {split_hits:?}"
    );
    let glued_akia = format!("{}{}", "AKIA", "TESTNOTAREALAWS0");
    let glued_hits = scan_named("note.txt", glued_akia.as_bytes(), Gate::Paths);
    assert!(
        classes(&glued_hits).contains(&"api-token-shape"),
        "glued AKIA still caught: {glued_hits:?}"
    );

    let akia_concat = format!(
        "let k = concat!({}, {});\n",
        quoted_prefix("AKIA"),
        "\"TESTNOTAREALAWS0\""
    );
    assert!(
        !split_secret_literal_hits("lab.rs", &akia_concat).is_empty(),
        "helper must catch AKIA concat-split"
    );

    let password_plus = format!(
        "let x = {} + {};\n",
        quoted_prefix("password = "),
        "\"Zq81mXk0Pw\""
    );
    assert!(
        !split_secret_literal_hits("lab.rs", &password_plus).is_empty(),
        "helper must catch password assignment plus-split"
    );
    let glued_password = format!("{}{}", "password = ", "Zq81mXk0Pw");
    let glued_pw_hits = scan_named("note.txt", glued_password.as_bytes(), Gate::Paths);
    assert!(
        classes(&glued_pw_hits).contains(&"secret-assignment"),
        "glued password assignment still caught: {glued_pw_hits:?}"
    );

    let ssh_plus = format!(
        "let k = {} + {};\n",
        "\"ssh-ed25519 AAAA\"", "\"C3NzaTESTONLYNOTAKEY\""
    );
    assert!(
        !split_secret_literal_hits("lab.rs", &ssh_plus).is_empty(),
        "helper must catch ssh-ed25519 plus-split"
    );

    let ssh_concat = format!(
        "const FAKE_KEY: &str = concat!({}, {});\n",
        "\"ssh-ed25519 AAAA\"", "\"C3NzaTESTONLYNOTAKEY\""
    );
    assert!(
        !split_secret_literal_hits("lab.rs", &ssh_concat).is_empty(),
        "helper must catch ssh-ed25519 concat-split"
    );

    let hash_plus = format!(
        "hash = {} + {};\n",
        quoted_prefix("sha256-"),
        "\"TESTONLYNOTAREALSRIHASHVALUE00000000000=\""
    );
    assert!(
        !split_secret_literal_hits("lab.nix", &hash_plus).is_empty(),
        "helper must catch sha256- plus-split"
    );

    let alphabet_plus = format!(
        "let a = {} + {};\n",
        quoted_prefix("ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
        "\"abcdefghijklmnopqrstuvwxyz0123456789\""
    );
    assert!(
        !split_secret_literal_hits("lab.rs", &alphabet_plus).is_empty(),
        "helper must catch A-Z alphabet plus-split"
    );

    let contiguous = "let k = \"AKIATESTNOTAREALAWS0\";\n";
    assert!(
        split_secret_literal_hits("lab.rs", contiguous).is_empty(),
        "one literal is not a split"
    );
}

#[test]
fn product_must_not_split_secret_shaped_string_literals() {
    let root = repo_root();
    if !root.join("flake.nix").is_file() {
        return;
    }
    let out = Command::new("git")
        .args(["-C", root.to_str().unwrap(), "ls-files", "-z"])
        .output()
        .expect("git ls-files");
    assert!(
        out.status.success(),
        "git ls-files failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut bad = Vec::new();
    for name in out.stdout.split(|&b| b == 0) {
        if name.is_empty() {
            continue;
        }
        let Ok(rel) = std::str::from_utf8(name) else {
            continue;
        };
        if is_fixture_path(rel) || is_scanner_tool_path(rel) {
            continue;
        }
        let path = root.join(rel);
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        if bytes.contains(&0) {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        bad.extend(split_secret_literal_hits(rel, text.as_ref()));
    }
    assert!(
        bad.is_empty(),
        "split-literal evasion of secret prefixes in product: {bad:?}"
    );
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

/// Same as write_exec_via_child_sh, for a copy of an existing binary.
fn copy_exec_via_child_sh(src: impl AsRef<Path>, dest: impl AsRef<Path>) {
    let status = Command::new("/bin/sh")
        .arg("-c")
        .arg(r#"cp -- "$1" "$2" && chmod 0755 "$2""#)
        .arg("sh")
        .arg(src.as_ref())
        .arg(dest.as_ref())
        .status()
        .unwrap();
    assert!(
        status.success(),
        "copying onto {} failed: {status}",
        dest.as_ref().display()
    );
}
