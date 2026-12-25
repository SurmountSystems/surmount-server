# Std-only RUNPATH helper for systemd FDO dlopen notes.
#
# Toolchain pin is nix/mail-host-rust.nix, the same github rev as flake
# input nixpkgs-rust (do not invent another compiler):
#   rev 90fcc98f209dfeaaa598e945beb07f767fb5a383
#   narHash sha256-GX20KCOqG+ND/9/2bdv8V1WHUKvD4FX9knImQbZkUWE=
# 1_100.nix there sets rustcVersion = "1.100.1".
#
# The default cargoCheckHook is replaced so checkPhase runs cargo test
# AND cargo clippy -- -D warnings. builtin-units runs cargo test only.
# This helper adds clippy. doCheck stays true. No crates.io deps.
# patchelf is a check-time PATH program; the helper execs it from PATH.
{ system }:
let
  pkgsRust = import ../mail-host-rust.nix { inherit system; };
  toolchain = import ../rust-toolchain.nix { pkgs = pkgsRust; };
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
    toolchain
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
    description = "systemd FDO dlopen RUNPATH helper (rustc ${toolchain.name})";
    mainProgram = "surmount-systemd-dlopen-runpath";
    license = lib.licenses.unlicense;
    platforms = lib.platforms.linux;
  };
}
