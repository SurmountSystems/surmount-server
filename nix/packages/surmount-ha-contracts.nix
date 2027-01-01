# Hermetic crane build of crates/surmount-ha-contracts (lib only).
# Workspace member already exists. Use cargoExtraArgs = "-p".
# No flake app. Dest 80-core gates wait; dest dest-eval does not build this.
#
# Call as: pkgs.callPackage ./surmount-ha-contracts.nix { inherit craneLib; }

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
    pname = "surmount-ha-contracts";
    version = "0.1.0";
    strictDeps = true;
    nativeBuildInputs = [ ];
    buildInputs = [ ];
    cargoExtraArgs = "-p surmount-ha-contracts";
  };

  cargoArtifacts = craneLib'.buildDepsOnly commonArgs;
in
craneLib'.buildPackage (
  commonArgs
  // {
    inherit cargoArtifacts;
    doCheck = true;
    # Lib-only crate: cargo install has no bins.
    cargoInstallCommand = "mkdir -p $out";
    meta = {
      description = "Frozen HA types: node, slot, epoch, fence, route, envelope, directory, probe, trust";
      license = lib.licenses.unlicense;
    };
  }
)
