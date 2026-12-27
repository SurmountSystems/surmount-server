# Hermetic crane build of crates/surmount-ingress-router.
# The crate Cargo.toml still has a local [workspace] table (L2-REG leftover).
# Do not use cargoExtraArgs = "-p surmount-ingress-router" until that enrollment.
# Official dist rustc is 1.101.0 (wrapRustcWith). This file does not wrap rustc.
#
# Call as: pkgs.callPackage ./surmount-ingress-router.nix { inherit craneLib; }

{
  lib,
  craneLib,
  pkg-config,
  cmake,
  perl,
}:
let
  craneLib' = craneLib.overrideScope (
    _final: _prev: {
      cargoProfile = "release";
    }
  );
  src = craneLib'.path ../../crates/surmount-ingress-router;
  common = {
    inherit src;
    pname = "surmount-ingress-router";
    version = "0.1.0";
    nativeBuildInputs = [
      pkg-config
      cmake
      perl
    ];
    doCheck = true;
  };
  cargoArtifacts = craneLib'.buildDepsOnly common;
in
craneLib'.buildPackage (
  common
  // {
    inherit cargoArtifacts;
    meta = {
      description = "Surmount public ingress, HA control socket, and fenced promote";
      mainProgram = "surmount-ingress-router";
    };
  }
)
