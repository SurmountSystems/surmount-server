# rustc from the package set the caller passes. Cargo, clippy, and
# rustfmt are official dist 1.101.0 via mail-host-rust callPackage
# (dest-eval pin identity). Crane, the dev shell, and Splora pass
# nixpkgs-rust after nix/horizon-rust-1.101.0-overlay.nix wrapRustcWith.
# Do not pass the mail-host channel.
# rustc is the caller rustc (official dist 1.101.0 wrapRustcWith when
# the caller is that overlay). Cargo is official dist 1.101.0 from
# ./official-dist-cargo-1.101.0.nix, not pkgs.cargo (hydra 4w7i8bjh
# or host-channel 1.99.1). Keep callPackage of that file.
# clippy nested official-dist rustc must be wrap 1.101.0 unwrapped, not
# mailHostRust rustc 1.100.1 (same redirect as noHaskell clippy).
# pkgs.clippy from mkPkgsBare is rustc-wrapper-1.99.1 and must not join
# surmount-rust. This file does not wrap cargo --version.
# The derivation name is surmount-rust. craneLib.overrideToolchain uses
# this join as rustc/cargo/clippy/rustfmt on lzbt-systemd-deps.
{ pkgs }:
let
  rustc = pkgs.rustc;
  rustc-unwrapped = pkgs.rustc-unwrapped;
  mailHostRust = import ./mail-host-rust.nix {
    system = pkgs.stdenv.hostPlatform.system;
  };
  cargo = mailHostRust.callPackage ./official-dist-cargo-1.101.0.nix { };
  clippy = mailHostRust.callPackage ./official-dist-clippy-1.101.0.nix {
    callPackage =
      path: args:
      if builtins.baseNameOf (toString path) == "official-dist-rustc-1.101.0.nix" then
        rustc-unwrapped
      else
        mailHostRust.callPackage path args;
  };
  rustfmt = mailHostRust.callPackage ./official-dist-rustfmt-1.101.0.nix { };
  compilers = [
    rustc
    cargo
    clippy
    rustfmt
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
