# Surmount Vaultwarden package pins for L2-REG (Heartwood spec 7.6 / T10).
# Fork https://github.com/SurmountSystems/vaultwarden from upstream
# dani-garcia/vaultwarden 1.38.0 (AGPL-3.0-only). L3-fork owns the
# per-host token-signing change (key ID plus published public keys).
# This file does not copy rsa_key between hosts. Host private keys
# never move. L2-REG enrolls pkgs.vaultwarden with dbBackend
# postgresql. Horizon NEVER cargo. This file does not invoke cargo,
# rustc, or a Python interpreter. Do not edit flake.nix from T10.
# This file does not wrap rustc. wrapRustcWith 1.101.0 is the caller
# rustPlatform (L2-REG overlay). Dual-export matches
# nix/packages/stalwart-keep.nix: dest-eval `{ inherit lib; }` returns
# the pin attrset; callPackage with rustPlatform returns
# buildRustPackage.
#
# Local checkout (horizon): /home/hunter/Projects/surmount/forks/vaultwarden
# Dest checkout: /home/nixbuilder/forks/vaultwarden
# src is that path (builtins.pathExists switch). Dest builds without
# GitHub. Prefer fetchgit of the SurmountSystems rev when L2-REG has a
# source hash; this file does not fetch GitHub (402). T2 owns
# PostgreSQL. services.vaultwarden.configurePostgres stays false.
# DATABASE_URL never belongs in this package or in the Nix store.
# Migration is crates/surmount-vaultwarden-migrate (typed, not a generic loader).
#
# Dest-eval: import this file with `{ inherit lib; }` (no rustPlatform)
# returns the pin attrset (no fetch, no cargo, no store copy of the
# fork). callPackage is L2-REG. Dest cargo, if ever run, uses file lock
# /tmp/grok-oss-builder.lock and
# CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t10 never /dev/shm.
# doCheck stays true. Named cargo filter is vaultwarden_ (matches
# vaultwarden_attachment_failover and vaultwarden_token*). Full
# upstream suite needs DATABASE_URL; do not run it. Attachment
# failover HTTP is dest fork cargo, not this dest-eval.
#
# Carbonado host-local credential: wrap sets SURMOUNT_CARBONADO_ROOT to
# /var/lib/vaultwarden/carbonado and SURMOUNT_CARBONADO_MASTER_FILE to
# /var/lib/vaultwarden/carbonado-master. The master hex never belongs in
# git or this file. The Vaultwarden module would later ensure that host
# file exists. Default enable stays false.

{
  lib,
  rustPlatform ? null,
  pkg-config ? null,
  aws-lc ? null,
  zstd ? null,
  libpq ? null,
  stdenv ? null,
  makeWrapper ? null,
  cmake ? null,
  dbBackend ? "postgresql",
}:

let
  localFork = "/home/hunter/Projects/surmount/forks/vaultwarden";
  destFork = "/home/nixbuilder/forks/vaultwarden";
  srcPath = if builtins.pathExists localFork then localFork else destFork;
  # Quoted `git -C localFork rev-parse HEAD` (horizon). That SHA is the
  # committed upstream pin; uncommitted Surmount patches stay in the
  # path src (Never git commit).
  pinRev = "7a10c27a9591567906f90071b7bf0f6370a3a64f";
  # cargoLock git dep openidconnect-4.1.0 at
  # 9edc936b331641cf3e4841bd192c9268ad70e004. Honest horizon
  # `nix flake prefetch github:ramosbugs/openidconnect-rs/<rev>` hash.
  openidconnectOutputHash = "sha256-U8eKNIRVU2SuMuU0u9VBDsrVWvmLS/kswb0yBDkOlGs=";

  pin = {
    pname = "vaultwarden";
    version = "1.38.0+surmount";
    rustcVersion = "1.101.0";
    wrapRustcWith = "1.101.0";
    dbBackend = "postgresql";
    features = [ "postgresql" ];
    bins = [ "vaultwarden" ];
    pythonInterpreter = false;
    doCheck = true;
    rev = pinRev;
    src = srcPath;
    cargoLock = "${srcPath}/Cargo.lock";
    cargoTestFilter = "vaultwarden_";
    vaultwarden = {
      owner = "SurmountSystems";
      repo = "vaultwarden";
      url = "https://github.com/SurmountSystems/vaultwarden";
      rev = pinRev;
      ref = "main";
      version = "1.38.0+surmount";
      tag = "1.38.0";
      license = "AGPL-3.0-only";
      upstreamOwner = "dani-garcia";
      upstreamRepo = "vaultwarden";
      upstreamUrl = "https://github.com/dani-garcia/vaultwarden";
      upstreamTag = "1.38.0";
      inherit localFork destFork;
      tokenSigning = {
        perHostPrivateKeys = true;
        neverCopyRsaKeyBetweenHosts = true;
        envPrivateKey = "RSA_KEY_FILENAME";
        envKeyId = "SURMOUNT_TOKEN_KEY_ID";
        publicKeysEtc = "surmount/vaultwarden-token-public-keys.json";
      };
    };
    carbonadoHostLocal = {
      root = "/var/lib/vaultwarden/carbonado";
      masterFile = "/var/lib/vaultwarden/carbonado-master";
      envRoot = "SURMOUNT_CARBONADO_ROOT";
      envMaster = "SURMOUNT_CARBONADO_MASTER";
      envMasterFile = "SURMOUNT_CARBONADO_MASTER_FILE";
    };
    note = ''
      L2-REG enrolls this file as pkgs.vaultwarden from
      nix/packages/vaultwarden.nix with dbBackend postgresql and
      wrapRustcWith 1.101.0. src is path ${srcPath} (horizon localFork
      or dest destFork). GitHub rev ${pinRev} is the pin; do not fetch
      it from this file. Default Vaultwarden stays disabled. Enabled
      requires PostgreSQL. Do not copy rsa_key between hosts. doCheck
      is true. cargo test filter is vaultwarden_. wrapProgram sets
      SURMOUNT_CARBONADO_ROOT and SURMOUNT_CARBONADO_MASTER_FILE to
      host-local paths. The master hex stays off git.
    '';
    meta = {
      description = "Surmount Vaultwarden 1.38.0 (PostgreSQL, per-host token keys)";
      homepage = "https://github.com/SurmountSystems/vaultwarden";
      license = lib.licenses.agpl3Only;
    };
  };
