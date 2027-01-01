# Crane source-build of Surmount Heartwood (mTLS 1.3, ALPN SURMOUNT-RAD/2).
# Caller craneLib is crane.mkLib of nix/crane-rust.nix (official dist
# rustc 1.101.0 wrapRustcWith) plus overrideToolchain from
# nix/rust-toolchain.nix. wrapRustcWith 1.101.0 is that real wrap, not
# a string field.
#
# SRC is the working-tree mTLS fork. NEVER fetch GitHub rev
# 41f44db0fa45ca9971a649fa7c99ed15a4794e51 (that HEAD is still Noise XK).
# Horizon: /home/hunter/Projects/surmount/forks/heartwood
# Dest: /home/nixbuilder/forks/heartwood
# Cargo.lock lives in the fork. Feature tor. Horizon NEVER cargo.
#
# Call as: pkgs.callPackage ./heartwood.nix { inherit craneLib pkgsRust; }
# L2-REG enrolls pkgs.surmount-heartwood. Do not edit flake.nix from T3.
#
# T4 storage is not done. Constructor:
# radicle::surmount_store::open_from_profile() (T4 owns that path).

{
  lib,
  pkgs,
  pkgsRust ? pkgs,
  craneLib,
  cmake,
  pkg-config,
  git,
}:
let
  rustToolchain = import ../rust-toolchain.nix { pkgs = pkgsRust; };
  craneLib' = craneLib.overrideToolchain rustToolchain;

  destFork = /home/nixbuilder/forks/heartwood;
  localFork = /home/hunter/Projects/surmount/forks/heartwood;
  heartwoodSrc =
    if builtins.pathExists destFork then
      destFork
    else if builtins.pathExists localFork then
      localFork
    else
      throw "surmount-heartwood: working-tree mTLS fork is missing. Do not fetch Noise XK pin 41f44db0fa45ca9971a649fa7c99ed15a4794e51.";

  src = lib.cleanSourceWith {
    src = heartwoodSrc;
    filter =
      path: type:
      let
        name = baseNameOf path;
      in
      name != ".git"
      && name != "target"
      && name != "macos-sdk-11.3.tar.xz"
      && !(lib.hasInfix "/macos-sdk" path)
      && (
        (craneLib'.filterCargoSources path type)
        || lib.hasSuffix ".sql" path
        || lib.hasSuffix ".diff" path
        || lib.hasSuffix ".md" path
        || lib.hasSuffix ".json" path
        || lib.hasSuffix ".txt" path
        || lib.hasSuffix ".adoc" path
        || lib.hasInfix "/radicle-surf/" path
        || lib.hasInfix "/testdata/" path
      );
  };

  pins = {
    rustcVersion = "1.101.0";
    wrapRustcWith = "1.101.0";
    features = [ "tor" ];
    bins = [
      "radicle-node"
      "rad"
      "git-remote-rad"
    ];
    heartwood = {
      owner = "SurmountSystems";
      repo = "heartwood";
      url = "https://github.com/SurmountSystems/heartwood";
      # Forbidden src. That rev is Noise XK. Working-tree mTLS is src.
      forbiddenRev = "41f44db0fa45ca9971a649fa7c99ed15a4794e51";
      rev = null;
      ref = null;
      version = "1.11.0+surmount";
      tag = null;
      localFork = "/home/hunter/Projects/surmount/forks/heartwood";
      destFork = "/home/nixbuilder/forks/heartwood";
    };
    transport = {
      tls = "1.3";
      alpn = "SURMOUNT-RAD/2";
      mutualClientAuth = true;
      rejectLegacyVersion1 = true;
      rejectPlaintext = true;
      rejectDowngrade = true;
      noDirectOutboundFallback = true;
    };
    storage = {
      constructor = "radicle::surmount_store::open_from_profile()";
      owner = "T4";
      done = false;
    };
  };

  commonArgs = {
    inherit src;
    pname = "surmount-heartwood";
    version = "1.11.0+surmount";
    strictDeps = true;
    nativeBuildInputs = [
      cmake
      pkg-config
      git
    ];
    nativeCheckInputs = [ git ];
    buildInputs = [ ];
    # Feature tor is also a radicle-node default. Keep it named.
    cargoExtraArgs = "-p radicle-node -p radicle-cli -p radicle-remote-helper --features radicle-node/tor";
    env.RADICLE_VERSION = "1.11.0+surmount";
  };

  cargoArtifacts = craneLib'.buildDepsOnly commonArgs;
in
craneLib'.buildPackage (
  commonArgs
  // {
    inherit cargoArtifacts;
    doCheck = true;
    # Bound crate-wide radicle-node tests. timeout is a binary; cargoWithProfile
    # is a crane shell function and cannot be exec'd by timeout.
    cargoTestCommand = "${pkgs.coreutils}/bin/timeout -k 15 300 cargo test";
    cargoTestExtraArgs = "-p radicle-node --features radicle-node/tor -- --test-threads=8";
    postInstall = ''
      test -x "$out/bin/radicle-node"
      test -x "$out/bin/rad"
      test -x "$out/bin/git-remote-rad"
    '';
    passthru = {
      inherit pins;
      rustc = pkgsRust.rustc;
      inherit rustToolchain;
      rustcVersion = "1.101.0";
      wrapRustcWith = "1.101.0";
    };
    meta = {
      description = "Surmount Heartwood seed (mTLS 1.3, ALPN SURMOUNT-RAD/2, Tor SOCKS proxy)";
      homepage = "https://github.com/SurmountSystems/heartwood";
      mainProgram = "radicle-node";
      license = lib.licenses.mit;
    };
  }
)
