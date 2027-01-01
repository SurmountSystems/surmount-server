//! Floor check for rustc, cargo, rustc-wrapper, auditable-cargo, clippy,
//! rustfmt, lzbt-systemd, nanoda_bin, con-ron, and leantar store paths.
//!
//! Every classified toolchain path must equal a pinned toolchain output by
//! store-path identity, except Nix multi-outputs of 1.101.0 (`-doc`,
//! `-man`, `-dev`, `-bin`, `-lib`, `-out`). rustc-wrapper is its own tool.
//! Matching `rustc-` plus a digit does not see `rustc-wrapper-1.99.1`.
//! Unrelated store names are ignored. A `rustc-1.101.0` name with a
//! different hash than the pin fails. Compiled apps (lzbt-systemd,
//! nanoda_bin, con-ron, leantar) pass by rustc provenance: the app
//! path, ELF `rustc/<40 hex>`, or a .drv edge, not a sibling rustc on
//! the toplevel listing.
//!
//! The same identity rule checks the build-time .drv graph. Nix
//! `exportReferencesGraph` writes the closure of the toplevel .drv as the
//! listing and the closure of the pinned toolchain .drvs as `--allowed`.
//! A toolchain .drv in the system graph that is not in the pinned graph
//! fails (for example `clippy-1.99.1.drv` under a builder).
//!
//! A1 signed SHA 7e5f5bf mail-vps names (must fail the floor):
//! `/nix/store/hcmgmryrfi3v619wgr7kcydxc3nvlnr0-rustc-1.99.1`
//! `/nix/store/7ab7f0igrr7w2qj5j1kgfcql2xmzkrxg-rustc-wrapper-1.99.1`
//! `/nix/store/qcvz2m54clyc8ay5p072yaks19wyq9hw-cargo-1.99.1`

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

pub const FLOOR_VERSION: &str = "1.101.0";

pub const A1_RUSTC_1_99_1: &str = "/nix/store/hcmgmryrfi3v619wgr7kcydxc3nvlnr0-rustc-1.99.1";
pub const A1_RUSTC_WRAPPER_1_99_1: &str =
    "/nix/store/7ab7f0igrr7w2qj5j1kgfcql2xmzkrxg-rustc-wrapper-1.99.1";
pub const A1_CARGO_1_99_1: &str = "/nix/store/qcvz2m54clyc8ay5p072yaks19wyq9hw-cargo-1.99.1";

pub const FIXTURE_RUSTC_1_100_1: &str = "/nix/store/11111111111111111111111111111111-rustc-1.100.1";
pub const FIXTURE_RUSTC_WRAPPER_1_100_1: &str =
    "/nix/store/22222222222222222222222222222222-rustc-wrapper-1.100.1";
pub const FIXTURE_CARGO_1_100_1: &str = "/nix/store/33333333333333333333333333333333-cargo-1.100.1";
pub const FIXTURE_RUSTC_1_101_0: &str = "/nix/store/11111111111111111111111111111111-rustc-1.101.0";
pub const FIXTURE_RUSTC_WRAPPER_1_101_0: &str =
    "/nix/store/22222222222222222222222222222222-rustc-wrapper-1.101.0";
pub const FIXTURE_CARGO_1_101_0: &str = "/nix/store/33333333333333333333333333333333-cargo-1.101.0";

pub const SPOOF_RUSTC_1_100_1: &str = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-rustc-1.100.1";
pub const SPOOF_RUSTC_WRAPPER_1_100_1: &str =
    "/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-rustc-wrapper-1.100.1";
pub const SPOOF_CARGO_1_100_1: &str = "/nix/store/dddddddddddddddddddddddddddddddd-cargo-1.100.1";

pub const FIXTURE_CLIPPY_1_100_1: &str =
    "/nix/store/44444444444444444444444444444444-clippy-1.100.1";
pub const FIXTURE_RUSTFMT_1_100_1: &str =
    "/nix/store/55555555555555555555555555555555-rustfmt-1.100.1";
pub const FIXTURE_AUDITABLE_CARGO_1_100_1: &str =
    "/nix/store/66666666666666666666666666666666-auditable-cargo-1.100.1";
pub const FIXTURE_CLIPPY_1_101_0: &str =
    "/nix/store/44444444444444444444444444444444-clippy-1.101.0";
