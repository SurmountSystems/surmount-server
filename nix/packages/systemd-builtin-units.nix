# Rust replacement for systemd 262.2 src/core/generate-builtin-units.py.
#
# Toolchain pin is nix/mail-host-rust.nix, the same github rev as flake
# input nixpkgs-rust (do not invent another compiler):
#   rev 90fcc98f209dfeaaa598e945beb07f767fb5a383
#   narHash sha256-GX20KCOqG+ND/9/2bdv8V1WHUKvD4FX9knImQbZkUWE=
# 1_100.nix there sets rustcVersion = "1.100.1". This file imports that
# pinned set so the systemd native build does not depend on the
# mail-host channel rustc.
#
# The default checkPhase is cargoCheckHook (`cargo test`). doCheck
# stays true. The crate has no crates.io dependencies.
{ system }:
let
  pkgsRust = import ../mail-host-rust.nix { inherit system; };
  toolchain = import ../rust-toolchain.nix { pkgs = pkgsRust; };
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
  # On PATH during the build so the 1.100.1 pin is an input.
  # rustPlatform already runs cargo and rustc from this same set.
  nativeBuildInputs = [ toolchain ];
  meta = {
    description = "systemd 262.2 generate-builtin-units replacement (rustc ${toolchain.name})";
    mainProgram = "surmount-systemd-builtin-units";
    license = lib.licenses.unlicense;
    platforms = lib.platforms.linux;
  };
}
