//! Private-data pattern scanner for Surmount Server git admission.
//!
//! Patterns only. Prints class + path on hit, never the matching line.
//! Synthetic fixtures live under `testdata/` and `script/testdata/private-data/`.

mod args;
mod git;
mod scan;
mod stamp;

use std::io::{self, Read};
use std::path::{Path, PathBuf};

pub use args::{Action, HookName, Mode, ParseError, hook_from_basename, parse_args};
pub use git::{PrePushLine, ZERO_OID, is_zero_oid, parse_pre_push_line, parse_pre_push_stdin};
pub use scan::{Gate, Hit, scan_named};
pub use stamp::derive_source_stamp;

/// Compiled stamp derived at build time from crate sources (`build.rs`).
pub const SOURCE_STAMP: &str = include_str!(concat!(env!("OUT_DIR"), "/source_stamp.txt"));

/// Footer printed on stderr after one or more hits.
pub const REFUSAL_FOOTER: &str = "\n\
surmount-private-data: refused. Private-data pattern class matched.\n\
  Remove the material from the index / tree. Keep keys, tokens, PEMs, age\n\
  identities, and real host public IPs on the host only (never in this public\n\
  git tree). Use TEST-NET (203.0.113.0/24, 198.51.100.0/24, 192.0.2.0/24),\n\
  loopback, and short placeholders in committed samples.\n\
  See docs/hygiene.md (pre-commit private-data scan) and docs/SECRETS.md.\n";

#[derive(Debug)]
pub enum ScanError {
    Usage(String),
    Tool(String),
}

impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScanError::Usage(s) | ScanError::Tool(s) => f.write_str(s),
        }
    }
}

impl std::error::Error for ScanError {}

pub fn usage() -> &'static str {
    "Usage:\n  \
     surmount-private-data [--staged]\n  \
     surmount-private-data --tree\n  \
     surmount-private-data --unpushed\n  \
     surmount-private-data scan-unpushed\n  \
     surmount-private-data --paths PATH [PATH ...]\n  \
     surmount-private-data --source-stamp\n  \
     surmount-private-data --require-current-stamp\n  \
     surmount-private-data --git-hook pre-commit|pre-push\n\n\
     Scans for private-data pattern classes (PEM, PGP private, Nix store secret\n\
     key, age secret, tokens, AWS secret access key, high-entropy blobs, secret\n\
     basenames, path-gated public IPv4 under hosts/, long SSH public keys).\n\
     Patterns only: no real secrets are stored in this tool.\n\n  \
     --staged                  Staged files only (git diff --cached). Default.\n  \
     --tree                    All tracked files (excludes detector fixtures and this crate).\n  \
     --unpushed                Commits in @{upstream}..HEAD, including later-deleted blobs.\n  \
     scan-unpushed             Same as --unpushed.\n  \
     --paths                   Explicit paths (fixtures; does not exclude testdata).\n  \
     --source-stamp            Print the compiled source stamp on stdout.\n  \
     --require-current-stamp   Exit 0 if compiled stamp matches current sources.\n  \
     --git-hook                pre-commit scans staged; pre-push reads stdin refs.\n"
}

/// Format a hit the way the CLI prints it (class + path, not the secret).
pub fn format_hit(hit: &Hit) -> String {
    format!("private-data: {}  {}", hit.class, hit.path)
}

/// Resolve git toplevel, or the current directory when git is absent.
pub fn repo_root() -> Result<PathBuf, ScanError> {
    if let Some(root) = git::toplevel() {
        return Ok(root);
    }
    std::env::current_dir().map_err(|e| ScanError::Tool(format!("current directory: {e}")))
}

pub fn is_fixture_path(rel: &str) -> bool {
    let p = rel.trim_start_matches("./");
    p == "script/testdata/private-data"
        || p.starts_with("script/testdata/private-data/")
        || p == "crates/surmount-private-data/testdata"
        || p.starts_with("crates/surmount-private-data/testdata/")
        || p == "crates/surmount-rekey/src/lib.rs"
        || p == "crates/surmount-git-bolt-verifier/vectors"
        || p.starts_with("crates/surmount-git-bolt-verifier/vectors/")
}

