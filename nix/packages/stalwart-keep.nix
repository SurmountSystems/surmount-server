# Stalwart Keep coordination server package.
#
# Pin: SurmountSystems/stalwart-keep when that fork exists. Until then this
# file pins the upstream URL+rev (stalwartlabs/keep v1.0.2). Do not git
# commit a fork from this track. Do not clone the fork into this repo.
# If clone of SurmountSystems/stalwart-keep is blocked, keep this pattern.
#
# Matching Stalwart repository pin is 1.3.2 (pkgs.stalwart-mail-v1). Keep
# current release is v1.0.2 (commit 56d31d9). Live mail stays 1.2.4 and is
# not opened, deleted, replaced, or reimported by this package.
#
# Build from source with workspace rustc 1.101.0 once T13 overlays this
# callPackage. Overlay rustc is DRY-B. No second rustc in this file.
# Binary name is keep (crate keep-server). Zero Python.
#
# Dest-eval: importing this file with no arguments returns `pin` (no
# fetch, no cargo). callPackage returns the derivation. Dest cargo, if
# ever run, uses file lock /tmp/grok-oss-builder.lock and
# CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t6 never /dev/shm.
# Horizon NEVER cargo or rustc.

{
  lib ? null,
  fetchFromGitHub ? null,
  rustPlatform ? null,
  pkg-config ? null,
  cmake ? null,
  aws-lc ? null,
  openssl ? null,
  zlib ? null,
  zstd ? null,
}:

let
  pin = {
    pname = "stalwart-keep";
    version = "1.0.2";
    surmountOwner = "SurmountSystems";
    surmountRepo = "stalwart-keep";
    surmountUrl = "https://github.com/SurmountSystems/stalwart-keep";
    owner = "stalwartlabs";
    repo = "keep";
    url = "https://github.com/stalwartlabs/keep";
    rev = "v1.0.2";
    commit = "56d31d9f1ff84450a7cef588e4ae170ff279a7c0";
    matchingStalwart = "1.3.2";
    cargoCrate = "keep-server";
    binary = "keep";
    docs = "https://stalw.art/docs/cluster/coordination/keep/";
    # Dest prefetch (l3-t6-prefetch.md): tag v1.0.2 / fetchCargoVendor.
    # Dest-eval of `pin` does not fetch. doCheck stays true.
    hash = "sha256-2U1jO5nm2qNazNyehRte6GbOycKjcxbEptKH/rgSYoo=";
    cargoHash = "sha256-GrJ8uKLznlAyXIAZrLuFPV5drxcEV/pzFOigyOKS0vI=";
  };
in
if rustPlatform == null then
  pin
else
  rustPlatform.buildRustPackage {
    pname = pin.pname;
    version = pin.version;

    src = fetchFromGitHub {
      inherit (pin) owner repo rev hash;
    };

    cargoHash = pin.cargoHash;

    cargoBuildFlags = [
      "-p"
      pin.cargoCrate
    ];

    # Dest cargo-setup-hook sets AWS_LC_SYS_USE_SYSTEM=1 and
    # ZSTD_SYS_USE_PKG_CONFIG=1 unless dontCargoUseSystemLibs. Dest nix-build
    # unique remaining was zstd-sys 2.1.2+zstd.1.5.7 with no libzstd.pc
    # (PKG_CONFIG_PATH had aws-lc, openssl, zlib). Optional zstd skipped
    # that input. Source-build always takes pkg-config and zstd so
    # libzstd.pc is on PKG_CONFIG_PATH. Function args stay ? null so
    # dest-eval with rustPlatform == null still returns pin.
    # After zstd, dest unique remaining was aws-lc-sys v0.47.0
    # Include directory not found at $out/include. AWS_LC_SYS_SYSTEM_DIR
    # is one prefix (from_prefix: $dir/include plus $dir/lib) and is a
    # hard error. nixpkgs aws-lc splits: $out has libcrypto-awslc,
    # $dev has include/aws-lc/openssl/base.h. OPENSSL_INCLUDE_DIR plus
    # OPENSSL_LIB_DIR is the aws-lc-sys equivalent that finds both.
    # Do not set AWS_LC_SYS_SYSTEM_DIR. Do not set doCheck=false.
    nativeBuildInputs = [
      pkg-config
    ]
    ++ lib.optionals (cmake != null) [ cmake ];
    buildInputs = [
      zstd
    ]
    ++ lib.optionals (aws-lc != null) [ aws-lc ]
    ++ lib.optionals (openssl != null) [ openssl ]
    ++ lib.optionals (zlib != null) [ zlib ];

    cargoTestFlags = [
      "-p"
      pin.cargoCrate
    ];

    env = {
      ZSTD_SYS_USE_PKG_CONFIG = "1";
    }
    // lib.optionalAttrs (aws-lc != null) {
      # Headers under $dev/include/aws-lc. Libs under $out/lib. Not SYSTEM_DIR=$out.
      OPENSSL_INCLUDE_DIR = "${lib.getDev aws-lc}/include/aws-lc";
      OPENSSL_LIB_DIR = "${lib.getLib aws-lc}/lib";
    };

    doCheck = true;

    passthru.pin = pin;

    meta = {
      description = "Stalwart Keep coordination server for Stalwart cluster HA";
      homepage = pin.surmountUrl;
      changelog = "${pin.url}/releases/tag/${pin.rev}";
      license = lib.licenses.agpl3Only;
      mainProgram = pin.binary;
      platforms = [
        "x86_64-linux"
        "aarch64-linux"
      ];
    };
  }
