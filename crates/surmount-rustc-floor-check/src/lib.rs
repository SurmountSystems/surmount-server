//! Floor check for rustc, cargo, and rustc-wrapper store paths.
//!
//! Every classified rustc, cargo, or rustc-wrapper path must equal a pinned
//! toolchain output by store-path identity. rustc-wrapper is its own tool.
//! Matching `rustc-` plus a digit does not see `rustc-wrapper-1.99.1`.
//! Unrelated store names are ignored. Pass/fail does not parse version
//! strings: a `rustc-1.100.1` name with a different hash than the pin fails.
//!
//! A1 signed SHA 7e5f5bf mail-vps names (must fail the floor):
//! `/nix/store/hcmgmryrfi3v619wgr7kcydxc3nvlnr0-rustc-1.99.1`
//! `/nix/store/7ab7f0igrr7w2qj5j1kgfcql2xmzkrxg-rustc-wrapper-1.99.1`
//! `/nix/store/qcvz2m54clyc8ay5p072yaks19wyq9hw-cargo-1.99.1`

use std::collections::HashSet;
use std::fmt;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

pub const FLOOR_VERSION: &str = "1.100.1";

pub const A1_RUSTC_1_99_1: &str = "/nix/store/hcmgmryrfi3v619wgr7kcydxc3nvlnr0-rustc-1.99.1";
pub const A1_RUSTC_WRAPPER_1_99_1: &str =
    "/nix/store/7ab7f0igrr7w2qj5j1kgfcql2xmzkrxg-rustc-wrapper-1.99.1";
pub const A1_CARGO_1_99_1: &str = "/nix/store/qcvz2m54clyc8ay5p072yaks19wyq9hw-cargo-1.99.1";

pub const FIXTURE_RUSTC_1_100_1: &str = "/nix/store/11111111111111111111111111111111-rustc-1.100.1";
pub const FIXTURE_RUSTC_WRAPPER_1_100_1: &str =
    "/nix/store/22222222222222222222222222222222-rustc-wrapper-1.100.1";
pub const FIXTURE_CARGO_1_100_1: &str = "/nix/store/33333333333333333333333333333333-cargo-1.100.1";

pub const SPOOF_RUSTC_1_100_1: &str = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-rustc-1.100.1";
pub const SPOOF_RUSTC_WRAPPER_1_100_1: &str =
    "/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-rustc-wrapper-1.100.1";
pub const SPOOF_CARGO_1_100_1: &str = "/nix/store/dddddddddddddddddddddddddddddddd-cargo-1.100.1";

pub const USAGE: &str = "\
Usage:
  surmount-rustc-floor-check --listing PATH --allowed PATH
  surmount-rustc-floor-check PATH --allowed PATH
  surmount-rustc-floor-check --allowed PATH

Reads a nix path-info listing (store paths, why-depends trees, or JSON).
Fails if any rustc, cargo, or rustc-wrapper store path is not in --allowed.
Comparison is store-path identity, not version strings.
rustc-wrapper is checked as its own tool, not as rustc.
Unrelated store paths are ignored.

  --listing PATH   Listing file (path-info --recursive, one path per line).
  --allowed PATH   Pinned rustc/cargo/rustc-wrapper store paths.
  PATH             Same as --listing PATH (still needs --allowed).
  (no listing)     Read the listing from stdin (still needs --allowed).

When Nix sets env out and CARGO is unset (the ELF is the builder), a
success stamp is written there after a pass. Cargo test sets CARGO and
must not stamp $out (crane installPhase mkdir File exists).
";

const STORE_PREFIX: &str = "/nix/store/";
const HASH_LEN: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Rustc,
    Cargo,
    RustcWrapper,
}

