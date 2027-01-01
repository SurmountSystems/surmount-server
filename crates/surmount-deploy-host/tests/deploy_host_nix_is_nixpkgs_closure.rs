//! The inner Nix client in the surmount-deploy-host wrapper must be a real
//! nixpkgs package (`nixVersions.nix_2_36`, upstream 2.36.0, not
//! Determinate) with its registered runtime closure.
//!
//! Unique remaining (horizon, 2026-12-12): the old derivation copied
//! `bin/nix` out of the upstream tarball's embedded store. Its output had
//! zero references, so the wrapped nix failed with
//! `cannot execute: required file not found` (interpreter
//! `/nix/store/r3hvhzl5fxhrgn0rfy5g7rda17702pj4-glibc-2.44-57` absent).

const UNIQUE_REMAINING: &str = "cannot execute: required file not found";
const DEPLOY_HOST_NIX: &str = include_str!("../../../nix/packages/deploy-host-nix.nix");
const PACKAGE: &str = include_str!("../../../nix/packages/surmount-deploy-host.nix");

/// Nix source with `#` comment lines removed.
fn code(src: &str) -> String {
    src.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn deploy_host_nix_is_nixpkgs_nix_2_36_not_a_copied_binary() {
    let body = code(DEPLOY_HOST_NIX);
    assert!(
        body.contains("pkgs.nixVersions.nix_2_36"),
        "deploy-host-nix must be nixpkgs nixVersions.nix_2_36 ({UNIQUE_REMAINING})"
    );
    assert!(
        body.contains("nix.version == \"2.36.0\""),
        "deploy-host-nix must assert version 2.36.0"
    );
    assert!(
        body.contains("[Dd]eterminate") && body.contains("assert !isDeterminate"),
        "deploy-host-nix must reject Determinate Nix"
    );
    for forbidden in [
        "installPhase",
        "cp -a",
        "fetchurl",
        "builtins.storePath",
        "/store/*-nix-2.36.0",
        "mail-host-nix-pin.nix",
        "unsafeDiscardReferences",
    ] {
        assert!(
            !body.contains(forbidden),
            "deploy-host-nix must not copy nix out of another store ({forbidden}); unique remaining {UNIQUE_REMAINING}"
        );
    }
}

#[test]
fn wrapper_execs_inner_nix_at_build_time_and_sets_surmount_nix_from_it() {
    let body = code(PACKAGE);
    assert!(
        body.contains("--set SURMOUNT_NIX ${deployHostNix}/bin/nix"),
        "SURMOUNT_NIX must be the deployHostNix binary"
    );
    assert!(
        body.contains("version_out=$(${deployHostNix}/bin/nix --version)")
            && body.contains("\"$version_out\" != \"nix (Nix) 2.36.0\""),
        "the wrapper build must exec the inner nix and require 2.36.0 ({UNIQUE_REMAINING})"
    );
    assert!(
        !body.contains("pin.storeDir")
            && !body.contains("pin.nix")
            && !body.contains("mail-host-nix-pin.nix"),
        "the wrapper must not point at a store path outside its closure"
    );
}
