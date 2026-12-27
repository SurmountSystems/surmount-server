# Hermetic crane build of crates/surmount-pg-ha.
# Isolated crate until L2-REG enrolls it as a workspace member.
# Do not use cargoExtraArgs = "-p surmount-pg-ha" until that enrollment.
# Dest cargo tests use real PostgreSQL 18. This derivation runs
# those tests (doCheck true). Host private keys never move.
#
# Call as: pkgs.callPackage ./surmount-pg-ha.nix { inherit craneLib; }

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
    src = craneLib'.path ../../crates/surmount-pg-ha;
    filter = path: type: craneLib'.filterCargoSources path type;
  };

  commonArgs = {
    inherit src;
    pname = "surmount-pg-ha";
    version = "0.1.0";
    strictDeps = true;
    nativeBuildInputs = [ ];
    buildInputs = [ ];
  };

  cargoArtifacts = craneLib'.buildDepsOnly commonArgs;
in
craneLib'.buildPackage (
  commonArgs
  // {
    inherit cargoArtifacts;
    doCheck = true;
    meta = {
      description = "PostgreSQL 18 HA failover and fencing controller";
      mainProgram = "surmount-pg-ha";
      license = lib.licenses.unlicense;
    };
  }
)
