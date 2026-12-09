//! Extra-disk sqlite-3.54.1 must not run serial `testrunner.tcl`
//! `mdevtest` as checkPhase. `TSTRNNR_OPTS=~walsetlk` still starts that
//! runner. Extra-disk sqlite overlay must set `doCheck = false`.
//!
//! Unique remaining this dest-contract would have caught (quoted
//! SAMPLE=`2026-12-09T03:08:12Z` while grok-scratch helper 482810 was
//! still live; mpstat idle 99.39 percent for about 4.5 hours):
//!
//! ```text
//! tclsh /build/sqlite-src-3540100/test/testrunner.tcl mdevtest ~walsetlk
//! ```
//!
//! One core utilization is a de facto failure mode. Operator 2026-12-09:
//! extra-disk sqlite-3.54.1 must not run that serial checkPhase. Prefer
//! `doCheck = false` on `nix/sqlite-walsetlk-check-overlay.nix`. Do not
//! set `require-sigs` false. Do not wrap `pkgs.openssh`. Do not use flake
//! ref `path:/mnt/hdd/projects/server`. Agents still must not run real
//! `just deploy`.

const PIN: &str = include_str!("../../../nix/overlays.nix");
const OVERLAY: &str = include_str!("../../../nix/sqlite-walsetlk-check-overlay.nix");

const UNIQUE_REMAINING: &str =
    "tclsh /build/sqlite-src-3540100/test/testrunner.tcl mdevtest ~walsetlk";

const SAMPLE: &str = "2026-12-09T03:08:12Z";
const IDLE: &str = "99.39";
const IMPORT: &str = "import ./sqlite-walsetlk-check-overlay.nix";
const DO_CHECK_FALSE: &str = "doCheck = false";
const SERIAL_OPTS: &str = "TSTRNNR_OPTS=~walsetlk";
const TESTRUNNER: &str = "testrunner.tcl";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";

fn non_comment_text(text: &str) -> String {
    text.lines()
        .filter(|line| !line.trim().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn sqlite_3541_extra_disk_must_not_run_serial_testrunner_checkphase() {
    assert_eq!(
        UNIQUE_REMAINING,
        "tclsh /build/sqlite-src-3540100/test/testrunner.tcl mdevtest ~walsetlk"
    );
    assert_eq!(SAMPLE, "2026-12-09T03:08:12Z");
    assert_eq!(IDLE, "99.39");
    assert_eq!(IMPORT, "import ./sqlite-walsetlk-check-overlay.nix");
    assert_eq!(DO_CHECK_FALSE, "doCheck = false");
    assert_eq!(SERIAL_OPTS, "TSTRNNR_OPTS=~walsetlk");
    assert_eq!(TESTRUNNER, "testrunner.tcl");

    assert!(
        PIN.contains(IMPORT),
        "pins overlay must import sqlite-walsetlk-check-overlay.nix so extra-disk sqlite-3.54.1 does not run serial {UNIQUE_REMAINING}; SAMPLE={SAMPLE} idle {IDLE} percent"
    );

    let overlay_body = non_comment_text(OVERLAY);
    assert!(
        overlay_body.contains(DO_CHECK_FALSE),
        "sqlite overlay must set {DO_CHECK_FALSE}; {SERIAL_OPTS} still runs serial {UNIQUE_REMAINING}; SAMPLE={SAMPLE} idle {IDLE} percent"
    );
    assert!(
        overlay_body.contains("sqlite = prev.sqlite.overrideAttrs"),
        "sqlite overlay must override sqlite only; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !overlay_body.contains(SERIAL_OPTS),
        "sqlite overlay must not pass {SERIAL_OPTS}: that still starts {UNIQUE_REMAINING}; SAMPLE={SAMPLE} idle {IDLE} percent"
    );
    assert!(
        !overlay_body.contains(TESTRUNNER),
        "sqlite overlay must not invoke {TESTRUNNER}; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !overlay_body.contains("checkFlags"),
        "sqlite overlay must not use checkFlags for extra-disk sqlite-3.54.1; that is the serial testrunner path; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !PIN.contains("require-sigs ="),
        "do not set require-sigs false as the product fix"
    );
    assert!(
        !PIN.contains("pkgs.openssh"),
        "do not wrap pkgs.openssh: serial sqlite testrunner is the unique remaining"
    );
    assert!(
        !PIN.contains(FORBIDDEN_PATH_FLAKE),
        "forbidden extra-disk checkout flake ref {FORBIDDEN_PATH_FLAKE}"
    );
    assert!(
        !OVERLAY.contains("require-sigs ="),
        "do not set require-sigs false in sqlite overlay"
    );
    assert!(
        !OVERLAY.contains(FORBIDDEN_PATH_FLAKE),
        "forbidden extra-disk checkout flake ref {FORBIDDEN_PATH_FLAKE}"
    );
}
