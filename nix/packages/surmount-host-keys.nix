# Hermetic crane build of crates/surmount-host-keys.
# Isolated crate until L2-REG enrolls it as a workspace member.
# Do not use cargoExtraArgs = "-p surmount-host-keys" until that enrollment.
# Dest cargo tests use throwaway temp keys. This derivation runs
# those tests (doCheck true). Host private keys never move.
#
# Call as: pkgs.callPackage ./surmount-host-keys.nix { inherit craneLib; }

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
    src = craneLib'.path ../../crates/surmount-host-keys;
    filter = path: type: craneLib'.filterCargoSources path type;
  };

  commonArgs = {
    inherit src;
    pname = "surmount-host-keys";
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
      description = "Local host key provisioning. Private keys never leave this host.";
      mainProgram = "surmount-host-keys";
      license = lib.licenses.unlicense;
    };
  }
)
