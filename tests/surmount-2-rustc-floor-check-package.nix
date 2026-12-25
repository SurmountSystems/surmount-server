# Dest-eval: surmount-2 systemPackages include pname
# surmount-rustc-floor-check whose passthru.rustc version is 1.100.1.
# --file against the dest working tree. Not git+file of HEAD (unsigned
# flake.nix edits are invisible to git+file of HEAD). Not a path: flake
# of this checkout. Does not instantiate
# nixosConfigurations.surmount-2.config.system.build.toplevel.
#
#   nix --option builders '' --option max-jobs 0 eval --raw --file tests/surmount-2-rustc-floor-check-package.nix
#
# Throws until evaluated systemPackages contain that pname with rustc
# 1.100.1. Source identity: the crane package uses pkgsRust.rustc /
# nix/rust-toolchain.nix, and does not pin 1.98.1 or
# fromRustupToolchainFile.
let
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;

  lock = builtins.fromJSON (builtins.readFile ../flake.lock);
  fetchLocked =
    inputName:
    let
      n = lock.nodes.${lock.nodes.root.inputs.${inputName}}.locked;
    in
    builtins.fetchTree {
      type = n.type;
      owner = n.owner;
      repo = n.repo;
      rev = n.rev;
      narHash = n.narHash;
    };

  nixpkgsSrc = fetchLocked "nixpkgs";
  nixpkgsRustSrc = fetchLocked "nixpkgs-rust";
  system = "x86_64-linux";
  pkgs = import nixpkgsSrc {
    inherit system;
    config = { };
    overlays = [ ];
  };
  pkgsRust = import nixpkgsRustSrc {
    inherit system;
    config = { };
    overlays = [ ];
  };
  inherit (pkgs) lib;
  evalConfig = import (nixpkgsSrc + "/nixos/lib/eval-config.nix");

  pkgPath = ../nix/packages/surmount-rustc-floor-check.nix;
  modulePath = ../modules/surmount-2-rustc-floor-check.nix;
  pkgExists = builtins.pathExists pkgPath;
  moduleExists = builtins.pathExists modulePath;

  toolchainText = builtins.readFile ../nix/rust-toolchain.nix;
  modulesListText = builtins.readFile ../nix/surmount-2-nixos-modules.nix;
  flakeText = builtins.readFile ../flake.nix;
  mailModulesText = builtins.readFile ../modules/default.nix;
  pkgText = if pkgExists then builtins.readFile pkgPath else "";
  moduleText = if moduleExists then builtins.readFile modulePath else "";

  floorPkg = pkgs.stdenv.mkDerivation {
    pname = "surmount-rustc-floor-check";
    version = "0.1.0";
    dontUnpack = true;
    dontConfigure = true;
    dontBuild = true;
    installPhase = "mkdir -p $out/bin";
    passthru = {
      rustc = pkgsRust.rustc;
    };
  };

  evalNixos = evalConfig {
    inherit system pkgs;
    modules = [
      {
        nixpkgs.overlays = [
          (_final: _prev: {
            surmount-rustc-floor-check = floorPkg;
          })
        ];
        system.stateVersion = "26.05";
        networking.hostName = "surmount-2-rustc-floor-check-package-eval";
        fileSystems."/" = {
          device = "nodev";
          fsType = "ext4";
        };
        boot.loader.grub.enable = false;
      }
    ]
    ++ lib.optional moduleExists modulePath;
  };

  named = builtins.filter (
    p: (p.pname or "") == "surmount-rustc-floor-check"
  ) evalNixos.config.environment.systemPackages;
  hit = if named == [ ] then null else builtins.head named;
  rustcVersion = if hit == null then "" else (hit.rustc.version or "");
in
if !hasInfix "official-dist-cargo-1.101.0.nix" toolchainText then
  throw "nix/rust-toolchain.nix must use official-dist cargo 1.101.0"
else if !hasInfix "rustc = pkgs.rustc" toolchainText then
  throw "nix/rust-toolchain.nix must take rustc from pkgs (pkgsRust wrapRustcWith 1.101.0)"
else if hasInfix "1.98.1" toolchainText then
  throw "nix/rust-toolchain.nix must not pin rustc 1.98.1"
else if hasInfix "fromRustupToolchainFile" toolchainText then
  throw "nix/rust-toolchain.nix must not use rust-overlay fromRustupToolchainFile"
else if pkgsRust.rustc.version != "1.100.1" then
  throw "nixpkgs-rust rustc.version must be 1.100.1, got ${pkgsRust.rustc.version}"
else if hit == null then
  throw "evaluated systemPackages missing pname surmount-rustc-floor-check whose passthru.rustc.version is 1.100.1"
else if rustcVersion != "1.100.1" then
  throw "evaluated surmount-rustc-floor-check passthru.rustc.version must be 1.100.1, got ${rustcVersion}"
else if !pkgExists then
  throw "nix/packages/surmount-rustc-floor-check.nix is missing"
else if !hasInfix "import ../rust-toolchain.nix" pkgText then
  throw "surmount-rustc-floor-check.nix must import nix/rust-toolchain.nix"
else if !hasInfix "craneLib.overrideToolchain" pkgText then
  throw "surmount-rustc-floor-check.nix must overrideToolchain with rust-toolchain.nix"
else if !hasInfix "rustc = pkgsRust.rustc" pkgText then
  throw "surmount-rustc-floor-check.nix must set passthru.rustc = pkgsRust.rustc"
else if !hasInfix ''cargoExtraArgs = "-p surmount-rustc-floor-check"'' pkgText then
  throw "surmount-rustc-floor-check.nix must set cargoExtraArgs = \"-p surmount-rustc-floor-check\""
else if !hasInfix ''mainProgram = "surmount-rustc-floor-check"'' pkgText then
  throw "surmount-rustc-floor-check.nix must set mainProgram = \"surmount-rustc-floor-check\""
else if hasInfix "fromRustupToolchainFile" pkgText then
  throw "surmount-rustc-floor-check.nix must not use rust-overlay fromRustupToolchainFile"
else if hasInfix "1.98.1" pkgText then
  throw "surmount-rustc-floor-check.nix must not pin rustc 1.98.1"
else if !moduleExists then
  throw "modules/surmount-2-rustc-floor-check.nix is missing"
else if !hasInfix "pkgs.surmount-rustc-floor-check" moduleText then
  throw "modules/surmount-2-rustc-floor-check.nix must set environment.systemPackages to pkgs.surmount-rustc-floor-check"
else if !hasInfix "../modules/surmount-2-rustc-floor-check.nix" modulesListText then
  throw "nix/surmount-2-nixos-modules.nix must import modules/surmount-2-rustc-floor-check.nix"
else if hasInfix "surmount-2-rustc-floor-check.nix" mailModulesText then
  throw "modules/default.nix (mail-vps) must not import the surmount-2-only floor-check module"
else if
  !hasInfix "surmount-rustc-floor-check = self.packages.\${system}.surmount-rustc-floor-check" flakeText
then
  throw "flake.nix surmountOverlay must map surmount-rustc-floor-check to self.packages.\${system}.surmount-rustc-floor-check"
else if !hasInfix "callPackage ./nix/packages/surmount-rustc-floor-check.nix" flakeText then
  throw "flake.nix packages must callPackage nix/packages/surmount-rustc-floor-check.nix"
else if !hasInfix "import ./tests/surmount-2-rustc-floor-check-package.nix" flakeText then
  throw "flake.nix checks must writeText dest-eval tests/surmount-2-rustc-floor-check-package.nix next to bus-relay-surmount-2"
else
  "surmount-2-rustc-floor-check-package-ok"
