# Std-only RUNPATH helper for systemd FDO dlopen notes.
#
# wrapRustcWith and non-compiler attrs come from nix/mail-host-rust.nix,
# the same github rev as flake input nixpkgs-rust (do not invent another
# compiler):
#   rev 90fcc98f209dfeaaa598e945beb07f767fb5a383
#   narHash sha256-GX20KCOqG+ND/9/2bdv8V1WHUKvD4FX9knImQbZkUWE=
# Compilers are official dist 1.101.0 wrapRustcWith from
# nix/horizon-rust-1.101.0-overlay.nix.
#
# The default cargoCheckHook is replaced so checkPhase runs cargo test
# AND cargo clippy -- -D warnings. builtin-units runs cargo test only.
# This helper adds clippy. doCheck stays true. No crates.io deps.
# patchelf is a check-time PATH program; the helper execs it from PATH.
{ system }:
let
  pkgsRust0 = import ../mail-host-rust.nix { inherit system; };
  pkgsRust = pkgsRust0.appendOverlays [ (import ../horizon-rust-1.101.0-overlay.nix) ];
  lib = pkgsRust.lib;
  crate = ../../crates/surmount-systemd-dlopen-runpath;
in
pkgsRust.rustPlatform.buildRustPackage {
  pname = "surmount-systemd-dlopen-runpath";
  version = "0.1.0";
  src = lib.cleanSource crate;
  cargoLock.lockFile = crate + "/Cargo.lock";
  strictDeps = true;
  doCheck = true;
  nativeBuildInputs = [
    pkgsRust.rustc
    pkgsRust.cargo
    pkgsRust.clippy
    pkgsRust.patchelf
  ];
  nativeCheckInputs = [ pkgsRust.patchelf ];
  checkPhase = ''
    runHook preCheck
    cargo test
    cargo clippy -- -D warnings
    runHook postCheck
  '';
  meta = {
    description = "systemd FDO dlopen RUNPATH helper (rustc ${pkgsRust.rustc.name})";
    mainProgram = "surmount-systemd-dlopen-runpath";
    license = lib.licenses.unlicense;
    platforms = lib.platforms.linux;
  };
}
