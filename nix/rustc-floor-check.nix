# rustc/cargo/rustc-wrapper floor: store-path identity against pinned
# overlay rustc 1.100.1 and official-dist cargo 1.100.1.
# Not version strings. The ELF is the builder (no bash).
#
# destTests: crane cargoTest. A1 1.99.1 listings fail; a 1.100.1 name
# with a different store hash than the allowlist also fails.
# listingFixtureCheck runs the ELF on the fixture listing plus fixture
# allowlist. checkToplevel walks a NixOS toplevel via pkgs.closureInfo
# store-paths against the real pinned toolchain outputs.
#
# checkListing uses derivation so the ELF is argv0. stdenv mkDerivation
# keeps bash as builder and passes --listing to bash (usage, exit 2).
#
# Call from flake.nix checks:
#   rustcFloor = import ./nix/rustc-floor-check.nix {
#     inherit lib pkgs craneLib commonArgs cargoArtifacts;
#   };
#   rustcFloor.checkToplevel {
#     name = "rustc-floor-mail-vps";
#     toplevel = self.nixosConfigurations.mail-vps.config.system.build.toplevel;
#     inherit pinnedRustc pinnedCargo pinnedRustcWrapper;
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
        description = "Fail if rustc, cargo, or rustc-wrapper store paths are not the pinned toolchain outputs";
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

  listingFixture = ../crates/surmount-rustc-floor-check/testdata/floor-1.100.1.txt;
  allowedFixture = ../crates/surmount-rustc-floor-check/testdata/allowed-1.100.1.txt;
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
in
{
  inherit
    destTests
    bin
    checkListing
    listingFixtureCheck
    checkToplevel
    ;
}
