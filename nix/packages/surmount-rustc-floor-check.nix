# Hermetic crane build of crates/surmount-rustc-floor-check.
# Call as:
#   pkgs.callPackage ./surmount-rustc-floor-check.nix { inherit craneLib pkgsRust; }
# Overlay rustc 1.101.0 wrapRustcWith via nix/rust-toolchain.nix
# (pkgsRust.rustc). Do not classify this binary as rustc, cargo, or lzbt.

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
    filter =
      path: type:
      (craneLib'.filterCargoSources path type)
      || (builtins.match ".*/crates/surmount-rustc-floor-check/testdata(/.*)?" (toString path) != null);
  };

  commonArgs = {
    inherit src;
    pname = "surmount-rustc-floor-check";
    version = "0.1.0";
    strictDeps = true;
    nativeBuildInputs = [ ];
    buildInputs = [ ];
    cargoExtraArgs = "-p surmount-rustc-floor-check";
  };

  cargoArtifacts = craneLib'.buildDepsOnly commonArgs;
in
craneLib'.buildPackage (
  commonArgs
  // {
    inherit cargoArtifacts;
    cargoTestExtraArgs = "-p surmount-rustc-floor-check";
    passthru = {
      rustc = pkgsRust.rustc;
    };
    meta = {
      description = "Fail closed when a store listing is below the rustc 1.101.0 floor";
      mainProgram = "surmount-rustc-floor-check";
      license = lib.licenses.unlicense;
    };
  }
)
