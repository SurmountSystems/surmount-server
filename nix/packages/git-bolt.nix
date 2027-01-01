# Surmount Git Bolt verifier package. Builds
# crates/surmount-git-bolt-verifier with official dist rustc 1.101.0
# wrapRustcWith. Fork https://github.com/SurmountSystems/git-bolt from
# tag v6.1.0+b3-3enznhvxfgcv3zge9jq2406sm8p9wrs0bkar4pyzad6hxxywatzh
# (peeled commit a0e48ca07e2f36365f30993f47318be90508fc1b). Product
# version v6.1.0. Forbidden base ccc7db559bfaa14c9f854a3fcf67cab2f95d270c
# (6.1.0+dev). Horizon NEVER cargo. L2-REG enrolls
# pkgs.surmount-git-bolt-verifier and pkgs.surmount-git. Do not edit
# flake.nix from T5.
#
# Local checkout (horizon): /home/hunter/Projects/surmount/forks/git-bolt
# Dest checkout: /home/nixbuilder/forks/git-bolt
# The systemd unit and runtime user are surmount-git-bolt. The bin is
# surmount-git-bolt-verifier, not surmount-git-bolt.
# T4 calls /run/surmount-git-bolt/verify.sock and fails closed if the
# verifier is unavailable.
#
# pkgs.surmount-git is pinned nixpkgs Git with
# lib.versionAtLeast git.version "2.54" (git_closure_at_least_2_54).
# If the pinned Git is older, T5 source-builds Git 2.54+ here and T13
# registers it. This file throws on Git 2.53 rather than using it.
# Heartwood, radicle-httpd, the verifier, and backup checks use the
# same Git package. Upstream tools/ is not invoked.
#
# Dest-eval: import with lib + git only returns pin attrs (gitFloor,
# minGitVersion, pin, doCheck). callPackage / pass pkgs returns a real
# rustPlatform.buildRustPackage (doCheck = true) plus those attrs, and
# a real wrapRustcWith of official dist rustc 1.101.0. cargoHash is a
# dest prefetch leftover; doCheck stays true.