pub const FIXTURE_RUSTFMT_1_101_0: &str =
    "/nix/store/55555555555555555555555555555555-rustfmt-1.101.0";
pub const FIXTURE_AUDITABLE_CARGO_1_101_0: &str =
    "/nix/store/66666666666666666666666666666666-auditable-cargo-1.101.0";

pub const FAKE_CLIPPY_1_99_1: &str = "/nix/store/hhhhhhhhhhhhhhhhhhhhhhhhhhhhhhhh-clippy-1.99.1";
pub const FAKE_RUSTFMT_1_99_1: &str = "/nix/store/iiiiiiiiiiiiiiiiiiiiiiiiiiiiiiii-rustfmt-1.99.1";
pub const FAKE_AUDITABLE_CARGO_1_99_1: &str =
    "/nix/store/jjjjjjjjjjjjjjjjjjjjjjjjjjjjjjjj-auditable-cargo-1.99.1";

pub const FIXTURE_LZBT_SYSTEMD_1_100_1: &str =
    "/nix/store/ffffffffffffffffffffffffffffffff-lzbt-systemd-1.100.1";
pub const SPOOF_LZBT_SYSTEMD_1_100_1: &str =
    "/nix/store/acacacacacacacacacacacacacacacac-lzbt-systemd-1.100.1";
pub const FAKE_LZBT_SYSTEMD_1_98_1: &str =
    "/nix/store/pppppppppppppppppppppppppppppppp-lzbt-systemd-1.98.1";

/// rustc 1.100.1 commit in ELF/debug identity (`rustc/<40 hex>`). Below-floor.
pub const RUSTC_1_100_1_COMMIT: &str = "20ddd01716a87c0fcf06ae4752d85a4abc15bcdf";
pub const RUSTC_1_100_1_IDENTITY: &str = "rustc/20ddd01716a87c0fcf06ae4752d85a4abc15bcdf";
/// rustc 1.101.0 commit in ELF/debug identity (`rustc/<40 hex>`). Dest confirmed.
pub const RUSTC_1_101_0_COMMIT: &str = "4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25";
pub const RUSTC_1_101_0_IDENTITY: &str = "rustc/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25";
/// A below-floor rustc commit must not pass as 1.101.0 provenance.
pub const RUSTC_BELOW_FLOOR_IDENTITY: &str = "rustc/0000000000000000000000000000000000000000";

pub const FIXTURE_RUSTC_1_100_1_DOC: &str =
    "/nix/store/cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd-rustc-1.100.1-doc";
pub const FIXTURE_RUSTC_1_100_1_MAN: &str =
    "/nix/store/efefefefefefefefefefefefefefefef-rustc-1.100.1-man";
pub const FIXTURE_RUSTC_WRAPPER_1_100_1_DOC: &str =
    "/nix/store/f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1-rustc-wrapper-1.100.1-doc";
pub const FIXTURE_RUSTC_1_101_0_DOC: &str =
    "/nix/store/cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd-rustc-1.101.0-doc";
pub const FIXTURE_RUSTC_1_101_0_MAN: &str =
    "/nix/store/efefefefefefefefefefefefefefefef-rustc-1.101.0-man";
pub const FIXTURE_RUSTC_WRAPPER_1_101_0_DOC: &str =
    "/nix/store/f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1f1-rustc-wrapper-1.101.0-doc";
pub const FIXTURE_RUSTC_WRAPPER_1_100_1_MAN: &str =
    "/nix/store/f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2-rustc-wrapper-1.100.1-man";
pub const FIXTURE_RUSTC_WRAPPER_1_101_0_MAN: &str =
    "/nix/store/f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2f2-rustc-wrapper-1.101.0-man";
pub const FAKE_RUSTC_1_99_1_DOC: &str =
    "/nix/store/a9a9a9a9a9a9a9a9a9a9a9a9a9a9a9a9-rustc-1.99.1-doc";
pub const FIXTURE_LZBT_SYSTEMD_1_2_0: &str =
    "/nix/store/abababababababababababababababab-lzbt-systemd-1.2.0";
pub const FAKE_NANODA_BIN_1_94_0: &str =
    "/nix/store/qqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqq-nanoda_bin-1.94.0";
pub const FAKE_CON_RON_1_94_0: &str = "/nix/store/rrrrrrrrrrrrrrrrrrrrrrrrrrrrrrrr-con-ron-1.94.0";
pub const FAKE_LEANTAR_1_96_0: &str = "/nix/store/ssssssssssssssssssssssssssssssss-leantar-1.96.0";