pub fn is_scanner_tool_path(rel: &str) -> bool {
    let p = rel.trim_start_matches("./");
    p == "script/check-private-data.sh"
        || p == "script/test-check-private-data.sh"
        || p == "nix/packages/surmount-private-data.nix"
        || p == "crates/surmount-private-data"
        || p.starts_with("crates/surmount-private-data/")
}

pub fn to_repo_rel(path: &Path, root: &Path) -> String {
    if path.is_absolute() {
        if let Ok(stripped) = path.strip_prefix(root) {
            return stripped.to_string_lossy().replace('\\', "/");
        }
        return path.to_string_lossy().replace('\\', "/");
    }
    let s = path.to_string_lossy();
    s.strip_prefix("./").unwrap_or(&s).replace('\\', "/")
}

/// Scan according to CLI mode. Returns hits (empty means clean).
pub fn run(mode: &Mode, root: &Path) -> Result<Vec<Hit>, ScanError> {
    if matches!(mode, Mode::Unpushed) {
        return run_unpushed();
    }
    let files = collect_files(mode, root)?;
    let mut hits = Vec::new();
    for path in files {
        hits.extend(scan_one(mode, root, &path)?);
    }
    Ok(hits)
}

fn run_unpushed() -> Result<Vec<Hit>, ScanError> {
    if !git::in_work_tree() {
        return Err(ScanError::Tool(
            "--unpushed requires a git work tree".to_string(),
        ));
    }
    let blobs = git::unpushed_blobs().map_err(ScanError::Tool)?;
    Ok(scan_commit_blobs(blobs))
}

fn collect_files(mode: &Mode, root: &Path) -> Result<Vec<PathBuf>, ScanError> {
    match mode {
        Mode::Staged => {
            if !git::in_work_tree() {
                return Err(ScanError::Tool(
                    "--staged requires a git work tree".to_string(),
                ));
            }
            let names = git::staged_names().map_err(ScanError::Tool)?;
            Ok(names
                .into_iter()
                .filter(|n| !is_fixture_path(n) && !is_scanner_tool_path(n))
                .map(PathBuf::from)
                .collect())
        }
        Mode::Tree => {
            if !git::in_work_tree() {
                return Err(ScanError::Tool(
                    "--tree requires a git work tree".to_string(),
                ));
            }
            let names = git::ls_files().map_err(ScanError::Tool)?;
            Ok(names
                .into_iter()
                .filter(|n| !is_fixture_path(n) && !is_scanner_tool_path(n))
                .map(PathBuf::from)
                .collect())
        }
        Mode::Paths(given) => {
            if given.is_empty() {
                return Err(ScanError::Usage(
                    "--paths requires at least one path".to_string(),
                ));
            }
            let mut files = Vec::new();
            for p in given {
                if p.exists() {
                    files.push(p.clone());
                    continue;
                }
                let under_root = root.join(p);
                if under_root.exists() {
                    files.push(under_root);
                    continue;
                }
                return Err(ScanError::Tool(format!("path not found: {}", p.display())));
            }
            if files.is_empty() {
                return Err(ScanError::Usage("--paths matched no files".to_string()));
            }
            Ok(files)
        }
        Mode::Unpushed => Err(ScanError::Tool(
            "internal: unpushed scans git history blobs".to_string(),
        )),
    }
}

fn scan_one(mode: &Mode, root: &Path, path: &Path) -> Result<Vec<Hit>, ScanError> {
    let rel = to_repo_rel(path, root);
    let bytes = match mode {
        Mode::Staged => git::show_index(&rel).unwrap_or_default(),
        Mode::Tree | Mode::Paths(_) => read_worktree_file(path, root),
        Mode::Unpushed => {
            return Err(ScanError::Tool(
                "internal: unpushed scans git history blobs".to_string(),
            ));
        }
    };
    Ok(scan_named(&rel, &bytes, mode.gate()))
}

fn read_worktree_file(path: &Path, root: &Path) -> Vec<u8> {
    let abs = if path.is_absolute() || path.exists() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    std::fs::read(&abs).unwrap_or_default()
}