impl Tool {
    pub fn as_str(self) -> &'static str {
        match self {
            Tool::Rustc => "rustc",
            Tool::Cargo => "cargo",
            Tool::RustcWrapper => "rustc-wrapper",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorePathRef<'a> {
    pub path: &'a str,
    pub name: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FloorHit {
    pub tool: Tool,
    pub version: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckMode {
    pub listing: Option<PathBuf>,
    pub allowed: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Help,
    Check(CheckMode),
}

#[derive(Debug)]
pub struct FloorError {
    pub message: String,
    pub exit_code: u8,
}

impl fmt::Display for FloorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for FloorError {}

fn need_path(flag: &str) -> FloorError {
    FloorError {
        message: format!("surmount-rustc-floor-check: {flag} needs a path"),
        exit_code: 1,
    }
}

pub fn parse_args<I, S>(args: I) -> Result<Mode, FloorError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut iter = args.into_iter();
    let _argv0 = iter.next();
    let rest: Vec<String> = iter.map(|s| s.as_ref().to_string()).collect();
    if rest.iter().any(|a| a == "-h" || a == "--help") {
        return Ok(Mode::Help);
    }
    let mut listing: Option<PathBuf> = None;
    let mut allowed: Option<PathBuf> = None;
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--listing" => {
                i += 1;
                let Some(p) = rest.get(i) else {
                    return Err(need_path("--listing"));
                };
                listing = Some(PathBuf::from(p));
            }
            "--allowed" => {
                i += 1;
                let Some(p) = rest.get(i) else {
                    return Err(need_path("--allowed"));
                };
                allowed = Some(PathBuf::from(p));
            }
            other if other.starts_with('-') => {
                return Err(FloorError {
                    message: format!("surmount-rustc-floor-check: unknown flag {other}"),
                    exit_code: 1,
                });
            }
            other => {
                if listing.is_some() {
                    return Err(FloorError {
                        message: format!("surmount-rustc-floor-check: unexpected argument {other}"),
                        exit_code: 1,
                    });
                }
                listing = Some(PathBuf::from(other));
            }
        }
        i += 1;
    }
    let Some(allowed) = allowed else {
        return Err(need_path("--allowed"));
    };
    Ok(Mode::Check(CheckMode { listing, allowed }))
}

pub fn find_store_paths(text: &str) -> Vec<StorePathRef<'_>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let Some(rel) = text[i..].find(STORE_PREFIX) else {
            break;
        };
        let start = i + rel;
        let after_prefix = start + STORE_PREFIX.len();
        if after_prefix + HASH_LEN + 1 > text.len() {
            break;
        }
        let hash = &text[after_prefix..after_prefix + HASH_LEN];
        let dash_at = after_prefix + HASH_LEN;
        if !hash.bytes().all(|b| b.is_ascii_alphanumeric()) || text.as_bytes()[dash_at] != b'-' {
            i = after_prefix;
            continue;
        }
        let name_start = dash_at + 1;
        let mut name_end = name_start;
        let bytes = text.as_bytes();
        while name_end < bytes.len() && is_name_char(bytes[name_end]) {
            name_end += 1;
        }
        if name_end > name_start {
            out.push(StorePathRef {
                path: &text[start..name_end],
                name: &text[name_start..name_end],
            });
        }
        i = name_end.max(after_prefix);
    }
    out
}

fn is_name_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'+' | b'=' | b'?')
}

/// Classify a store basename. rustc-wrapper is matched before rustc.
pub fn classify(name: &str) -> Option<(Tool, &str)> {
    if let Some(rest) = name.strip_prefix("rustc-wrapper-")
        && version_start(rest)
    {
        return Some((Tool::RustcWrapper, rest));
    }
    if let Some(rest) = name.strip_prefix("rustc-")
        && version_start(rest)
    {
        return Some((Tool::Rustc, rest));
    }
    if let Some(rest) = name.strip_prefix("cargo-")
        && version_start(rest)
    {
        return Some((Tool::Cargo, rest));
    }
    None
}

fn version_start(s: &str) -> bool {
    s.as_bytes().first().is_some_and(u8::is_ascii_digit)
}

pub fn fixture_allowed() -> HashSet<String> {
    HashSet::from([
        FIXTURE_RUSTC_1_100_1.to_string(),
        FIXTURE_RUSTC_WRAPPER_1_100_1.to_string(),
        FIXTURE_CARGO_1_100_1.to_string(),
    ])
}

pub fn allowed_set_from_text(text: &str) -> HashSet<String> {
    find_store_paths(text)
        .into_iter()
        .map(|sp| sp.path.to_string())
        .collect()
}