/// Build-time .drv names from the 2026-12-16 trace of the host-local
/// surmount-1 toplevel at 085adbe (8717 drvs, 17 named 1.99.1).
pub const TRACE_TOPLEVEL_DRV: &str = "/nix/store/1ldhh053klfy85a26lcirsiprgyaqxr4-nixos-system-surmount-1-27.05.20261214.f56b719.drv";
pub const TRACE_RUSTC_1_99_1_DRV: &str =
    "/nix/store/gfv4aiwg5jspllhb5ay2xdp10h77abi6-rustc-1.99.1.drv";
pub const TRACE_RUSTC_WRAPPER_1_99_1_DRV: &str =
    "/nix/store/dfr7qpqzyp5z3c3y34nsr4c45x9d3vxd-rustc-wrapper-1.99.1.drv";
pub const TRACE_CARGO_1_99_1_DRV: &str =
    "/nix/store/b22jxrgdmi54n2lfa5da7gdm0svsphdp-cargo-1.99.1.drv";
pub const TRACE_CLIPPY_1_99_1_DRV: &str =
    "/nix/store/mky6c08wh0628g0gjj31r6q7xn73n5jv-clippy-1.99.1.drv";
pub const TRACE_RUSTFMT_1_99_1_DRV: &str =
    "/nix/store/ll61rbr8xbk33aaiibybixp9gl7q4jxj-rustfmt-1.99.1.drv";
pub const TRACE_AUDITABLE_CARGO_1_99_1_DRV: &str =
    "/nix/store/svacp464vz7i6s6j1x07vwdw7m70gf46-auditable-cargo-1.99.1.drv";
pub const TRACE_RUSTC_BOOTSTRAP_1_99_1_DRV: &str =
    "/nix/store/g6zv6wp7di41dip7jagc6sjxd9226jgy-rustc-bootstrap-1.99.1.drv";
pub const TRACE_RUSTC_BOOTSTRAP_WRAPPER_1_99_1_DRV: &str =
    "/nix/store/hjd1dz3nhwhlhz5152gdfa41gi7p81bb-rustc-bootstrap-wrapper-1.99.1.drv";
pub const TRACE_CARGO_BOOTSTRAP_1_99_1_DRV: &str =
    "/nix/store/srrhak5bxnlrwanya9494z0m78pawh11-cargo-bootstrap-1.99.1.drv";
pub const TRACE_AUDITABLE_CARGO_BOOTSTRAP_1_99_1_DRV: &str =
    "/nix/store/w0v1sfzsi0ix7xcmcwzpfkxlbd9xj6rg-auditable-cargo-bootstrap-1.99.1.drv";

/// Fixture .drv pins for the build-graph check (allowed-graph-1.100.1.txt).
pub const FIXTURE_RUSTC_1_100_1_DRV: &str =
    "/nix/store/77777777777777777777777777777777-rustc-1.100.1.drv";
pub const FIXTURE_CLIPPY_1_100_1_DRV: &str =
    "/nix/store/88888888888888888888888888888888-clippy-1.100.1.drv";
pub const FIXTURE_AUDITABLE_CARGO_1_100_1_DRV: &str =
    "/nix/store/99999999999999999999999999999999-auditable-cargo-1.100.1.drv";
pub const FIXTURE_CARGO_BOOTSTRAP_1_100_1_DRV: &str =
    "/nix/store/kkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkk-cargo-bootstrap-1.100.1.drv";
pub const SPOOF_CLIPPY_1_100_1_DRV: &str =
    "/nix/store/nnnnnnnnnnnnnnnnnnnnnnnnnnnnnnnn-clippy-1.100.1.drv";
pub const FIXTURE_CARGO_1_100_1_DRV: &str =
    "/nix/store/tttttttttttttttttttttttttttttttt-cargo-1.100.1.drv";
/// auditable-cargo wrapper .drv whose only cargo input is the fixture pin.
pub const FIXTURE_WRAPPER_OF_PINNED_CARGO_DRV: &str =
    "/nix/store/wwwwwwwwwwwwwwwwwwwwwwwwwwwwwwww-auditable-cargo-1.100.1.drv";
