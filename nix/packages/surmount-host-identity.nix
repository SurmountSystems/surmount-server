# Hermetic crane build of crates/surmount-host-identity.
# Isolated crate until L2-REG enrolls it as a workspace member.
# Do not use cargoExtraArgs = "-p surmount-host-identity" until that enrollment.
# Credentials stay off this derivation. No live Namecheap. No tokens.
#
# Call as: pkgs.callPackage ./surmount-host-identity.nix { inherit craneLib; }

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
    src = craneLib'.path ../../crates/surmount-host-identity;
    filter = path: type: craneLib'.filterCargoSources path type;
  };

  commonArgs = {
    inherit src;
    pname = "surmount-host-identity";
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
    meta = {
      description = "Per-host DNS-01 TLS certificates and DKIM selectors. Private keys never leave the host.";
      mainProgram = "surmount-host-identity";
      license = lib.licenses.unlicense;
    };
  }
)
