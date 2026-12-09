//! Extra-disk sqlite-3.54.1 checkPhase must not be unique remaining of
//! extra-disk `run .#deploy-rs-switch -- --dry-run`.
//!
//! Unique remaining this dest-contract would have caught (quoted extra-disk
//! recapture START=`2026-12-08T22:00:03Z` END=`2026-12-08T22:16:39Z` EXIT=1):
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
//! `TSTRNNR_OPTS=~walsetlk` still starts serial `testrunner.tcl mdevtest`.
//! SAMPLE=`2026-12-09T03:08:12Z` idle 99.39 percent for about 4.5 hours.
//! Extra-disk sqlite overlay must set `doCheck = false`. Do not set
//! `require-sigs` false. Do not wrap `pkgs.openssh`. Do not use flake ref
//! `path:/mnt/hdd/projects/server`.

const PIN: &str = include_str!("../../../nix/overlays.nix");
const OVERLAY: &str = include_str!("../../../nix/sqlite-walsetlk-check-overlay.nix");

const UNIQUE_REMAINING: &str =
    concat!("Cannot build '/nix/store/agyi37kfqn9x9ns6dlx0rvj65svcaa76-sqlite-3.54.1.drv'");

const WALSETLK_FAIL: &str = "FAILED: All-O0 test/walsetlk.test";
const DO_CHECK_FALSE: &str = "doCheck = false";
const SERIAL_OPTS: &str = "TSTRNNR_OPTS=~walsetlk";
const IMPORT: &str = "import ./sqlite-walsetlk-check-overlay.nix";

fn non_comment_text(text: &str) -> String {
    text.lines()
        .filter(|line| !line.trim().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn sqlite_3541_walsetlk_is_not_unique_remaining_of_extra_disk_deploy_rs_switch_dry_run() {
    assert_eq!(
        UNIQUE_REMAINING,
        concat!("Cannot build '/nix/store/agyi37kfqn9x9ns6dlx0rvj65svcaa76-sqlite-3.54.1.drv'")
    );
    assert_eq!(WALSETLK_FAIL, "FAILED: All-O0 test/walsetlk.test");
    assert_eq!(DO_CHECK_FALSE, "doCheck = false");
    assert_eq!(SERIAL_OPTS, "TSTRNNR_OPTS=~walsetlk");
    assert_eq!(IMPORT, "import ./sqlite-walsetlk-check-overlay.nix");

    assert!(
        PIN.contains(IMPORT),
        "pins overlay must import sqlite-walsetlk-check-overlay.nix so extra-disk sqlite-3.54.1 checkPhase is not unique remaining {UNIQUE_REMAINING}; quoted checkPhase fail {WALSETLK_FAIL}"
    );
    let overlay_body = non_comment_text(OVERLAY);
    assert!(
        overlay_body.contains(DO_CHECK_FALSE),
        "sqlite overlay must set {DO_CHECK_FALSE}; {SERIAL_OPTS} still runs serial testrunner; unique remaining {UNIQUE_REMAINING}; quoted checkPhase fail {WALSETLK_FAIL}"
    );
    assert!(
        !overlay_body.contains(SERIAL_OPTS),
        "sqlite overlay must not pass {SERIAL_OPTS}: that still starts serial testrunner; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !overlay_body.contains("checkFlags"),
        "sqlite overlay must not use checkFlags for extra-disk sqlite-3.54.1; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !PIN.contains("require-sigs ="),
        "do not set require-sigs false as the product fix"
    );
    assert!(
        !PIN.contains("pkgs.openssh"),
        "do not wrap pkgs.openssh: sqlite walsetlk is the unique remaining"
    );
    assert!(
        !PIN.contains("path:/mnt/hdd/projects/server"),
        "forbidden extra-disk checkout flake ref path:/mnt/hdd/projects/server"
    );
    assert!(
        !OVERLAY.contains("require-sigs ="),
        "do not set require-sigs false in sqlite overlay"
    );
    assert!(
        !OVERLAY.contains("path:/mnt/hdd/projects/server"),
        "forbidden extra-disk checkout flake ref path:/mnt/hdd/projects/server"
    );
}