const CRATE_DIR_ENV: &str = "SURMOUNT_PRIVATE_DATA_CRATE_DIR";

/// Directory whose sources must match `SOURCE_STAMP`.
pub fn crate_dir_for_stamp() -> Result<PathBuf, ScanError> {
    if let Ok(raw) = std::env::var(CRATE_DIR_ENV) {
        let p = PathBuf::from(raw);
        if p.join("Cargo.toml").is_file() && p.join("src").is_dir() {
            return Ok(p);
        }
        return Err(ScanError::Tool(format!(
            "stale-scanner-binary ({CRATE_DIR_ENV} is not a crate dir)"
        )));
    }
    let root = repo_root()?;
    let p = root.join("crates/surmount-private-data");
    if p.join("Cargo.toml").is_file() && p.join("src").is_dir() {
        return Ok(p);
    }
    Err(ScanError::Tool(
        "stale-scanner-binary (crate sources not found)".to_string(),
    ))
}

pub fn compiled_source_stamp() -> &'static str {
    SOURCE_STAMP.trim()
}

/// True when `crate_dir` hashes to the compiled stamp.
pub fn sources_match_compiled(crate_dir: &Path) -> Result<bool, ScanError> {
    let got = derive_source_stamp(crate_dir)
        .map_err(|e| ScanError::Tool(format!("stale-scanner-binary ({e})")))?;
    Ok(got == compiled_source_stamp())
}

fn require_current_stamp() -> i32 {
    match crate_dir_for_stamp().and_then(|d| sources_match_compiled(&d).map(|ok| (d, ok))) {
        Ok((_dir, true)) => 0,
        Ok((_, false)) => {
            eprintln!("surmount-private-data: stale-scanner-binary");
            1
        }
        Err(e) => {
            eprintln!("surmount-private-data: {e}");
            1
        }
    }
}

fn scan_commit_blobs(blobs: Vec<(String, Vec<u8>)>) -> Vec<Hit> {
    let mut hits = Vec::new();
    for (rel, bytes) in blobs {
        if is_fixture_path(&rel) || is_scanner_tool_path(&rel) {
            continue;
        }
        hits.extend(scan_named(&rel, &bytes, Gate::Product));
    }
    hits
}

fn run_pre_push_stdin(text: &str) -> Result<Vec<Hit>, ScanError> {
    if !git::in_work_tree() {
        return Err(ScanError::Tool(
            "--git-hook pre-push requires a git work tree".to_string(),
        ));
    }
    if text.trim().is_empty() {
        return Err(ScanError::Tool(
            "pre-push stdin has no refs; refusing".to_string(),
        ));
    }
    let lines = parse_pre_push_stdin(text);
    if lines.is_empty() {
        return Err(ScanError::Tool(
            "pre-push stdin had no parseable ref lines; refusing".to_string(),
        ));
    }
    let mut hits = Vec::new();
    for line in &lines {
        let commits = git::commits_for_pre_push(line).map_err(ScanError::Tool)?;
        let blobs = git::blobs_in_commits(&commits).map_err(ScanError::Tool)?;
        hits.extend(scan_commit_blobs(blobs));
    }
    Ok(hits)
}

fn finish_hits(result: Result<Vec<Hit>, ScanError>) -> i32 {
    match result {
        Ok(hits) if hits.is_empty() => 0,
        Ok(hits) => {
            for h in &hits {
                eprintln!("{}", format_hit(h));
            }
            eprint!("{REFUSAL_FOOTER}");
            1
        }
        Err(e) => {
            eprintln!("surmount-private-data: {e}");
            if matches!(e, ScanError::Usage(_)) {
                eprint!("{}", usage());
            }
            1
        }
    }
}

