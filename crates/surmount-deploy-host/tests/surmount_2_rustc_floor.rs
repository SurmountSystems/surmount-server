//! Script-string contract for the surmount-2 rustc 1.100.1 floor walk.
//!
//! These tests inspect the generated bash. They SSH nowhere and they do
//! not walk a live toplevel GC root.

use std::process::Command;

// Compiles without lib.rs until Wire-1 adds `mod surmount_2_rustc_floor`.
#[path = "../src/surmount_2_rustc_floor.rs"]
mod surmount_2_rustc_floor;

use surmount_2_rustc_floor::{RUSTC_FLOOR_SSH_TARGET, RUSTC_FLOOR_VERSION, rustc_floor_script};

const TOPLEVEL: &str = "/nix/var/nix/gcroots/per-user/root/surmount-2-toplevel";

fn script() -> String {
    rustc_floor_script(TOPLEVEL)
}

#[test]
fn rustc_floor_script_sshes_to_root_surmount_2() {
    let s = script();
    assert!(s.contains("ssh"), "script must SSH: {s}");
    assert!(
        s.contains(RUSTC_FLOOR_SSH_TARGET),
        "script must target {RUSTC_FLOOR_SSH_TARGET}: {s}"
    );
    assert!(
        s.contains("ssh -T -o BatchMode=yes"),
        "script must SSH in batch mode: {s}"
    );
    assert!(
        s.contains("bash -s"),
        "remote walk must be bash -s on {RUSTC_FLOOR_SSH_TARGET}, not a local walk: {s}"
    );
    assert!(
        s.contains("<<'REMOTE'"),
        "remote walk must be a quoted heredoc so horizon does not expand it: {s}"
    );
}

#[test]
fn rustc_floor_script_walks_the_rooted_toplevel_on_that_host() {
    let s = script();
    assert!(
        s.contains("path-info --recursive"),
        "script must walk the closure listing on the host: {s}"
    );
    assert!(
        s.contains("surmount-rustc-floor-check"),
        "script must invoke surmount-rustc-floor-check: {s}"
    );
    assert!(
        s.contains("--listing") && s.contains("--allowed"),
        "floor-check must take a listing and allowed set on the host: {s}"
    );
    assert!(
        s.contains(&format!("'{TOPLEVEL}'")),
        "script must quote the rooted toplevel: {s}"
    );
    assert!(
        s.contains("mktemp"),
        "listing and allowed files must be temp files on the host: {s}"
    );
    assert!(
        !s.contains("nixosConfigurations.surmount-2"),
        "script must not instantiate the surmount-2 toplevel: {s}"
    );
}

#[test]
fn rustc_floor_script_walks_inside_the_ssh_remote_block() {
    let s = script();
    let ssh = s
        .find("ssh -T -o BatchMode=yes")
        .expect("ssh to surmount-2");
    let remote = s.find("<<'REMOTE'").expect("quoted remote heredoc");
    let path_info = s
        .find("path-info --recursive")
        .expect("closure walk on the host");
    let listing = s
        .find("listing=$(mktemp)")
        .expect("listing temp on the host");
    let check = s
        .find("surmount-rustc-floor-check")
        .expect("floor-check on the host");
    assert!(
        ssh < remote && remote < path_info && remote < listing && remote < check,
        "path-info, listing, and floor-check must run inside the SSH remote heredoc, not on horizon: {s}"
    );
}

#[test]
fn rustc_floor_script_classifies_the_four_below_floor_names_and_the_toolchain() {
    let s = script();
    for name in [
        "lzbt-systemd",
        "nanoda_bin",
        "con-ron",
        "leantar",
        "rustc",
        "cargo",
        "clippy",
        "rustfmt",
        "rustc-wrapper",
    ] {
        assert!(s.contains(name), "script must classify {name}: {s}");
    }
    assert!(
        !s.contains("rust-analyzer"),
        "must not classify rust-analyzer: {s}"
    );
    assert!(
        !s.contains("rustc-demangler"),
        "must not classify rustc-demangler: {s}"
    );
    assert!(!s.contains("rustfilt"), "must not classify rustfilt: {s}");
}

#[test]
fn rustc_floor_script_fails_closed_below_1_100_1() {
    let s = script();
    assert!(
        s.contains(RUSTC_FLOOR_VERSION),
        "script must name floor {RUSTC_FLOOR_VERSION}: {s}"
    );
    assert!(
        s.contains("below 1.100.1"),
        "script must fail closed below 1.100.1: {s}"
    );
    assert!(
        s.contains("if [ -n \"$classified\" ]; then"),
        "empty classified set must not fail closed: {s}"
    );
}

#[test]
fn rustc_floor_script_allows_1_100_1_multi_output_suffixes() {
    let s = script();
    assert!(
        s.contains("-(doc|man|dev|bin|lib|out)"),
        "script must allow Nix multi-output suffixes on 1.100.1: {s}"
    );
    assert!(
        !s.contains("grep -vE -- '-1\\.100\\.1(\\.drv)?$'"),
        "bare -1.100.1(.drv) grep treats rustc-1.100.1-doc as below-floor: {s}"
    );
}

#[test]
fn rustc_floor_script_does_not_treat_lzbt_systemd_1_2_0_as_below_floor_by_store_path_version() {
    let s = script();
    assert!(
        s.contains("lzbt-systemd")
            && s.contains("nanoda_bin")
            && s.contains("con-ron")
            && s.contains("leantar"),
        "script must still classify compiled apps: {s}"
    );
    assert!(
        s.contains("toolchain=") || s.contains("app_re=") || s.contains("apps="),
        "script must split toolchain vs compiled apps so lzbt-systemd-1.2.0 is not a rustc version: {s}"
    );
    assert!(
        !s.contains("printf '%s\\n' \"$classified\" | grep -vE -- '-1\\.100\\.1"),
        "below-floor grep on $classified treats lzbt-systemd-1.2.0 as rustc < 1.100.1: {s}"
    );
}

#[test]
fn rustc_floor_script_never_copies_listing_or_closure_to_horizon() {
    let s = script();
    for bad in [
        "scp ",
        "rsync ",
        "nix copy",
        "nix-copy-closure",
        "nix store copy",
        "copy --from",
        "--from ssh-ng://",
        "--to ssh",
        "--to daemon",
        "nix-store --export",
        "ser-gcroots",
    ] {
        assert!(
            !s.contains(bad),
            "script must not copy the listing or closure to horizon with {bad}: {s}"
        );
    }
}

#[test]
fn rustc_floor_script_is_valid_bash_syntax() {
    let s = script();
    let out = Command::new("bash")
        .arg("-n")
        .arg("-c")
        .arg(&s)
        .output()
        .expect("bash -n");
    assert!(
        out.status.success(),
        "generated script must parse: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
