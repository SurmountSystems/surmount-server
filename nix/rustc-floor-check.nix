# Rust toolchain floor: store-path identity against pinned overlay rustc
# 1.101.0 and official-dist cargo 1.101.0. The ELF classifies rustc,
# rustc-wrapper, cargo, auditable-cargo, clippy and rustfmt (bootstrap
# names included). Not version strings. The ELF is the builder (no bash).
#
# checkBuildGraph walks the build-time .drv graph, not the runtime
# closure. The toplevel .drv (output dependency discarded) is a plain
# input, so the sandbox holds its .drv closure and nothing in the system
# is built. The ELF reads those .drv files (--drv-graph) and checks them
# against the .drv closure of the pinned toolchain roots (--pinned-drv).
# Nix exportReferencesGraph is not used: for a .drv it also pulls in every
# output, so the whole system would have to be built first. Pure flake
# evaluation cannot read .drv files, so the walk is in the builder. Every pinned root must be 1.101.0 at eval
# time, so a 1.99.1 or 1.100.1 root cannot widen the pinned graph. A host-local
# profile is covered when the flake source has host-local (the staged
# path: flake the deploy pipeline builds on the host).
#
# destTests: crane cargoTest. A1 1.99.1 listings fail; a 1.100.1 listing
# is below-floor; a 1.100.1 name with a different store hash than the
# allowlist also fails. listingFixtureCheck and graphFixtureCheck run the
# ELF on the 1.101.0 fixture listing plus 1.101.0 fixture allowlist.
# 1.100.1 listing fixtures stay as below-floor red. checkToplevel walks a
# NixOS toplevel via pkgs.closureInfo store-paths against the real pinned
# toolchain outputs.
#
# checkListing uses derivation so the ELF is argv0. stdenv mkDerivation
# keeps bash as builder and passes --listing to bash (usage, exit 2).
#
# Call from flake.nix checks:
#   rustcFloor = import ./nix/rustc-floor-check.nix {
#     inherit lib pkgs craneLib commonArgs cargoArtifacts;
#   };
#   rustcFloor.checkNamed {
#     name = "rustc-floor-mail-vps";
#     roots = [ self.packages.${system}.management-ui ... ];
#     inherit pinnedRustc pinnedCargo pinnedRustcWrapper;
#   };
#   rustcFloor.checkToplevel {
#     name = "rustc-floor-mail-vps-eval";
#     toplevel = self.nixosConfigurations.mail-vps.config.system.build.toplevel;
#     inherit pinnedRustc pinnedCargo pinnedRustcWrapper;
#   };
#   rustcFloor.checkBuildGraph {
#     name = "rustc-floor-mail-vps-build-graph";
#     toplevel = self.nixosConfigurations.mail-vps.config.system.build.toplevel;
#     pinnedRoots = [ pkgsRustFloor.rustc-unwrapped officialDistCargo ... ];
#   };
#   rustcFloor.checkBuildGraph {
#     name = "rustc-floor-surmount-2-build-graph";
#     toplevel = self.nixosConfigurations.surmount-2.config.system.build.toplevel;
#     pinnedRoots = [ pkgsRustFloor.rustc-unwrapped officialDistCargo ... ];
#   };
{
  lib,
  pkgs,
  craneLib,
  commonArgs,
  cargoArtifacts,
}:
let
  pname = "surmount-rustc-floor-check";
  crateArgs = commonArgs // {
    inherit cargoArtifacts;
    inherit pname;
    cargoExtraArgs = "-p ${pname}";
  };

  destTests = craneLib.cargoTest (
    crateArgs
    // {
      cargoTestExtraArgs = "-p ${pname}";
    }
  );

  bin = craneLib.buildPackage (
    crateArgs
    // {
      doCheck = false;
      cargoTestExtraArgs = "-p ${pname}";
      meta = {
        description = "Fail if rust toolchain store paths or .drvs are not the pinned toolchain";
        mainProgram = pname;
        license = lib.licenses.unlicense;
      };
    }
  );

  # ELF is argv0. listing and allowed are store files in args.
  checkListing =
    {
      name,
      listing,
      allowed,
    }:
    derivation {
      inherit name;
      inherit (pkgs.stdenv.hostPlatform) system;
      builder = "${bin}/bin/surmount-rustc-floor-check";
      args = [
        "--listing"
        "${listing}"
        "--allowed"
        "${allowed}"
      ];
    };

  listingFixture = ../crates/surmount-rustc-floor-check/testdata/floor-1.101.0.txt;
  allowedFixture = ../crates/surmount-rustc-floor-check/testdata/allowed-1.101.0.txt;
  listingFixtureCheck = checkListing {
    name = "rustc-floor-listing-check";
    listing = listingFixture;
    allowed = allowedFixture;
  };

  checkToplevel =
    {
      name,
      toplevel,
      pinnedRustc,
      pinnedCargo,
      pinnedRustcWrapper,
    }:
    let
      allowedListing = pkgs.writeText "rustc-floor-allowed.txt" ''
        ${pinnedRustc}
        ${pinnedCargo}
        ${pinnedRustcWrapper}
      '';
      closure = pkgs.closureInfo { rootPaths = [ toplevel ]; };
    in
    checkListing {
      inherit name;
      listing = "${closure}/store-paths";
      allowed = allowedListing;
    };

  checkNamed =
    {
      name,
      roots,
      pinnedRustc,
      pinnedCargo,
      pinnedRustcWrapper,
    }:
    let
      allowedListing = pkgs.writeText "rustc-floor-allowed.txt" ''
        ${pinnedRustc}
        ${pinnedCargo}
        ${pinnedRustcWrapper}
      '';
      closure = pkgs.closureInfo { rootPaths = roots; };
    in
    checkListing {
      inherit name;
      listing = "${closure}/store-paths";
      allowed = allowedListing;
    };

  floorVersion = "1.101.0";
  # The .drv itself as a plain input, not its outputs: the build sandbox
  # gets the .drv closure (every input .drv file) and nothing is built.
  drvOf = drv: builtins.unsafeDiscardOutputDependency drv.drvPath;

  graphFixtureCheck = checkListing {
    name = "rustc-floor-build-graph-fixture-check";
    listing = ../crates/surmount-rustc-floor-check/testdata/drv-graph-1.101.0.txt;
    allowed = ../crates/surmount-rustc-floor-check/testdata/allowed-graph-1.101.0.txt;
  };

  checkBuildGraph =
    {
      name,
      toplevel,
      pinnedRoots,
    }:
    let
      notFloor = builtins.filter (d: lib.getVersion d != floorVersion) pinnedRoots;
    in
    assert
      notFloor == [ ]
      || throw "${name}: pinned roots must be ${floorVersion}: ${
        lib.concatMapStringsSep " " (d: d.name) notFloor
      }";
    derivation {
      inherit name;
      inherit (pkgs.stdenv.hostPlatform) system;
      builder = "${bin}/bin/surmount-rustc-floor-check";
      args = [
        "--drv-graph"
        (drvOf toplevel)
      ]
      # Pins from several package sets often share a .drv; pass each once.
      ++ lib.concatMap (p: [
        "--pinned-drv"
        p
      ]) (lib.unique (map drvOf pinnedRoots));
    };
in
{
  inherit
    destTests
    bin
    checkListing
    listingFixtureCheck
    graphFixtureCheck
    checkToplevel
    checkNamed
    checkBuildGraph
    ;
}
