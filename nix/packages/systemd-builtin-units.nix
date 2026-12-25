# Rust replacement for systemd 262.2 src/core/generate-builtin-units.py.
#
# wrapRustcWith and non-compiler attrs come from nix/mail-host-rust.nix,
# the same github rev as flake input nixpkgs-rust (do not invent another
# compiler):
#   rev 90fcc98f209dfeaaa598e945beb07f767fb5a383
#   narHash sha256-GX20KCOqG+ND/9/2bdv8V1WHUKvD4FX9knImQbZkUWE=
# Compilers are official dist 1.101.0 wrapRustcWith from
# nix/horizon-rust-1.101.0-overlay.nix. This file imports that pinned
# set so the systemd native build does not depend on the mail-host
# channel rustc.
#
# The default checkPhase is cargoCheckHook (`cargo test`). doCheck
# stays true. The crate has no crates.io dependencies.
{ system }:
let
  pkgsRust0 = import ../mail-host-rust.nix { inherit system; };
  pkgsRust = pkgsRust0.appendOverlays [ (import ../horizon-rust-1.101.0-overlay.nix) ];
  lib = pkgsRust.lib;
  crate = ../../crates/surmount-systemd-builtin-units;
in
pkgsRust.rustPlatform.buildRustPackage {
  pname = "surmount-systemd-builtin-units";
  version = "0.1.0";
  src = lib.cleanSource crate;
  cargoLock.lockFile = crate + "/Cargo.lock";
  strictDeps = true;
  doCheck = true;
  # On PATH during the build so the official dist 1.101.0 wrapRustcWith
  # pin is an input. rustPlatform already runs cargo and rustc from this
  # same set.
  nativeBuildInputs = [
    pkgsRust.rustc
    pkgsRust.cargo
  ];
  meta = {
    description = "systemd 262.2 generate-builtin-units replacement (rustc ${pkgsRust.rustc.name})";
    mainProgram = "surmount-systemd-builtin-units";
    license = lib.licenses.unlicense;
    platforms = lib.platforms.linux;
  };
}
