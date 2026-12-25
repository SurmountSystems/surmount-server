# Host package set with official dist 1.101.0 compilers for crane.mkLib.
#
# crane-utils is rustPlatform.buildRustPackage from the mkLib pkgs, not
# from overrideToolchain. Host nixos-unstable rustc is 1.99.1. Overlay
# official dist rustc 1.101.0 wrapRustcWith so crane-utils does not take
# that 1.99.1 rustc. Cargo is official-dist 1.101.0. nixpkgs-rust cargo
# 4w7i8bjh is hydra 404; a from-source cargo rebuild is dzcqnhga class
# and pulls python3-*-env. Host-channel cargo 1.99.1 leaked
# rustc-wrapper-1.99.1 into the mail-host wrap PATH. rustfmt, clippy,
# cargo-auditable and cargo-auditable-cargo-wrapper come from pkgsRust
# after mkPkgsRust applies nix/horizon-rust-1.101.0-overlay.nix.
# nixpkgs-rust 90fcc98f supplies wrapRustcWith and non-compiler attrs.
# C libraries stay the caller pkgs.
# overrideToolchain still supplies the joined toolchain for crate
# builds. Mail-host overlay does not import this file.
#
# Call as: import ./crane-rust.nix { inherit pkgs pkgsRust; }
{ pkgs, pkgsRust }:
let
  cargo = pkgs.callPackage ./official-dist-cargo-1.101.0.nix { };
in
pkgs.extend (
  _final: prev:
  let
    rustc = pkgsRust.rustc;
    rustc-unwrapped = pkgsRust.rustc-unwrapped;
    rustc-wrapper = rustc;
    rustPlatform = prev.makeRustPlatform {
      inherit rustc cargo;
    };
    rustPackages = prev.rustPackages // {
      inherit
        rustc
        cargo
        rustc-unwrapped
        rustc-wrapper
        rustPlatform
        ;
    };
    rustAttrs = {
      inherit
        rustc
        cargo
        rustc-unwrapped
        rustc-wrapper
        rustPlatform
        rustPackages
        ;
    };
  in
  rustAttrs
  // {
    rustfmt = pkgsRust.rustfmt;
    clippy = pkgsRust.clippy;
    cargo-auditable = pkgsRust.cargo-auditable;
    cargo-auditable-cargo-wrapper = pkgsRust.cargo-auditable-cargo-wrapper.override {
      inherit cargo;
    };
    buildPackages = prev.buildPackages // rustAttrs;
  }
)
