# Hermetic crane build of crates/surmount-uptime-monitor.
# Workspace member. Enrolled as pkgs.surmount-uptime-monitor from flake.nix
# packages and overlay (cargoExtraArgs = "-p surmount-uptime-monitor").
# Call as: pkgs.callPackage ./surmount-uptime-monitor.nix { inherit craneLib pkgsRust; }
# Unit lives in modules/uptime-monitor.nix. Horizon never cargo.
# This file does not invoke cargo, rustc, or clippy.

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
    pname = "surmount-uptime-monitor";
    version = "0.1.0";
    strictDeps = true;
    nativeBuildInputs = [ ];
    buildInputs = [ ];
    cargoExtraArgs = "-p surmount-uptime-monitor";
  };

  cargoArtifacts = craneLib'.buildDepsOnly commonArgs;
in
craneLib'.buildPackage (
  commonArgs
  // {
    inherit cargoArtifacts;
    cargoTestExtraArgs = "-p surmount-uptime-monitor";
    meta = {
      description = "Mutual and external clearnet and onion uptime probes with HA epoch samples";
      mainProgram = "surmount-uptime-monitor";
      license = lib.licenses.unlicense;
    };
  }
)