{
  lib,
  git ? { version = "0"; },
  craneLib ? null,
  pkgsRust ? null,
  pkgs ? null,
}:
let
  minGitVersion = "2.54";

  gitFloor =
    gitPkg:
    if lib.versionAtLeast (gitPkg.version or "0") minGitVersion then
      gitPkg
    else
      throw "git_closure_at_least_2_54: Git ${gitPkg.version or "missing"} is older than ${minGitVersion}. Source-build Git ${minGitVersion}+ and register it as pkgs.surmount-git.";

  crateSrc = ../../crates/surmount-git-bolt-verifier;

  pin = {
    pname = "surmount-git-bolt-verifier";
    version = "6.1.0+surmount";
    rustcVersion = "1.101.0";
    rustcWrap = "wrapRustcWith rustc 1.101.0 official dist";
    officialDist = true;
    doCheck = true;
    # Dest prefetch leftovers. pin eval does not fetch. doCheck stays
    # true. Resume may paste real hashes; do not set doCheck = false.
    srcHash = "sha256-0INWpi6CAGS1XeRNyKTEZLZDnjWpyjVpPBwmSCTYQzA=";
    crateHash = "sha256-DHw+bIygNcdfbTCBsFv0x1Fv/tesPATyp73kpI9kTTk=";
    owner = "SurmountSystems";
    repo = "git-bolt";
    url = "https://github.com/SurmountSystems/git-bolt";
    rev = "a0e48ca07e2f36365f30993f47318be90508fc1b";
    crateName = "git-bolt";
    cratePath = "crates/surmount-git-bolt-verifier";
  };

  gitBolt = {
    inherit (pin)
      owner
      repo
      url
      rev
      crateName
      ;
    ref = null;
    version = "6.1.0+b3-0sw1zek7hkaekwrbybmd0cvm8nggrhe80b2zr7ydnhdmsw64njbh";
    productVersion = "v6.1.0";
    tag = "v6.1.0+b3-3enznhvxfgcv3zge9jq2406sm8p9wrs0bkar4pyzad6hxxywatzh";
    annotatedTag = "b76a49838fa9c507eab2104b5e0753c5197225b7";
    forbiddenBase = "ccc7db559bfaa14c9f854a3fcf67cab2f95d270c";
    license = "MIT OR Apache-2.0";
    localFork = "/home/hunter/Projects/surmount/forks/git-bolt";
    destFork = "/home/nixbuilder/forks/git-bolt";
  };

  hostPkgs = if pkgsRust != null then pkgsRust else pkgs;

  rustc-unwrapped =
    if hostPkgs == null then
      null
    else
      hostPkgs.callPackage ../official-dist-rustc-1.101.0.nix { };

  # Real wrap, not a string field. Derivation name rustc-wrapper-1.101.0.
  rustcWrapped =
    if hostPkgs == null || rustc-unwrapped == null then
      null
    else
      hostPkgs.wrapRustcWith { inherit rustc-unwrapped; };

  cargo101 =
    if hostPkgs == null then
      null
    else
      hostPkgs.callPackage ../official-dist-cargo-1.101.0.nix { };

  gitBoltSrc =
    if hostPkgs == null then
      null
    else
      hostPkgs.fetchFromGitHub {
        inherit (pin) owner repo rev;
        hash = pin.srcHash;
      };

  # Vendor FOD sees original src, not postPatch. Copy git-bolt into src
  # so dest Nix sandbox can follow the path dep.
  crateSrcForCargo =
    if hostPkgs == null || gitBoltSrc == null then
      null
    else
      hostPkgs.runCommand "surmount-git-bolt-verifier-src" { } ''
        mkdir -p "$out"
        cp -a ${lib.cleanSource crateSrc}/. "$out/"
        chmod -R u+w "$out"
        cp -a ${gitBoltSrc} "$out/git-bolt-src"
        substituteInPlace "$out/Cargo.toml" \
          --replace-fail 'path = "/home/nixbuilder/forks/git-bolt"' \
          'path = "./git-bolt-src"'
      '';

  buildFn =
    if hostPkgs == null || rustcWrapped == null || cargo101 == null then
      null
    else
      hostPkgs.rustPlatform.buildRustPackage.override {
        rustc = rustcWrapped;
        cargo = cargo101;
      };

  package =
    if buildFn == null || crateSrcForCargo == null then
      null
    else
      buildFn {
        pname = pin.pname;
        version = pin.version;
        src = crateSrcForCargo;
        cargoHash = pin.crateHash;
        strictDeps = true;
        doCheck = true;
        nativeBuildInputs = [
          rustcWrapped
          cargo101
        ];
        nativeCheckInputs = [ (gitFloor git) ];
        # cargoTestFlags is the cargo test selector. checkFlags is
        # passed after -- to the test binary, which filtered all
        # named tests (running 0 tests / 12 filtered out).
        cargoTestFlags = [
          "--test"
          "named"
        ];
        postPatch = ''
          if grep -F 'path = "/home/nixbuilder/forks/git-bolt"' Cargo.toml >/dev/null; then
            substituteInPlace Cargo.toml \
              --replace-fail 'path = "/home/nixbuilder/forks/git-bolt"' \
              'path = "${gitBoltSrc}"'
          fi
        '';
        passthru = {
          inherit pin gitFloor minGitVersion gitBolt;
          wrapRustcWith = rustcWrapped;
          rustcWrap = rustcWrapped;
          officialDist = rustc-unwrapped;
          srcHash = pin.srcHash;
          crateHash = pin.crateHash;
          doCheck = true;
        };
        meta = {
          description = "Surmount Git Bolt v6.1.0 verifier (Unix socket, fail closed, rustc ${rustcWrapped.name})";
          homepage = pin.url;
          mainProgram = "surmount-git-bolt-verifier";
          license = with lib.licenses; [
            mit
            asl20
          ];
          platforms = lib.platforms.linux;
        };
      };

  attrs = {
    pname = pin.pname;
    version = pin.version;
    rustcVersion = pin.rustcVersion;
    wrapRustcWith = if rustcWrapped != null then rustcWrapped else pin.rustcWrap;
    rustcWrap = if rustcWrapped != null then rustcWrapped else pin.rustcWrap;
    officialDist = if rustc-unwrapped != null then rustc-unwrapped else pin.officialDist;
    srcHash = pin.srcHash;
    crateHash = pin.crateHash;
    doCheck = true;
    bins = [ "surmount-git-bolt-verifier" ];
    inherit
      gitFloor
      minGitVersion
      craneLib
      pkgsRust
      pin
      gitBolt
      package
      ;
    surmount-git = gitFloor git;
    git = {
      minVersion = minGitVersion;
      consumers = [
        "heartwood"
        "radicle-httpd"
        "surmount-git-bolt-verifier"
        "backup"
      ];
      sourceBuildIfOlder = true;
    };
    sockets = {
      verify = "/run/surmount-git-bolt/verify.sock";
      read = "/run/surmount-git-bolt/read.sock";
    };
    failClosed = true;
    note = ''
      L2-REG enrolls this file as pkgs.surmount-git-bolt-verifier from
      nix/packages/git-bolt.nix and pkgs.surmount-git from gitFloor.
      Prefer the GitHub peeled commit. A local fork path is a build
      source. Do not enroll a crate named surmount-git-bolt.
    '';
    meta = {
      description = "Surmount Git Bolt v6.1.0 verifier (Unix socket, fail closed)";
      homepage = "https://github.com/SurmountSystems/git-bolt";
      license = with lib.licenses; [
        mit
        asl20
      ];
    };
  };
in
if package != null then
  package // attrs
else
  attrs
