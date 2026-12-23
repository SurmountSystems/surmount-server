# Host package set with nixpkgs-rust compilers for crane.mkLib.
#
# crane-utils is rustPlatform.buildRustPackage from the mkLib pkgs, not
# from overrideToolchain. Host nixos-unstable rustc is 1.99.1. Overlay
# the nixpkgs-rust rustc 1.100.1 so crane-utils does not take that
# 1.99.1 rustc. Cargo is official-dist 1.100.1 through
# nix/horizon-substitutable-cargo.nix. nixpkgs-rust cargo 4w7i8bjh is
# hydra 404; a from-source cargo-1.100.1 rebuild is dzcqnhga class and
# pulls python3-*-env. Host-channel cargo 1.99.1 leaked
# rustc-wrapper-1.99.1 into the mail-host wrap PATH. rustfmt, clippy,
# cargo-auditable and cargo-auditable-cargo-wrapper come from the caller
# pkgs. Every caller passes a set with nix/horizon-rust-1.100.1-overlay.nix
# (mkPkgsBare or nix/splora-web-nixpkgs.nix), where they are 1.100.1.
# C libraries stay the caller pkgs.
# overrideToolchain still supplies the joined toolchain for crate
# builds. Mail-host overlay does not import this file.
#
# Call as: import ./crane-rust.nix { inherit pkgs pkgsRust; }
{ pkgs, pkgsRust }:
let
  cargo = import ./horizon-substitutable-cargo.nix {
    cargo = pkgs.callPackage ./official-dist-cargo-1.100.1.nix { };
  };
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
