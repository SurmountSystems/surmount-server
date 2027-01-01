# Hermetic crane build of crates/fleet-scanner.
# Call as:
#   pkgs.callPackage ./fleet-scanner.nix { inherit craneLib pkgsRust; }
# Overlay rustc 1.101.0 wrapRustcWith via nix/rust-toolchain.nix
# (pkgsRust.rustc). This binary is not rustc, cargo, or lzbt.

{
  lib,
  pkgs,
  pkgsRust ? pkgs,
  craneLib,
}:
let
  rustToolchain = import ../rust-toolchain.nix { pkgs = pkgsRust; };
  craneLib' = craneLib.overrideToolchain rustToolchain;

  src = lib.cleanSourceWith {
    src = craneLib'.path ../..;
    filter = path: type: craneLib'.filterCargoSources path type;
  };

  commonArgs = {
    inherit src;
    pname = "fleet-scanner";
    version = "0.1.0";
    strictDeps = true;
    nativeBuildInputs = [ ];
    buildInputs = [ ];
    cargoExtraArgs = "-p fleet-scanner";
  };

  cargoArtifacts = craneLib'.buildDepsOnly commonArgs;
in
craneLib'.buildPackage (
  commonArgs
  // {
    inherit cargoArtifacts;
    cargoTestExtraArgs = "-p fleet-scanner";
    passthru = {
      rustc = pkgsRust.rustc;
    };
    meta = {
      description = "0015 fleet-probe writer: framed postcard row, no network listener";
      mainProgram = "fleet-scanner";
      license = lib.licenses.unlicense;
    };
  }
)
