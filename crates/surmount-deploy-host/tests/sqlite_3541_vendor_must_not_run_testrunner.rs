//! Vendor sqlite-3.54.1 keeps `doCheck = true`. Only `walsetlk` is
//! excluded. Operator 2026-12-14 supersedes the 2026-12-09
//! `doCheck = false` switch.
//!
//! Unique remaining FAIL this dest-contract still must catch (quoted
//! START=`2026-12-08T22:00:03Z` END=`2026-12-08T22:16:39Z` EXIT=1):
//!
//! ```text
//! FAILED: All-O0 test/walsetlk.test
//! ```
//!
//! Hang class (quoted SAMPLE=`2026-12-09T03:08:12Z` idle 99.39 percent
//! for about 4.5 hours) is `walsetlk.test` itself (`do_test 3.7` db2
//! timeout `0x7FFFFFFF`). `TSTRNNR_OPTS=~walsetlk` starts testrunner;
//! that is required. The rest of `mdevtest` must run. Quoted live vendor
//! checkPhase 2026-12-14: `0 errors out of 991721 tests in 07:26`.
//! Do not set `require-sigs` false. Do not wrap `pkgs.openssh`. Do not
//! use flake ref `path:/mnt/hdd/projects/server`.

const PIN: &str = include_str!("../../../nix/overlays.nix");
const OVERLAY: &str = include_str!("../../../nix/sqlite-walsetlk-check-overlay.nix");

const UNIQUE_REMAINING: &str = "FAILED: All-O0 test/walsetlk.test";
const SAMPLE: &str = "2026-12-09T03:08:12Z";
const IDLE: &str = "99.39";
const IMPORT: &str = "import ./sqlite-walsetlk-check-overlay.nix";
const DO_CHECK_TRUE: &str = "doCheck = true";
const DO_CHECK_FALSE: &str = "doCheck = false";
const WALSETLK_SKIP: &str = "~walsetlk";
const TSTRNNR: &str = "TSTRNNR_OPTS=";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";

fn non_comment_text(text: &str) -> String {
    text.lines()
        .filter(|line| !line.trim().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn sqlite_3541_vendor_must_run_mdevtest_except_walsetlk() {
    assert_eq!(UNIQUE_REMAINING, "FAILED: All-O0 test/walsetlk.test");
    assert_eq!(SAMPLE, "2026-12-09T03:08:12Z");
    assert_eq!(IDLE, "99.39");
    assert_eq!(IMPORT, "import ./sqlite-walsetlk-check-overlay.nix");
    assert_eq!(DO_CHECK_TRUE, "doCheck = true");
    assert_eq!(DO_CHECK_FALSE, "doCheck = false");
    assert_eq!(WALSETLK_SKIP, "~walsetlk");
    assert_eq!(TSTRNNR, "TSTRNNR_OPTS=");
    assert_eq!(FORBIDDEN_PATH_FLAKE, "path:/mnt/hdd/projects/server");

    assert!(
        PIN.contains(IMPORT),
        "pins overlay must import sqlite-walsetlk-check-overlay.nix so walsetlk is not unique remaining {UNIQUE_REMAINING}"
    );
    let overlay_body = non_comment_text(OVERLAY);
    assert!(
        overlay_body.contains(DO_CHECK_TRUE),
        "sqlite overlay must set {DO_CHECK_TRUE}; SAMPLE={SAMPLE} idle {IDLE} percent hang was walsetlk, not the rest of mdevtest; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !overlay_body.contains(DO_CHECK_FALSE),
        "sqlite overlay must not set {DO_CHECK_FALSE}; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        overlay_body.contains(WALSETLK_SKIP),
        "sqlite overlay must exclude only {WALSETLK_SKIP}; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        overlay_body.contains(TSTRNNR),
        "sqlite overlay must set {TSTRNNR} with {WALSETLK_SKIP}; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        overlay_body.contains(r#"hasPrefix "TSTRNNR_OPTS=""#),
        "sqlite overlay must drop prior TSTRNNR_OPTS with hasPrefix; substring 0 12 is 12 chars and never matches TSTRNNR_OPTS= (13); unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !overlay_body.contains("substring 0 12"),
        "sqlite overlay must not use substring 0 12 to match TSTRNNR_OPTS=; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        overlay_body.contains("checkFlags"),
        "sqlite overlay must pass TSTRNNR_OPTS via checkFlags; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        overlay_body.contains("NJOB"),
        "sqlite overlay must set NJOB so checkPhase is 32 jobs; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        overlay_body.contains("finish_test; return"),
        "sqlite overlay must postPatch walsetlk.test so do_test 3.7 cannot hang; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        overlay_body.contains("sqlite = prev.sqlite.overrideAttrs"),
        "sqlite overlay must override sqlite only; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !PIN.contains("require-sigs ="),
        "do not set require-sigs false as the product fix"
    );
    assert!(
        !PIN.contains("pkgs.openssh"),
        "do not wrap pkgs.openssh: walsetlk exclusion is the unique remaining"
    );
    assert!(
        !PIN.contains(FORBIDDEN_PATH_FLAKE),
        "forbidden vendor checkout flake ref {FORBIDDEN_PATH_FLAKE}"
    );
    assert!(
        !OVERLAY.contains("require-sigs ="),
        "do not set require-sigs false in sqlite overlay"
    );
    assert!(
        !OVERLAY.contains(FORBIDDEN_PATH_FLAKE),
        "forbidden vendor checkout flake ref {FORBIDDEN_PATH_FLAKE}"
    );
}