/// Fixture .drv pins for the build-graph check (allowed-graph-1.101.0.txt).
pub const FIXTURE_RUSTC_1_101_0_DRV: &str =
    "/nix/store/77777777777777777777777777777777-rustc-1.101.0.drv";
pub const FIXTURE_CLIPPY_1_101_0_DRV: &str =
    "/nix/store/88888888888888888888888888888888-clippy-1.101.0.drv";
pub const FIXTURE_AUDITABLE_CARGO_1_101_0_DRV: &str =
    "/nix/store/99999999999999999999999999999999-auditable-cargo-1.101.0.drv";
pub const FIXTURE_CARGO_BOOTSTRAP_1_101_0_DRV: &str =
    "/nix/store/kkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkk-cargo-bootstrap-1.101.0.drv";
pub const FIXTURE_CARGO_1_101_0_DRV: &str =
    "/nix/store/tttttttttttttttttttttttttttttttt-cargo-1.101.0.drv";
pub const FIXTURE_WRAPPER_OF_PINNED_CARGO_1_101_0_DRV: &str =
    "/nix/store/wwwwwwwwwwwwwwwwwwwwwwwwwwwwwwww-auditable-cargo-1.101.0.drv";
/// auditable-cargo wrapper .drv named 1.100.1 that wraps cargo-1.99.1.
pub const SPOOF_WRAPPER_OF_1_99_1_CARGO_DRV: &str =
    "/nix/store/uuuuuuuuuuuuuuuuuuuuuuuuuuuuuuuu-auditable-cargo-1.100.1.drv";
pub const FAKE_CARGO_1_99_1_DRV: &str =
    "/nix/store/vvvvvvvvvvvvvvvvvvvvvvvvvvvvvvvv-cargo-1.99.1.drv";

pub const USAGE: &str = "\
Usage:
  surmount-rustc-floor-check --listing PATH --allowed PATH
  surmount-rustc-floor-check PATH --allowed PATH
  surmount-rustc-floor-check --allowed PATH
  surmount-rustc-floor-check --drv-graph TOPLEVEL.drv --pinned-drv ROOT.drv...

Reads a nix path-info listing (store paths, why-depends trees, JSON, or a
Nix exportReferencesGraph file of a .drv closure).

Toolchain names (rustc, cargo, rustc-wrapper, auditable-cargo, clippy,
rustfmt, including bootstrap names) must equal a pin in --allowed by
store-path identity. A 1.101.0 pin also covers its Nix multi-outputs
(-doc, -man, -dev, -bin, -lib, -out) and optional .drv.

Compiled apps (lzbt-systemd, nanoda_bin, con-ron, leantar) are not
required in --allowed. The lzbt-systemd store-path version is the app version.
They pass by rustc 1.101.0 provenance of that binary: an app
path scan, ELF rustc/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25, or a
.drv edge. A sibling rustc on the listing is not provenance.
Missing provenance and rustc below 1.101.0 fail closed.

Build-time .drv paths for toolchain names are checked the same way:
pass the toplevel .drv graph as the listing and the pinned toolchain
.drv graph as --allowed.
rustc-wrapper is checked as its own tool, not as rustc.
Unrelated store paths are ignored.

  --listing PATH   Listing file (path-info --recursive, one path per line,
                   or an exportReferencesGraph file).
  --allowed PATH   Pinned toolchain store paths (or their .drv graph).
  PATH             Same as --listing PATH (still needs --allowed).
  (no listing)     Read the listing from stdin (still needs --allowed).
  --drv-graph DRV  Walk the build-time .drv closure of DRV by reading the
                   .drv files (the Nix check puts that closure in its
                   sandbox) and check it against the .drv closure of every
                   --pinned-drv. Nothing in the graph is built.
  --pinned-drv DRV Pinned toolchain root .drv (repeat for each root).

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
    AuditableCargo,
    Clippy,
    Rustfmt,
    LzbtSystemd,
    NanodaBin,
    ConRon,
    Leantar,
}

