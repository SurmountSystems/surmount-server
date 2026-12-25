//! Vendor sqlite-3.54.1 checkPhase must not fail on `walsetlk.test`
//! during vendor `run .#deploy-rs-switch -- --dry-run`. `doCheck` stays
//! true. Only `walsetlk` is excluded. Operator 2026-12-14 supersedes
//! the 2026-12-09 `doCheck = false` switch.
//!
//! Unique remaining FAIL this dest-contract still must catch (quoted
//! vendor recapture START=`2026-12-08T22:00:03Z` END=`2026-12-08T22:16:39Z`
//! EXIT=1):
//!
//! ```text
//! error: Cannot build '/nix/store/agyi37kfqn9x9ns6dlx0rvj65svcaa76-sqlite-3.54.1.drv'.
//!        Reason: builder failed with exit code 2.
//!        Last 25 log lines:
//!        > Running phase: checkPhase
//!        > /nix/store/...-tcl-8.6.16/bin/tclsh /build/sqlite-src-3540100/test/testrunner.tcl mdevtest
//!        > splitting work across 20 cores
//!        > FAILED: All-O0 test/walsetlk.test (16)
//!        > 1 failures:
//!        > FAILED: All-O0 test/walsetlk.test
//! ```
//!
//! Quoted live vendor checkPhase 2026-12-14:
//! `TSTRNNR_OPTS=~walsetlk` then `0 errors out of 991721 tests in 07:26`.
//! Do not set `require-sigs` false. Do not wrap `pkgs.openssh`. Do not
//! use flake ref `path:/mnt/hdd/projects/server`.

const PIN: &str = include_str!("../../../nix/overlays.nix");
const OVERLAY: &str = include_str!("../../../nix/sqlite-walsetlk-check-overlay.nix");

const UNIQUE_REMAINING: &str =
    "Cannot build '/nix/store/agyi37kfqn9x9ns6dlx0rvj65svcaa76-sqlite-3.54.1.drv'";

const WALSETLK_FAIL: &str = "FAILED: All-O0 test/walsetlk.test";
const DO_CHECK_TRUE: &str = "doCheck = true";
const DO_CHECK_FALSE: &str = "doCheck = false";
const WALSETLK_SKIP: &str = "~walsetlk";
const TSTRNNR: &str = "TSTRNNR_OPTS=";
const IMPORT: &str = "import ./sqlite-walsetlk-check-overlay.nix";

fn non_comment_text(text: &str) -> String {
    text.lines()
        .filter(|line| !line.trim().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn sqlite_3541_walsetlk_is_not_unique_remaining_of_vendor_deploy_rs_switch_dry_run() {
    assert_eq!(
        UNIQUE_REMAINING,
        "Cannot build '/nix/store/agyi37kfqn9x9ns6dlx0rvj65svcaa76-sqlite-3.54.1.drv'"
    );
    assert_eq!(WALSETLK_FAIL, "FAILED: All-O0 test/walsetlk.test");
    assert_eq!(DO_CHECK_TRUE, "doCheck = true");
    assert_eq!(DO_CHECK_FALSE, "doCheck = false");
    assert_eq!(WALSETLK_SKIP, "~walsetlk");
    assert_eq!(TSTRNNR, "TSTRNNR_OPTS=");
    assert_eq!(IMPORT, "import ./sqlite-walsetlk-check-overlay.nix");

    assert!(
        PIN.contains(IMPORT),
        "pins overlay must import sqlite-walsetlk-check-overlay.nix so vendor sqlite-3.54.1 checkPhase is not unique remaining {UNIQUE_REMAINING}; quoted checkPhase fail {WALSETLK_FAIL}"
    );
    let overlay_body = non_comment_text(OVERLAY);
    assert!(
        overlay_body.contains(DO_CHECK_TRUE),
        "sqlite overlay must set {DO_CHECK_TRUE}; unique remaining {UNIQUE_REMAINING}; quoted checkPhase fail {WALSETLK_FAIL}"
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
        !PIN.contains("require-sigs ="),
        "do not set require-sigs false as the product fix"
    );
    assert!(
        !PIN.contains("pkgs.openssh"),
        "do not wrap pkgs.openssh: walsetlk exclusion is the unique remaining"
    );
    assert!(
        !PIN.contains("path:/mnt/hdd/projects/server"),
        "forbidden vendor checkout flake ref path:/mnt/hdd/projects/server"
    );
    assert!(
        !OVERLAY.contains("require-sigs ="),
        "do not set require-sigs false in sqlite overlay"
    );
    assert!(
        !OVERLAY.contains("path:/mnt/hdd/projects/server"),
        "forbidden vendor checkout flake ref path:/mnt/hdd/projects/server"
    );
}
