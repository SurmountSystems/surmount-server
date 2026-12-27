# Re-call the locked Splora flake and point its crane toolchain at
# nix/rust-toolchain.nix. Heartwood spec 7.5: rustc is official dist
# 1.101.0 wrapRustcWith. wrapRustcWith stays the nixpkgs-rust function.
# rustc-unwrapped is official-dist-rustc-1.101.0.nix. wrap.name is
# rustc-wrapper-1.101.0. Not nixpkgs-rust rustc. Do not unify those
# inputs.
#
# Dummy evals (tests/splora-toolchain.nix) pass a package set without
# wrapRustcWith. Those evals keep the dummy rustc. Real pkgsRust must
# supply wrapRustcWith.
#
# The locked flake assigns rustToolchain from pkgs.rust-bin and then
# calls override. This file rewrites that assignment to pkgs.surmountRust
# before the flake is imported.
#
# The rewritten flake.nix must sit beside the rest of the Splora tree so
# relative paths in that flake still resolve. The copy is a local
# fixed-output-free derivation. Evaluating splora or splora-liquid
# imports it. Evaluating retarget or toolchain does not.
{
  lib,
  sploraInput,
  system,
  pkgsRust,
}:
let
  wrapFn = pkgsRust.wrapRustcWith or null;
  canWrap = builtins.isFunction wrapFn;

  rustc-unwrapped =
    if !canWrap then
      null
    else if system != "x86_64-linux" then
      throw "nix/splora-toolchain.nix: official dist rustc 1.101.0 is x86_64-linux only (got ${system})"
    else
      pkgsRust.callPackage ./official-dist-rustc-1.101.0.nix { };

  sploraRustc =
    if !canWrap then
      pkgsRust.rustc
    else
      let
        wrap = wrapFn { inherit rustc-unwrapped; };
      in
      if wrap.version != "1.101.0" then
        throw ("nix/splora-toolchain.nix: wrap.version is not 1.101.0: " + wrap.version)
      else if wrap.name != "rustc-wrapper-1.101.0" then
        throw ("nix/splora-toolchain.nix: wrap.name is not rustc-wrapper-1.101.0: " + wrap.name)
      else
        wrap;

  sploraCargo =
    if !canWrap then
      pkgsRust.cargo
    else
      pkgsRust.callPackage ./official-dist-cargo-1.101.0.nix { };

  pkgsForToolchain =
    if !canWrap then
      pkgsRust
    else
      pkgsRust
      // {
        rustc = sploraRustc;
        clippy = pkgsRust.callPackage ./official-dist-clippy-1.101.0.nix { };
        rustfmt = pkgsRust.callPackage ./official-dist-rustfmt-1.101.0.nix { };
      };

  marker = "rustToolchain = pkgs.rust-bin";

  indexOfSemi =
    text:
    let
      len = builtins.stringLength text;
      go =
        i: depth:
        if i >= len then
          throw "nix/splora-toolchain.nix: rustToolchain assignment did not end"
        else
          let
            c = builtins.substring i 1 text;
          in
          if c == "{" then
            go (i + 1) (depth + 1)
          else if c == "}" then
            if depth == 0 then
              throw "nix/splora-toolchain.nix: rustToolchain assignment closed a brace it did not open"
            else
              go (i + 1) (depth - 1)
          else if c == ";" && depth == 0 then
            i
          else
            go (i + 1) depth;
    in
    go 0 0;

  retarget =
    text:
    let
      parts = lib.splitString marker text;
      count = builtins.length parts;
    in
    if count != 2 then
      throw "nix/splora-toolchain.nix: expected one rustToolchain assignment from pkgs.rust-bin, found ${toString (count - 1)}"
    else
      let
        prefix = builtins.elemAt parts 0;
        suffix = builtins.elemAt parts 1;
        end = indexOfSemi suffix;
        rest = builtins.substring (end + 1) (builtins.stringLength suffix - end - 1) suffix;
        patched = prefix + "rustToolchain = pkgs.surmountRust;" + rest;
      in
      if lib.hasInfix marker patched then
        throw "nix/splora-toolchain.nix: retarget left a pkgs.rust-bin toolchain assignment"
      else if !(lib.hasInfix "pkgs.surmountRust" patched) then
        throw "nix/splora-toolchain.nix: retarget did not point rustToolchain at pkgs.surmountRust"
      else
        patched;

  toolchain = import ./rust-toolchain.nix { pkgs = pkgsForToolchain; };

  # Operator 2026-12-07 pin 3081120 GitHub locks are crates.io with
  # caret pins. Overlay cargoPatches, overlay lock copies, and
  # injectGenerateLockfile are gone. This rewrite retargets
  # rustToolchain to pkgs.surmountRust (official dist rustc 1.101.0
  # wrapRustcWith, wrap.name rustc-wrapper-1.101.0).
  patchedText = retarget (builtins.readFile (sploraInput + "/flake.nix"));

  patchedSrc =
    pkgsRust.runCommand "splora-toolchain-src"
      {
        preferLocalBuild = true;
        allowSubstitutes = false;
        sploraSrc = sploraInput;
        flake = builtins.toFile "splora-flake.nix" patchedText;
      }
      ''
        set -eu
        mkdir -p "$out"
        cp -a "$sploraSrc"/. "$out"/
        chmod -R u+w "$out"
        cp "$flake" "$out/flake.nix"
        cd "$out"
        if ! grep -qF 'cargoExtraArgs = "--offline --locked"' flake.nix; then
          echo "rewritten flake.nix dropped cargoExtraArgs --offline --locked" >&2
          exit 1
        fi
      '';

  flake = import (patchedSrc + "/flake.nix");

  outputs = flake.outputs {
    self = sploraInput;
    nixpkgs = sploraInput.inputs.nixpkgs;
    rust-overlay = {
      overlays.default = _final: prev: {
        surmountRust = toolchain;
        rustc = sploraRustc;
        cargo = sploraCargo;
        rustPlatform = prev.makeRustPlatform {
          rustc = sploraRustc;
          cargo = sploraCargo;
        };
      };
    };
    crane = sploraInput.inputs.crane;
    asset-registry = sploraInput.inputs.asset-registry;
  };

  built = outputs.packages.${system} or (throw "splora flake outputs have no packages.${system}");
in
{
  inherit toolchain retarget;
  splora = built.splora or (throw "splora flake outputs have no packages.${system}.splora");
  splora-liquid =
    built.splora-liquid or (throw "splora flake outputs have no packages.${system}.splora-liquid");
}
