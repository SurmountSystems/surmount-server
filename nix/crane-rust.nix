# Host package set with nixpkgs-rust compilers for crane.mkLib.
#
# crane-utils is rustPlatform.buildRustPackage from the mkLib pkgs, not
# from overrideToolchain. Host release-26.11 rustc is 1.99.1. Overlay
# the nixpkgs-rust rustc 1.100.1 compilers so crane-utils does not take
# that 1.99.1. C libraries stay the caller pkgs. overrideToolchain still
# supplies the joined toolchain for crate builds.
#
# Call as: import ./crane-rust.nix { inherit pkgs pkgsRust; }
{ pkgs, pkgsRust }:
pkgs.extend (
  _final: prev: {
    rustc = pkgsRust.rustc;
    cargo = pkgsRust.cargo;
    rustc-unwrapped = pkgsRust.rustc-unwrapped;
    rustfmt = pkgsRust.rustfmt;
    clippy = pkgsRust.clippy;
    cargo-auditable = pkgsRust.cargo-auditable;
    rustPlatform = prev.makeRustPlatform {
      inherit (pkgsRust) rustc cargo;
    };
  }
)
