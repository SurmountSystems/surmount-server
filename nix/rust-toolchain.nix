# Compilers from the package set the caller passes, except cargo.
# Crane, the dev shell, and Splora pass nixpkgs-rust after
# nix/horizon-rust-1.101.0-overlay.nix wrapRustcWith.
# Do not pass the mail-host channel.
# rustc is the caller rustc. Cargo is official dist 1.101.0 from
# ./official-dist-cargo-1.101.0.nix, not pkgs.cargo.
# This file does not wrap cargo --version.
# The derivation name is surmount-rust.
{ pkgs }:
let
  cargo = pkgs.callPackage ./official-dist-cargo-1.101.0.nix { };
  compilers = [
    pkgs.rustc
    cargo
    pkgs.clippy
    pkgs.rustfmt
  ];
in
pkgs.symlinkJoin {
  name = "surmount-rust";
  paths = compilers;
  passthru = {
    paths = compilers;
    rustc = pkgs.rustc;
    inherit cargo;
  };
}
