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
# cargo-auditable is overlaid onto wrapRustcWith 1.101.0. git takes
# overlay rustPlatform with rustSupport off so crane-utils does not
# close over rustc-wrapper-1.99.1.
# nixpkgs-rust 90fcc98f supplies wrapRustcWith and non-compiler attrs.
# C libraries stay the caller pkgs.
# overrideToolchain still supplies the joined toolchain for crate
# builds. Mail-host overlay does not import this file.
#
# Call as: import ./crane-rust.nix { inherit pkgs pkgsRust; }
{ pkgs, pkgsRust }:
let
  # pkgsRust.callPackage, not pkgs.callPackage: pkgs is the host channel
  # and would mint unpinned 1.101.0 cargo .drv hashes. Do not write
  # cargo = pkgsRust.cargo (that is hydra 4w7i8bjh on unoverlaid
  # nixpkgs-rust).
  cargo = pkgsRust.callPackage ./official-dist-cargo-1.101.0.nix { };
in
pkgs.extend (
  _final: prev:
  let
    rustc = pkgsRust.rustc;
    rustc-unwrapped = pkgsRust.rustc-unwrapped;
    rustc-wrapper = rustc;
    # Overlay cargo-auditable onto wrapRustcWith 1.101.0. Keep the
    # pkgsRust.cargo-auditable token (crane dest-eval reads this file).
    cargo-auditable = pkgsRust.cargo-auditable.override {
      inherit (pkgsRust) makeRustPlatform;
      buildPackages = pkgsRust.buildPackages // {
        inherit rustc cargo rustc-unwrapped;
        rustc-wrapper = rustc;
      };
    };
    rustPlatform = pkgsRust.makeRustPlatform {
      inherit rustc cargo cargo-auditable;
    };
    rustPackages = prev.rustPackages // {
      inherit
        rustc
        cargo
        rustc-unwrapped
        rustc-wrapper
        rustPlatform
        cargo-auditable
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
        cargo-auditable
        ;
    };
  in
  rustAttrs
  // {
    rustfmt = pkgsRust.rustfmt;
    clippy = pkgsRust.clippy;
    cargo-auditable = pkgsRust.cargo-auditable.override {
      inherit (pkgsRust) makeRustPlatform;
      buildPackages = pkgsRust.buildPackages // {
        inherit rustc cargo rustc-unwrapped;
        rustc-wrapper = rustc;
      };
    };
    cargo-auditable-cargo-wrapper = pkgsRust.cargo-auditable-cargo-wrapper.override {
      inherit cargo cargo-auditable;
    };
    git = prev.git.override {
      rustSupport = false;
      inherit rustc cargo;
    };
    buildPackages = prev.buildPackages // rustAttrs;
  }
)
