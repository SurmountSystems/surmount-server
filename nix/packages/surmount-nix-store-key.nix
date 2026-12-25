# Hermetic crane build of crates/surmount-nix-store-key.
# Call as:
#   pkgs.callPackage ./surmount-nix-store-key.nix { inherit craneLib pkgsRust; }
# Overlay rustc 1.100.1 via nix/rust-toolchain.nix (pkgsRust.rustc).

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
    pname = "surmount-nix-store-key";
    version = "0.1.0";
    strictDeps = true;
    nativeBuildInputs = [ ];
    buildInputs = [ ];
    cargoExtraArgs = "-p surmount-nix-store-key";
  };

  cargoArtifacts = craneLib'.buildDepsOnly commonArgs;
in
craneLib'.buildPackage (
  commonArgs
  // {
    inherit cargoArtifacts;
    cargoTestExtraArgs = "-p surmount-nix-store-key";
    passthru = {
      rustc = pkgsRust.rustc;
    };
    meta = {
      description = "Mint dest Nix store signing key (surmount-builder-2) when absent";
      mainProgram = "surmount-nix-store-key";
      license = lib.licenses.unlicense;
    };
  }
)