/// Store-path identity: exact `/nix/store/<hash>-<name>`, or a prefix/equal
/// of an allowed pin (nested `/bin/rustc` under that output). Pass/fail does
/// not parse version strings out of the basename.
pub fn store_path_is_allowed(path: &str, allowed: &HashSet<String>) -> bool {
    allowed.iter().any(|pin| {
        path == pin
            || path
                .strip_prefix(pin)
                .is_some_and(|rest| rest.starts_with('/'))
            || pin
                .strip_prefix(path)
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

pub fn floor_violations(text: &str, allowed: &HashSet<String>) -> Vec<FloorHit> {
    let mut hits = Vec::new();
    for sp in find_store_paths(text) {
        if let Some((tool, rest)) = classify(sp.name)
            && !store_path_is_allowed(sp.path, allowed)
        {
            hits.push(FloorHit {
                tool,
                version: rest.to_string(),
                path: sp.path.to_string(),
            });
        }
    }
    hits
}

pub fn listing_meets_floor(text: &str, allowed: &HashSet<String>) -> Result<(), Vec<FloorHit>> {
    let hits = floor_violations(text, allowed);
    if hits.is_empty() { Ok(()) } else { Err(hits) }
}

pub fn format_hits(hits: &[FloorHit]) -> String {
    let mut s = String::from(
        "surmount-rustc-floor-check: rustc/cargo/rustc-wrapper is not a pinned toolchain path\n",
    );
    for h in hits {
        s.push_str(&format!("  {} {} {}\n", h.tool.as_str(), h.version, h.path));
    }
    s
}

pub fn read_listing_file(path: &Path) -> Result<String, FloorError> {
    fs::read_to_string(path).map_err(|e| FloorError {
        message: format!("surmount-rustc-floor-check: read {}: {e}", path.display()),
        exit_code: 1,
    })
}

pub fn read_stdin() -> Result<String, FloorError> {
    let mut buf = String::new();
    io::stdin()
        .read_to_string(&mut buf)
        .map_err(|e| FloorError {
            message: format!("surmount-rustc-floor-check: stdin: {e}"),
            exit_code: 1,
        })?;
    Ok(buf)
}

pub fn write_nix_out_stamp(out: &Path) -> Result<(), FloorError> {
    fs::write(out, b"rustc-floor-ok\n").map_err(|e| FloorError {
        message: format!("surmount-rustc-floor-check: write {}: {e}", out.display()),
        exit_code: 1,
    })
}

/// Nix derivation output stamp. The floor ELF is the builder and writes
/// `$out` on pass. Crane `cargoTest` also sets `$out` to the test drv;
/// writing that path as a file makes installPhase `mkdir $out` fail with
/// File exists. `$CARGO` is set under cargo test and unset when the ELF
/// is the derivation builder.
pub fn nix_out_from_env_vars(cargo_set: bool, out: Option<PathBuf>) -> Option<PathBuf> {
    if cargo_set { None } else { out }
}

pub fn nix_out_from_env() -> Option<PathBuf> {
    nix_out_from_env_vars(
        std::env::var_os("CARGO").is_some(),
        std::env::var_os("out").map(PathBuf::from),
    )
}

pub fn check_listing_text(text: &str, allowed: &HashSet<String>) -> Result<(), FloorError> {
    match listing_meets_floor(text, allowed) {
        Ok(()) => Ok(()),
        Err(hits) => Err(FloorError {
            message: format_hits(&hits),
            exit_code: 1,
        }),
    }
}

pub fn dispatch(mode: Mode, nix_out: Option<&Path>) -> Result<(), FloorError> {
    match mode {
        Mode::Help => {
            print!("{USAGE}");
            Ok(())
        }
        Mode::Check(mode) => {
            let allowed_text = read_listing_file(&mode.allowed)?;
            let allowed = allowed_set_from_text(&allowed_text);
            let text = match &mode.listing {
                Some(path) => read_listing_file(path)?,
                None => read_stdin()?,
            };
            check_listing_text(&text, &allowed)?;
            if let Some(out) = nix_out {
                write_nix_out_stamp(out)?;
            }
            Ok(())
        }
    }
}

pub fn run<I, S>(args: I, nix_out: Option<&Path>) -> ExitCode
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    match parse_args(args).and_then(|mode| dispatch(mode, nix_out)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprint!("{}", err.message);
            if !err.message.ends_with('\n') {
                eprintln!();
            }
            ExitCode::from(err.exit_code)
        }
    }
}

#[cfg(test)]
mod classify_order {
    use super::*;

    #[test]
    fn rustc_wrapper_is_not_classified_as_rustc() {
        let (tool, ver) = classify("rustc-wrapper-1.99.1").expect("wrapper");
        assert_eq!(tool, Tool::RustcWrapper);
        assert_eq!(ver, "1.99.1");
        assert_ne!(tool, Tool::Rustc);
    }

    #[test]
    fn rustc_src_is_ignored() {
        assert_eq!(classify("rustc-src-1.99.1"), None);
    }

    #[test]
    fn cargo_audit_is_ignored() {
        assert_eq!(classify("cargo-audit-0.21.0"), None);
    }
}

#[cfg(test)]
mod parse_args_identity {
    use super::*;

    #[test]
    fn help_does_not_need_allowed() {
        let mode = parse_args(["surmount-rustc-floor-check", "--help"]).unwrap();
        assert_eq!(mode, Mode::Help);
    }

    #[test]
    fn missing_allowed_is_err() {
        let err = parse_args(["surmount-rustc-floor-check", "--listing", "x.txt"]).unwrap_err();
        assert!(err.message.contains("--allowed"), "{}", err.message);
    }

    #[test]
    fn listing_and_allowed_any_order() {
        let mode = parse_args([
            "surmount-rustc-floor-check",
            "--allowed",
            "ok.txt",
            "--listing",
            "list.txt",
        ])
        .unwrap();
        match mode {
            Mode::Check(c) => {
                assert_eq!(c.allowed, PathBuf::from("ok.txt"));
                assert_eq!(c.listing.as_deref(), Some(Path::new("list.txt")));
            }
            other => panic!("expected Check, got {other:?}"),
        }
    }
}

#[cfg(test)]
mod identity_not_version {
    use super::*;

    #[test]
    fn spoof_1_100_1_hash_is_not_the_pin() {
        let text = format!("{SPOOF_RUSTC_1_100_1}\n");
        let hits = floor_violations(&text, &fixture_allowed());
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].path, SPOOF_RUSTC_1_100_1);
        assert_eq!(hits[0].version, "1.100.1");
    }

    #[test]
    fn fixture_pin_is_identity_ok() {
        let text = format!("{FIXTURE_RUSTC_1_100_1}\n");
        assert!(listing_meets_floor(&text, &fixture_allowed()).is_ok());
    }

    #[test]
    fn a1_1_99_1_is_not_the_pin() {
        let text = format!("{A1_RUSTC_1_99_1}\n{A1_CARGO_1_99_1}\n{A1_RUSTC_WRAPPER_1_99_1}\n");
        let hits = floor_violations(&text, &fixture_allowed());
        assert_eq!(hits.len(), 3, "{hits:?}");
    }

    #[test]
    fn prefix_or_equal_of_pin_is_identity_ok() {
        let pin = fixture_allowed();
        assert!(store_path_is_allowed(FIXTURE_RUSTC_1_100_1, &pin));
        assert!(store_path_is_allowed(
            &format!("{FIXTURE_RUSTC_1_100_1}/bin/rustc"),
            &pin
        ));
        assert!(!store_path_is_allowed(SPOOF_RUSTC_1_100_1, &pin));
        assert!(!store_path_is_allowed(A1_RUSTC_1_99_1, &pin));
        assert!(!store_path_is_allowed(A1_CARGO_1_99_1, &pin));
    }
}

#[cfg(test)]
mod nix_out_stamp {
    use super::*;

    #[test]
    fn cargo_set_skips_out_stamp() {
        let out = PathBuf::from(
            "/nix/store/gsi7rgjg6ymjmycmrxv9k452i2113zfm-surmount-rustc-floor-check-test-0.1.0",
        );
        assert_eq!(nix_out_from_env_vars(true, Some(out.clone())), None);
        assert_eq!(nix_out_from_env_vars(false, Some(out.clone())), Some(out));
        assert_eq!(nix_out_from_env_vars(false, None), None);
        assert_eq!(nix_out_from_env_vars(true, None), None);
    }
}