impl Tool {
    pub fn as_str(self) -> &'static str {
        match self {
            Tool::Rustc => "rustc",
            Tool::Cargo => "cargo",
            Tool::RustcWrapper => "rustc-wrapper",
            Tool::AuditableCargo => "auditable-cargo",
            Tool::Clippy => "clippy",
            Tool::Rustfmt => "rustfmt",
            Tool::LzbtSystemd => "lzbt-systemd",
            Tool::NanodaBin => "nanoda_bin",
            Tool::ConRon => "con-ron",
            Tool::Leantar => "leantar",
        }
    }

    pub fn is_compiled_app(self) -> bool {
        matches!(
            self,
            Tool::LzbtSystemd | Tool::NanodaBin | Tool::ConRon | Tool::Leantar
        )
    }

    pub fn is_toolchain(self) -> bool {
        !self.is_compiled_app()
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
pub struct DrvGraphMode {
    pub toplevel: String,
    pub pinned: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Help,
    Check(CheckMode),
    DrvGraph(DrvGraphMode),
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
    let mut drv_graph: Option<String> = None;
    let mut pinned: Vec<String> = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--drv-graph" => {
                i += 1;
                let Some(p) = rest.get(i) else {
                    return Err(need_path("--drv-graph"));
                };
                drv_graph = Some(p.clone());
            }
            "--pinned-drv" => {
                i += 1;
                let Some(p) = rest.get(i) else {
                    return Err(need_path("--pinned-drv"));
                };
                pinned.push(p.clone());
            }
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
    if let Some(toplevel) = drv_graph {
        if listing.is_some() || allowed.is_some() {
            return Err(FloorError {
                message:
                    "surmount-rustc-floor-check: --drv-graph does not take --listing or --allowed"
                        .into(),
                exit_code: 1,
            });
        }
        if pinned.is_empty() {
            return Err(need_path("--pinned-drv"));
        }
        return Ok(Mode::DrvGraph(DrvGraphMode { toplevel, pinned }));
    }
    if !pinned.is_empty() {
        return Err(FloorError {
            message: "surmount-rustc-floor-check: --pinned-drv needs --drv-graph".into(),
            exit_code: 1,
        });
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

/// Store basename prefixes, longest first so `rustc-wrapper-` is not seen
/// as `rustc-` and `auditable-cargo-` is its own tool. Bootstrap toolchain
/// names count as the tool they bootstrap. The version must start with a
/// digit, so `cargo-auditable-0.7.7` and `rustc-src-1.99.1` are ignored.
const TOOL_PREFIXES: &[(&str, Tool)] = &[
    ("auditable-cargo-bootstrap-", Tool::AuditableCargo),
    ("rustc-bootstrap-wrapper-", Tool::RustcWrapper),
    ("auditable-cargo-", Tool::AuditableCargo),
    ("rustc-bootstrap-", Tool::Rustc),
    ("cargo-bootstrap-", Tool::Cargo),
    ("rustc-wrapper-", Tool::RustcWrapper),
    ("lzbt-systemd-", Tool::LzbtSystemd),
    ("nanoda_bin-", Tool::NanodaBin),
    ("leantar-", Tool::Leantar),
    ("con-ron-", Tool::ConRon),
    ("rustfmt-", Tool::Rustfmt),
    ("clippy-", Tool::Clippy),
    ("rustc-", Tool::Rustc),
    ("cargo-", Tool::Cargo),
];

/// Classify a store basename (an output path or a build-time .drv).
/// rustc-wrapper is matched before rustc. A trailing `.drv` is not part
/// of the reported version.
pub fn classify(name: &str) -> Option<(Tool, &str)> {
    let name = name.strip_suffix(".drv").unwrap_or(name);
    TOOL_PREFIXES.iter().find_map(|(prefix, tool)| {
        name.strip_prefix(prefix)
            .filter(|rest| version_start(rest))
            .map(|rest| (*tool, rest))
    })
}

fn version_start(s: &str) -> bool {
    s.as_bytes().first().is_some_and(u8::is_ascii_digit)
}

pub fn fixture_allowed() -> HashSet<String> {
    HashSet::from([
        FIXTURE_RUSTC_1_101_0.to_string(),
        FIXTURE_RUSTC_WRAPPER_1_101_0.to_string(),
        FIXTURE_CARGO_1_101_0.to_string(),
    ])
}

pub fn allowed_set_from_text(text: &str) -> HashSet<String> {
    find_store_paths(text)
        .into_iter()
        .map(|sp| sp.path.to_string())
        .collect()
}

/// ELF/debug rustc identities (`rustc/<40 hex>`) in fixture or binary bytes.
pub fn rustc_identities_in_bytes(bytes: &[u8]) -> Vec<String> {
    const PREFIX: &[u8] = b"rustc/";
    const HASH_LEN: usize = 40;
    let mut out = Vec::new();
    let mut i = 0;
    while i + PREFIX.len() + HASH_LEN <= bytes.len() {
        if bytes[i..].starts_with(PREFIX) {
            let hash = &bytes[i + PREFIX.len()..i + PREFIX.len() + HASH_LEN];
            if hash.iter().all(u8::is_ascii_hexdigit) {
                out.push(format!(
                    "rustc/{}",
                    std::str::from_utf8(hash).expect("ascii hex")
                ));
                i += PREFIX.len() + HASH_LEN;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn is_floor_multi_output(version: &str) -> bool {
    version
        .strip_prefix(FLOOR_VERSION)
        .and_then(|rest| rest.strip_prefix('-'))
        .is_some_and(|suf| matches!(suf, "doc" | "man" | "dev" | "bin" | "lib" | "out"))
}

fn collect_store_output_bytes(root: &Path, blob: &mut Vec<u8>) {
    const MAX_FILES: u32 = 64;
    const MAX_FILE: usize = 8 * 1024 * 1024;
    fn walk(dir: &Path, blob: &mut Vec<u8>, n: &mut u32) {
        let Ok(rd) = fs::read_dir(dir) else {
            return;
        };
        for ent in rd.flatten() {
            if *n >= MAX_FILES {
                return;
            }
            let p = ent.path();
            if p.is_dir() {
                walk(&p, blob, n);
            } else if p.is_file()
                && let Ok(b) = fs::read(&p)
                && b.len() <= MAX_FILE
            {
                blob.extend_from_slice(&b);
                *n += 1;
            }
        }
    }
    let mut n = 0u32;
    walk(root, blob, &mut n);
}

/// Scan a live store path for ELF rustc identity. None if the path is
/// missing or has no `rustc/<40 hex>` marker.
fn scan_app_path_provenance(path: &str) -> Option<bool> {
    let p = Path::new(path);
    if !p.exists() {
        return None;
    }
    let mut blob = Vec::new();
    if p.is_file() {
        blob = fs::read(p).ok()?;
    } else if p.is_dir() {
        collect_store_output_bytes(p, &mut blob);
    } else {
        return None;
    }
    let ids = rustc_identities_in_bytes(&blob);
    if ids.is_empty() {
        return None;
    }
    Some(ids.iter().all(|id| id == RUSTC_1_101_0_IDENTITY))
}

fn compiler_ref_at_floor(path: &str, allowed: &HashSet<String>) -> Option<bool> {
    let sp = find_store_paths(path).into_iter().next()?;
    let (tool, ver) = classify(sp.name)?;
    if !matches!(tool, Tool::Rustc | Tool::RustcWrapper) {
        return None;
    }
    Some(store_path_is_allowed(sp.path, allowed) || is_floor_multi_output(ver))
}

fn app_graph_compiler_at_floor(
    path: &str,
    graph: &HashMap<&str, Vec<&str>>,
    allowed: &HashSet<String>,
) -> bool {
    let Some(refs) = graph.get(path) else {
        return false;
    };
    let mut saw = false;
    for r in refs {
        if let Some(ok) = compiler_ref_at_floor(r, allowed) {
            saw = true;
            if !ok {
                return false;
            }
        }
    }
    saw
}

fn app_at_floor(
    path: &str,
    graph: Option<&HashMap<&str, Vec<&str>>>,
    allowed: &HashSet<String>,
) -> bool {
    if let Some(ok) = scan_app_path_provenance(path) {
        return ok;
    }
    if let Some(g) = graph {
        return app_graph_compiler_at_floor(path, g, allowed);
    }
    false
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

/// Parse a Nix exportReferencesGraph file: for each path, a deriver line
/// (empty for .drv files), a reference count, then that many references.
/// Returns None when the text is not in that format (a plain listing).
pub fn parse_references_graph(text: &str) -> Option<HashMap<&str, Vec<&str>>> {
    let is_store_path = |l: &str| {
        let sp = find_store_paths(l);
        sp.len() == 1 && sp[0].path == l
    };
    let mut lines = text.lines();
    let mut graph = HashMap::new();
    while let Some(path) = lines.next() {
        if path.is_empty() && lines.clone().all(str::is_empty) {
            break;
        }
        if !is_store_path(path) {
            return None;
        }
        let deriver = lines.next()?;
        if !deriver.is_empty() && !is_store_path(deriver) {
            return None;
        }
        let count: usize = lines.next()?.parse().ok()?;
        let mut refs = Vec::with_capacity(count);
        for _ in 0..count {
            let r = lines.next()?;
            if !is_store_path(r) {
                return None;
            }
            refs.push(r);
        }
        graph.insert(path, refs);
    }
    if graph.is_empty() { None } else { Some(graph) }
}

/// In a reference graph, an auditable-cargo wrapper .drv that is not
/// itself pinned passes only when it references at least one toolchain
/// path and every toolchain path it references is pinned. nixpkgs builds
/// one wrapper per rustPlatform (cargo plus cargo-auditable), so the
/// wrapper is judged by the cargo it wraps. A wrapper of cargo-1.99.1
/// fails, whatever its own name says.
fn wrapper_wraps_only_pins(
    path: &str,
    graph: Option<&HashMap<&str, Vec<&str>>>,
    allowed: &HashSet<String>,
) -> bool {
    let Some(refs) = graph.and_then(|g| g.get(path)) else {
        return false;
    };
    let tool_refs: Vec<&str> = refs
        .iter()
        .copied()
        .filter(|r| *r != path)
        .filter(|r| {
            find_store_paths(r)
                .first()
                .is_some_and(|sp| classify(sp.name).is_some())
        })
        .collect();
    !tool_refs.is_empty() && tool_refs.iter().all(|r| store_path_is_allowed(r, allowed))
}

/// Input .drv paths named in a .drv file (ATerm). Outputs never end in
/// .drv; a .drv string elsewhere in the file is a registered reference.
pub fn drv_refs(text: &str) -> Vec<&str> {
    let mut seen = HashSet::new();
    find_store_paths(text)
        .into_iter()
        .map(|sp| sp.path)
        .filter(|p| p.ends_with(".drv") && seen.insert(*p))
        .collect()
}

/// Node of a build-time .drv graph: the .drv and its input .drvs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrvNode {
    pub path: String,
    pub refs: Vec<String>,
}

/// Walk the .drv closure of ROOTS breadth first, reading each .drv with
/// READ. Every .drv is visited once.
pub fn drv_graph<F>(roots: &[String], mut read: F) -> Result<Vec<DrvNode>, FloorError>
where
    F: FnMut(&str) -> Result<String, FloorError>,
{
    let mut seen: HashSet<String> = HashSet::new();
    let mut queue: std::collections::VecDeque<String> = std::collections::VecDeque::new();
    for r in roots {
        if seen.insert(r.clone()) {
            queue.push_back(r.clone());
        }
    }
    let mut nodes = Vec::new();
    while let Some(path) = queue.pop_front() {
        let text = read(&path)?;
        let refs: Vec<String> = drv_refs(&text)
            .into_iter()
            .filter(|r| *r != path)
            .map(str::to_string)
            .collect();
        for r in &refs {
            if seen.insert(r.clone()) {
                queue.push_back(r.clone());
            }
        }
        nodes.push(DrvNode { path, refs });
    }
    Ok(nodes)
}

/// Render nodes in exportReferencesGraph layout (path, empty deriver,
/// count, references) so floor_violations sees each wrapper's inputs.
pub fn render_references_graph(nodes: &[DrvNode]) -> String {
    let mut s = String::new();
    for n in nodes {
        s.push_str(&n.path);
        s.push_str("\n\n");
        s.push_str(&n.refs.len().to_string());
        s.push('\n');
        for r in &n.refs {
            s.push_str(r);
            s.push('\n');
        }
    }
    s
}

/// Read a .drv file from the store. In the Nix check the toplevel .drv
/// closure is an input of the build, so every .drv is in the sandbox.
pub fn read_drv_file(path: &str) -> Result<String, FloorError> {
    fs::read_to_string(path).map_err(|e| FloorError {
        message: format!("surmount-rustc-floor-check: read .drv {path}: {e}"),
        exit_code: 1,
    })
}

/// Build-time floor: the .drv graph of TOPLEVEL against the .drv graph of
/// the pinned toolchain roots, by store-path identity.
pub fn check_drv_graph<F>(mode: &DrvGraphMode, mut read: F) -> Result<(), FloorError>
where
    F: FnMut(&str) -> Result<String, FloorError>,
{
    let top = drv_graph(std::slice::from_ref(&mode.toplevel), &mut read)?;
    let pinned = drv_graph(&mode.pinned, &mut read)?;
    let allowed = allowed_set_from_text(&render_references_graph(&pinned));
    check_listing_text(&render_references_graph(&top), &allowed)
}

/// One hit per store path, in listing order. An exportReferencesGraph file
/// names a path once as an entry and again under every referrer.
pub fn floor_violations(text: &str, allowed: &HashSet<String>) -> Vec<FloorHit> {
    let graph = parse_references_graph(text);
    let mut hits = Vec::new();
    let mut seen = HashSet::new();
    for sp in find_store_paths(text) {
        if let Some((tool, rest)) = classify(sp.name)
            && !store_path_is_allowed(sp.path, allowed)
            && !(tool == Tool::AuditableCargo
                && wrapper_wraps_only_pins(sp.path, graph.as_ref(), allowed))
            && !(tool.is_toolchain() && is_floor_multi_output(rest))
            && !(tool.is_compiled_app() && app_at_floor(sp.path, graph.as_ref(), allowed))
            && seen.insert(sp.path)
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
        "surmount-rustc-floor-check: rust toolchain path is not a pinned toolchain path\n",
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
        Mode::DrvGraph(mode) => {
            check_drv_graph(&mode, read_drv_file)?;
            if let Some(out) = nix_out {
                write_nix_out_stamp(out)?;
            }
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

    #[test]
    fn below_floor_binaries_are_classified() {
        for (name, want, ver) in [
            ("lzbt-systemd-1.98.1", Tool::LzbtSystemd, "1.98.1"),
            ("nanoda_bin-1.94.0", Tool::NanodaBin, "1.94.0"),
            ("con-ron-1.94.0", Tool::ConRon, "1.94.0"),
            ("leantar-1.96.0", Tool::Leantar, "1.96.0"),
            ("lzbt-systemd-1.100.1", Tool::LzbtSystemd, "1.100.1"),
        ] {
            let (tool, got) = classify(name).expect(name);
            assert_eq!(tool, want, "{name}");
            assert_eq!(got, ver, "{name}");
        }
    }

    #[test]
    fn rust_analyzer_rustc_demangler_and_rustfilt_are_ignored() {
        for name in [
            "rust-analyzer-1.94.0",
            "rustc-demangler-0.1.24",
            "rustfilt-0.2.1",
        ] {
            assert_eq!(classify(name), None, "{name}");
        }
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
mod parse_args_drv_graph {
    use super::*;

    #[test]
    fn drv_graph_mode_takes_repeated_pinned_drv() {
        let mode = parse_args([
            "surmount-rustc-floor-check",
            "--drv-graph",
            "/nix/store/t.drv",
            "--pinned-drv",
            "/nix/store/a.drv",
            "--pinned-drv",
            "/nix/store/b.drv",
        ])
        .unwrap();
        assert_eq!(
            mode,
            Mode::DrvGraph(DrvGraphMode {
                toplevel: "/nix/store/t.drv".into(),
                pinned: vec!["/nix/store/a.drv".into(), "/nix/store/b.drv".into()],
            })
        );
    }

    #[test]
    fn drv_graph_needs_a_pinned_drv() {
        let err = parse_args([
            "surmount-rustc-floor-check",
            "--drv-graph",
            "/nix/store/t.drv",
        ])
        .unwrap_err();
        assert!(err.message.contains("--pinned-drv"), "{}", err.message);
    }

    #[test]
    fn drv_graph_and_listing_are_exclusive() {
        let err = parse_args([
            "surmount-rustc-floor-check",
            "--drv-graph",
            "/nix/store/t.drv",
            "--pinned-drv",
            "/nix/store/a.drv",
            "--listing",
            "x.txt",
            "--allowed",
            "y.txt",
        ])
        .unwrap_err();
        assert!(err.message.contains("--drv-graph"), "{}", err.message);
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
        let text = format!("{FIXTURE_RUSTC_1_101_0}\n");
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
        assert!(store_path_is_allowed(FIXTURE_RUSTC_1_101_0, &pin));
        assert!(store_path_is_allowed(
            &format!("{FIXTURE_RUSTC_1_101_0}/bin/rustc"),
            &pin
        ));
        assert!(!store_path_is_allowed(SPOOF_RUSTC_1_100_1, &pin));
        assert!(!store_path_is_allowed(FIXTURE_RUSTC_1_100_1, &pin));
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
