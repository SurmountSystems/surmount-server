# Crane source-build of lanzaboote rust/uefi stub.
# Caller craneLib is crane.mkLib of nix/crane-rust.nix (official dist
# rustc 1.101.0 wrapRustcWith) plus overrideToolchain from
# nix/rust-toolchain.nix. Do not use the lanzaboote flake rust-overlay
# toolchain. crane-utils is rustPlatform.buildRustPackage from mkLib
# pkgs, not overrideToolchain; crane-rust.nix overlays that onto wrap
# 1.101.0 so dest stub does not close over rustc-wrapper-1.99.1.
#
# rustc, cargo, and rustc-unwrapped are formals so dest destPkgsWrap can
# override them onto wrapRustcWith 1.101.0 like gitMinimal. rustc-unwrapped
# default is official dist 1.101.0, not nixpkgs rustc and not
# pkgsRust.rustc-unwrapped (stock nixpkgs rustc-wrapper 1.101.0 nq067
# wrapping pribrny). dest destPkgsWrap rebinds this formal onto the same
# official-dist unwrapped. dest rustc formal is wrapRustcWith of that
# official-dist unwrapped. craneLib.overrideToolchain uses dest
# rust-toolchain from those formals. Do not wrap nixpkgs rustc-unwrapped
# as the toolchain rustc (that is nq067). wrapRustcWith comes from
# pkgsRust (mailHostRust.wrapRustcWith on dest). rust-toolchain nested
# rustc (clippy rustlib) is dest rustc-unwrapped, not the UEFI overlay
# (pribrny). dest destPkgsWrap stub.override inherits dest clippy.
# Keep dest wrap rustc and dest cargo as stub rustc/cargo. Official
# dist rust-std x86_64-unknown-uefi is extra rustlib for
# CARGO_BUILD_TARGET only (rustStdUefi). Do not
# rustc-unwrapped.overrideAttrs (that names remaining rustc-1.101.0).
# Do not put rustc-unwrappedUefi on nativeBuildInputs. Do not put
# stock rustc on nativeBuildInputs. Manifest:
# https://static.rust-lang.org/dist/channel-rust-1.101.0.toml
# (accessed: 2026-12-27).
#
# Call as: pkgs.callPackage ./lanzaboote-stub.nix {
#   inherit craneLib pkgsRust;
#   inherit (pkgsRust) rustc cargo;
#   rustc-unwrapped = official-dist;
#   clippy = dest clippy;
#   lanzabooteSrc = lanzaboote;
# }
# Dest flake callPackage passes craneLib already overrideToolchain with
# dest rust-toolchain, not the unwrapped craneLib that still closes nq067.

