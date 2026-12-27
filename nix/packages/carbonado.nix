# Hermetic crane build of crates/surmount-carbonado.
# Isolated crate until L2-REG enrolls it as a workspace member.
# Do not use cargoExtraArgs = "-p surmount-carbonado" until that enrollment.
# Official dist rustc is 1.101.0 (wrapRustcWith). This file does not wrap rustc.
#
# Call as:
#   pkgs.callPackage ./carbonado.nix { inherit craneLib pkgsRust; }
# L2-REG enrolls pkgs.surmount-carbonado. Do not edit flake.nix from T1.
# Horizon NEVER cargo. Crane on dest builds the crate.
#
# carbonado 0.7.2 from https://github.com/SurmountSystems/carbonado
# carbonado-node 0.1.0 from https://github.com/SurmountSystems/carbonado-node
# (carbonado-node is not on crates.io). Tag none.
# Crate L3 adds bin/surmount-carbonadod (start --config, start --config
# --role backup, scrub --config). This derivation installs every bin the
# crate declares. Expected: /bin/surmount-carbonado and /bin/surmount-carbonadod.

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
    src = craneLib'.path ../../crates/surmount-carbonado;
    filter =
      path: type:
      let
        name = baseNameOf path;
      in
      # Quote: name != "Cargo.toml.orig"
      name != "Cargo.toml.orig"
      && (
        (craneLib'.filterCargoSources path type)
        || (lib.hasInfix "/testdata/" path)
      );
  };

  # bitcoinpqc 0.4.1 CMake FetchContent clones bitcoin-core/secp256k1 GIT_TAG
  # v0.7.1 (commit 1a53f4961f337b4d166c25fce72ef0dc88806618 from that crate's
  # build.rs). Nix sandbox has no git/network. Pin that commit as SOURCE_DIR.
  secp256k1Src = pkgs.fetchFromGitHub {
    owner = "bitcoin-core";
    repo = "secp256k1";
    rev = "1a53f4961f337b4d166c25fce72ef0dc88806618";
    hash = "sha256-DnBgetf+98n7B1JGtyTdxyc+yQ51A3+ueTIPPSWCm4E=";
  };

  # Crane git vendor runs `cargo package -l` on the carbonado git checkout
  # (SurmountSystems/carbonado rev 9f3746ca..., never bitmask-stack).
  # That tree still has crates.io leftover Cargo.toml.orig (reserved).
  # Filter quoted: find . -name Cargo.toml.orig -delete
  # Keep overrideVendorGitCheckout on vendorCargoDeps, not commonArgs
  # (mkCargoDerivation would coerce it into a derivation env var).
  cargoVendorDir = craneLib'.vendorCargoDeps {
    inherit src;
    overrideVendorGitCheckout =
      _ps: drv:
      drv.overrideAttrs (old: {
        postPatch = (old.postPatch or "") + ''
          find . -name Cargo.toml.orig -delete
        '';
      });
    overrideVendorCargoPackage =
      p: drv:
      if p.name == "bitcoinpqc" then
        drv.overrideAttrs (old: {
          postPatch = (old.postPatch or "") + ''
            cp -R ${secp256k1Src} libbitcoinpqc/secp256k1-src
            chmod -R u+w libbitcoinpqc/secp256k1-src
            sed -i '/^FetchContent_Declare(/i set(FETCHCONTENT_SOURCE_DIR_SECP256K1 "''${CMAKE_CURRENT_SOURCE_DIR}/secp256k1-src")' \
              libbitcoinpqc/CMakeLists.txt
          '';
        })
      else
        drv;
  };

  pins = {
    rustcVersion = "1.101.0";
    wrapRustcWith = "1.101.0";
    bins = [
      "surmount-carbonado"
      "surmount-carbonadod"
    ];
    carbonado = {
      owner = "SurmountSystems";
      repo = "carbonado";
      url = "https://github.com/SurmountSystems/carbonado";
      rev = "9f3746ca5f37451fbaff52aadff90863d143530b";
      ref = "HB-1";
      version = "0.7.2";
      tag = null;
    };
    carbonado-node = {
      owner = "SurmountSystems";
      repo = "carbonado-node";
      url = "https://github.com/SurmountSystems/carbonado-node";
      rev = "698fcd7e3582bf008da57c86d678d964593ab519";
      ref = "HB/update-2026";
      version = "0.1.0";
      tag = null;
      cratesIo = false;
    };
    note = "L2-REG enrolls this file as pkgs.surmount-carbonado from nix/packages/carbonado.nix.";
  };

  commonArgs = {
    inherit src cargoVendorDir;
    pname = "surmount-carbonado";
    version = "0.1.0";
    strictDeps = true;
    nativeBuildInputs = [
      pkgs.cmake
      pkgs.llvmPackages.clang
      pkgs.rustPlatform.bindgenHook
    ];
    buildInputs = [ ];
    # Keep secp256k1Src a direct reference of the crate drv, not only a
    # string inside the vendored bitcoinpqc CMakeLists.
    env.SURMOUNT_SECP256K1_SRC = secp256k1Src;
  };

  cargoArtifacts = craneLib'.buildDepsOnly commonArgs;
in
craneLib'.buildPackage (
  commonArgs
  // {
    inherit cargoArtifacts;
    doCheck = true;
    postInstall = ''
      test -x "$out/bin/surmount-carbonado"
      test -x "$out/bin/surmount-carbonadod"
    '';
    meta = {
      description = "Surmount Carbonado 0.7.2 plus carbonado-node 0.1.0 (Unix-socket object store)";
      homepage = "https://github.com/SurmountSystems/carbonado";
      mainProgram = "surmount-carbonadod";
      license = lib.licenses.mit;
    };
    passthru = {
      inherit pins;
      rustcVersion = "1.101.0";
      wrapRustcWith = "1.101.0";
    };
  }
)
