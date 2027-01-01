# Hermetic crane build of crates/surmount-ha-dns.
# Isolated crate until L2-REG enrolls it as a workspace member.
# Do not use cargoExtraArgs = "-p surmount-ha-dns" until that enrollment.
# Credentials stay off this derivation. No live Namecheap.
#
# Call as: pkgs.callPackage ./surmount-ha-dns.nix { inherit craneLib; }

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
    src = craneLib'.path ../../crates/surmount-ha-dns;
    filter = path: type: craneLib'.filterCargoSources path type;
  };

  commonArgs = {
    inherit src;
    pname = "surmount-ha-dns";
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
      description = "Per-host DNS-01 and DKIM publication. Private keys never leave the host.";
      mainProgram = "surmount-ha-dns";
      license = lib.licenses.unlicense;
    };
  }
)