in
if rustPlatform == null then
  pin
else
  let
    src =
      if builtins.pathExists srcPath then
        lib.cleanSourceWith {
          src = /. + srcPath;
          name = "vaultwarden-src";
          filter =
            path: type:
            (lib.cleanSourceFilter path type) && (baseNameOf path != "target");
        }
      else
        throw "vaultwarden: src path ${srcPath} is missing; dest needs ${destFork} (path src, no GitHub fetch)";
  in
  assert lib.assertMsg (
    dbBackend == "postgresql"
  ) "surmount vaultwarden package is postgresql-only; sqlite and mysql stay refuse-after-cutover";
  rustPlatform.buildRustPackage {
    pname = pin.pname;
    version = pin.version;

    inherit src;

    cargoLock = {
      lockFile = src + "/Cargo.lock";
      outputHashes = {
        "openidconnect-4.1.0" = openidconnectOutputHash;
      };
    };

    nativeBuildInputs =
      (lib.optional (pkg-config != null) pkg-config)
      ++ (lib.optional (makeWrapper != null) makeWrapper)
      ++ (lib.optional (cmake != null) cmake);

    buildInputs =
      (lib.optional (aws-lc != null) aws-lc)
      ++ (lib.optional (zstd != null) zstd)
      ++ (lib.optional (libpq != null) libpq);

    buildFeatures = [ dbBackend ];
    checkFeatures = [ dbBackend ];

    # cargo test --features postgresql vaultwarden_
    # Named Surmount tests: vaultwarden_attachment_failover and
    # vaultwarden_token*. Full upstream suite needs DATABASE_URL.
    doCheck = true;
    cargoTestFlags = [ pin.cargoTestFilter ];

    env.VW_VERSION = pin.version;

    # Host-local Carbonado root and master-file path only. Never wrap a
    # master hex. --set-default lets the module or Command.env override.
    postInstall = lib.optionalString (makeWrapper != null) ''
      wrapProgram $out/bin/vaultwarden \
        --set-default SURMOUNT_CARBONADO_ROOT /var/lib/vaultwarden/carbonado \
        --set-default SURMOUNT_CARBONADO_MASTER_FILE /var/lib/vaultwarden/carbonado-master
    '';

    passthru = {
      inherit pin;
      rustcVersion = pin.rustcVersion;
      wrapRustcWith = pin.wrapRustcWith;
      webvault = stdenv.mkDerivation {
        pname = "vaultwarden-webvault-stub";
        inherit (pin) version;
        dontUnpack = true;
        installPhase = ''
          runHook preInstall
          mkdir -p $out/share/vaultwarden/vault
          : > $out/share/vaultwarden/vault/.keep
          runHook postInstall
        '';
        meta = {
          description = "Stub web vault dir so stock module eval does not need a Node build";
          homepage = pin.meta.homepage;
          license = lib.licenses.agpl3Only;
        };
      };
    };

    meta = pin.meta // {
      mainProgram = "vaultwarden";
      platforms = [
        "x86_64-linux"
        "aarch64-linux"
      ];
    };
  }