/// Run parsed CLI action. Exit code 0 clean / help, 1 on hit or error.
pub fn dispatch(action: Action) -> i32 {
    match action {
        Action::Help => {
            eprint!("{}", usage());
            0
        }
        Action::SourceStamp => {
            println!("{}", compiled_source_stamp());
            0
        }
        Action::RequireCurrentStamp => require_current_stamp(),
        // Stamp runs only on GitHook. Older PATH binaries printed
        // `unknown argument: --git-hook` and never reached these arms.
        Action::GitHook(HookName::PreCommit) => {
            if require_current_stamp() != 0 {
                return 1;
            }
            finish_hits(repo_root().and_then(|root| run(&Mode::Staged, &root)))
        }
        Action::GitHook(HookName::PrePush) => {
            if require_current_stamp() != 0 {
                return 1;
            }
            let mut buf = String::new();
            if let Err(e) = io::stdin().read_to_string(&mut buf) {
                eprintln!("surmount-private-data: pre-push stdin: {e}");
                return 1;
            }
            finish_hits(run_pre_push_stdin(&buf))
        }
        Action::Run(mode) => finish_hits(repo_root().and_then(|root| run(&mode, &root))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn testdata() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata")
    }

    fn load(name: &str) -> (String, Vec<u8>) {
        let p = testdata().join(name);
        let bytes = std::fs::read(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()));
        (name.to_string(), bytes)
    }

    fn classes(hits: &[Hit]) -> Vec<&str> {
        hits.iter().map(|h| h.class).collect()
    }

    #[test]
    fn bad_pem_fixture_is_hit() {
        let (name, bytes) = load("bad-pem.txt");
        let hits = scan_named(&name, &bytes, scan::Gate::Paths);
        assert!(
            classes(&hits).contains(&"pem-or-openssh-private-key"),
            "{hits:?}"
        );
    }

    #[test]
    fn bad_age_fixture_is_hit() {
        let (name, bytes) = load("bad-age.txt");
        let hits = scan_named(&name, &bytes, scan::Gate::Paths);
        assert!(classes(&hits).contains(&"age-secret-key"), "{hits:?}");
    }

    #[test]
    fn bad_token_ghp_fixture_is_hit() {
        let (name, bytes) = load("bad-token-ghp.txt");
        let hits = scan_named(&name, &bytes, scan::Gate::Paths);
        assert!(classes(&hits).contains(&"api-token-shape"), "{hits:?}");
    }

    #[test]
    fn bad_public_ipv4_fixture_is_hit() {
        let (name, bytes) = load("bad-public-ipv4.txt");
        let hits = scan_named(&name, &bytes, scan::Gate::Paths);
        assert!(classes(&hits).contains(&"hosts-public-ipv4"), "{hits:?}");
    }

    #[test]
    fn bad_ssh_pub_fixture_is_hit() {
        let (name, bytes) = load("bad-ssh-pub.txt");
        let hits = scan_named(&name, &bytes, scan::Gate::Paths);
        assert!(classes(&hits).contains(&"long-ssh-public-key"), "{hits:?}");
    }

    #[test]
    fn bad_secret_assign_fixture_is_hit() {
        let (name, bytes) = load("bad-secret-assign.txt");
        let hits = scan_named(&name, &bytes, scan::Gate::Paths);
        assert!(classes(&hits).contains(&"secret-assignment"), "{hits:?}");
    }

    #[test]
    fn bad_nsec_fixture_is_hit() {
        let (name, bytes) = load("bad-nsec.txt");
        let hits = scan_named(&name, &bytes, scan::Gate::Paths);
        assert!(classes(&hits).contains(&"nostr-nsec"), "{hits:?}");
    }

    #[test]
    fn good_host_sample_passes() {
        let (name, bytes) = load("good-host-sample.txt");
        let hits = scan_named(&name, &bytes, scan::Gate::Paths);
        assert!(hits.is_empty(), "{hits:?}");
    }

    #[test]
    fn basename_id_ed25519_is_hit() {
        let hits = scan_named("id_ed25519", b"", scan::Gate::Paths);
        assert!(
            classes(&hits).contains(&"secret-basename:ssh-private-name"),
            "{hits:?}"
        );
    }

    #[test]
    fn secrets_readme_basename_is_allowed() {
        let hits = scan_named("secrets/README.md", b"# layout only\n", scan::Gate::Product);
        assert!(hits.is_empty(), "{hits:?}");
    }

    #[test]
    fn allowed_testnet_and_rfc1918_ipv4_are_not_hits() {
        let body = b"203.0.113.10 198.51.100.1 192.0.2.1 10.0.0.1 192.168.1.1 172.16.0.1 127.0.0.1 0.0.0.0 169.254.1.1\n";
        let hits = scan_named(
            "hosts/mail-vps/configuration.nix",
            body,
            scan::Gate::Product,
        );
        assert!(hits.is_empty(), "{hits:?}");
    }

    #[test]
    fn public_certificate_pem_is_not_private_key_class() {
        let body = b"-----BEGIN CERTIFICATE-----\nMIIBfake\n-----END CERTIFICATE-----\n";
        let hits = scan_named("docs/sample.txt", body, scan::Gate::Product);
        assert!(
            !classes(&hits).contains(&"pem-or-openssh-private-key"),
            "{hits:?}"
        );
    }

    #[test]
    fn tree_mode_does_not_apply_hosts_ipv4_outside_hosts() {
        let body = b"address = \"1.2.3.4\";\n";
        let hits = scan_named("docs/example.md", body, scan::Gate::Product);
        assert!(!classes(&hits).contains(&"hosts-public-ipv4"), "{hits:?}");
    }

    #[test]
    fn format_hit_does_not_include_secret_bytes() {
        let (name, bytes) = load("bad-token-ghp.txt");
        let hits = scan_named(&name, &bytes, scan::Gate::Paths);
        let line = format_hit(&hits[0]);
        assert!(!line.contains("ghp_"), "{line}");
        assert!(line.contains("api-token-shape"), "{line}");
        assert!(!line.contains("FakeNotARealGitHubToken"), "{line}");
    }

    #[test]
    fn fixture_and_crate_paths_are_excluded_from_product_modes() {
        assert!(is_fixture_path("script/testdata/private-data/bad-pem.txt"));
        assert!(is_fixture_path(
            "crates/surmount-private-data/testdata/bad-pem.txt"
        ));
        assert!(is_scanner_tool_path(
            "crates/surmount-private-data/src/scan.rs"
        ));
        assert!(!is_fixture_path("hosts/mail-vps/configuration.nix"));
    }

    #[test]
    fn rekey_age_test_vector_is_excluded_and_still_detected() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../surmount-rekey/src/lib.rs");
        let bytes = std::fs::read(&path)
            .unwrap_or_else(|e| panic!("missing rekey test file {}: {e}", path.display()));
        let text = String::from_utf8_lossy(&bytes);
        const PREFIX: &str = "AGE-SECRET-KEY-1";
        let mut from = 0;
        let mut found = false;
        while let Some(pos) = text[from..].find(PREFIX) {
            let i = from + pos + PREFIX.len();
            let rest = text.as_bytes().get(i..).unwrap_or(&[]);
            if rest
                .iter()
                .take_while(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
                .count()
                >= 1
            {
                found = true;
                break;
            }
            from += pos + 1;
        }
        assert!(
            found,
            "crates/surmount-rekey/src/lib.rs no longer contains an ignored age test key"
        );
        let rel = "crates/surmount-rekey/src/lib.rs";
        let hits = scan_named(rel, &bytes, scan::Gate::Paths);
        assert!(classes(&hits).contains(&"age-secret-key"), "{hits:?}");
        assert!(is_fixture_path(rel));
        assert!(is_fixture_path("./crates/surmount-rekey/src/lib.rs"));
        assert!(!is_fixture_path("crates/surmount-rekey/src/main.rs"));
    }

    #[test]
    fn git_bolt_verifier_vectors_are_fixtures() {
        assert!(is_fixture_path("crates/surmount-git-bolt-verifier/vectors"));
        assert!(is_fixture_path(
            "crates/surmount-git-bolt-verifier/vectors/"
        ));
        assert!(is_fixture_path(
            "crates/surmount-git-bolt-verifier/vectors/v1.json"
        ));
        assert!(is_fixture_path(
            "./crates/surmount-git-bolt-verifier/vectors/v1.json"
        ));
        assert!(!is_fixture_path(
            "crates/surmount-git-bolt-verifier/src/lib.rs"
        ));
    }
}