{
  lib,
  pkgs,
  pkgsRust ? pkgs,
  rustc ? pkgsRust.rustc,
  cargo ? pkgsRust.cargo,
  rustc-unwrapped ? (
    (import ../mail-host-rust.nix {
      system = stdenv.hostPlatform.system;
    }).callPackage
      ../official-dist-rustc-1.101.0.nix
      { }
  ),
  clippy ? null,
  craneLib,
  lanzabooteSrc,
  writeText,
  stdenv,
  fetchurl,
}:
let
  uefiStdSrc =
    if stdenv.hostPlatform.system != "x86_64-linux" then
      throw "official dist rust-std 1.101.0 UEFI: x86_64-unknown-uefi tarball only (got ${stdenv.hostPlatform.system})"
    else
      fetchurl {
        url = "https://static.rust-lang.org/dist/2026-12-24/rust-std-1.101.0-x86_64-unknown-uefi.tar.xz";
        hash = "sha256-PpYr6JS+p9Qn9MnEP0VVQA9IccL967HLRpAu5fPeJ0E=";
      };
  # dest rustc formal is wrapRustcWith of official-dist rustc-unwrapped.
  # Do not wrap nixpkgs rustc-unwrapped (nq067 wrapping pribrny).
  # Extra UEFI rust-std is a compile-only rustlib tree, not
  # rustc-unwrapped.overrideAttrs (that names remaining rustc-1.101.0).
  # rust-toolchain clippy rustlib is dest rustc-unwrapped.
  rustStdUefi = pkgs.runCommand "rust-std-x86_64-unknown-uefi-1.101.0" { } ''
    mkdir -p "$out/lib/rustlib"
    mkdir -p rust-std-uefi
    tar -xf ${uefiStdSrc} -C rust-std-uefi
    cp -a rust-std-uefi/rust-std-1.101.0-x86_64-unknown-uefi/rust-std-x86_64-unknown-uefi/lib/rustlib/x86_64-unknown-uefi \
      "$out/lib/rustlib/"
    if [ ! -d "$out/lib/rustlib/x86_64-unknown-uefi" ]; then
      echo "official dist rust-std x86_64-unknown-uefi missing after install" >&2
      exit 1
    fi
  '';
  # dest wrap rustc sysroot is dest rustc-unwrapped. Join dest
  # rustc-unwrapped with extra UEFI rustlib so CARGO_BUILD_TARGET
  # finds x86_64-unknown-uefi without naming remaining rustc-1.101.0.
  uefiSysroot = pkgs.symlinkJoin {
    name = "surmount-rust-sysroot-uefi";
    paths = [
      rustc-unwrapped
      rustStdUefi
    ];
  };
  pkgsRustDest = pkgsRust // {
    inherit rustc cargo rustc-unwrapped;
  } // lib.optionalAttrs (clippy != null) {
    inherit clippy;
  };
  rustToolchainMinted = import ../rust-toolchain.nix { pkgs = pkgsRustDest; };
  rustfmt = builtins.elemAt rustToolchainMinted.passthru.paths 3;
  rustToolchain =
    if clippy != null then
      pkgs.symlinkJoin {
        name = "surmount-rust";
        paths = [
          rustc
          rustToolchainMinted.passthru.cargo
          clippy
          rustfmt
        ];
        passthru = {
          paths = [
            rustc
            rustToolchainMinted.passthru.cargo
            clippy
            rustfmt
          ];
          inherit rustc cargo;
        };
      }
    else
      rustToolchainMinted;
  craneLib' = craneLib.overrideToolchain rustToolchain;

  src = lib.sourceFilesBySuffices "${lanzabooteSrc}/rust/uefi" [
    ".rs"
    ".toml"
    ".lock"
  ];

  commonArgs = {
    inherit src;
    pname = "lanzaboote-stub";
    version = "1.2.0";
    strictDeps = true;
    CARGO_BUILD_TARGET = "${stdenv.hostPlatform.qemuArch}-unknown-uefi";
    CARGO_BUILD_RUSTFLAGS = "--sysroot ${uefiSysroot}";
    nativeBuildInputs = [ rustStdUefi ];
    dummyrs = writeText "dummy.rs" ''
      #![allow(unused)]

      #![cfg_attr(
        any(target_os = "none", target_os = "uefi"),
        no_std,
        no_main,
      )]

      #[cfg_attr(any(target_os = "none", target_os = "uefi"), panic_handler)]
      fn panic(_info: &::core::panic::PanicInfo<'_>) -> ! {
          loop {}
      }

      #[cfg_attr(any(target_os = "none", target_os = "uefi"), unsafe(export_name = "efi_main"))]
      fn main() {}
    '';
  };

  cargoArtifacts = craneLib'.buildDepsOnly commonArgs;
in
craneLib'.buildPackage (
  commonArgs
  // {
    inherit cargoArtifacts;
    postInstall = ''
      mkdir -p "$out/bin"
      if [ -e "$out/bin/lanzaboote_stub.efi" ]; then
        :
      elif [ -e "$out/bin/lanzaboote_stub" ]; then
        mv "$out/bin/lanzaboote_stub" "$out/bin/lanzaboote_stub.efi"
      else
        echo "lanzaboote stub EFI missing" >&2
        find "$out" -type f >&2
        exit 1
      fi
    '';
    passthru = {
      inherit rustc rustToolchain cargo;
    };
    meta = {
      description = "Lanzaboote UEFI stub (crane, rustc 1.101.0 wrapRustcWith)";
      license = lib.licenses.mit;
    };
  }
)
