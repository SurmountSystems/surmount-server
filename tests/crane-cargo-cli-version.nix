# Contract: crane crate-build cargo is official dist 1.101.0.
# File-read only. Does not instantiate the toolchain and does not
# execute cargo. Does not overlay cargo = pkgsRust.cargo in
# nix/crane-rust.nix.
#
# After Hunter signs (not this agent), executing the joined toolchain
# `cargo --version` must start with `cargo 1.101.0 (`. Do not run that
# execute check from this file.
#
#   nix --option builders '' --option max-jobs 0 eval --raw --file tests/crane-cargo-cli-version.nix
#
# Instantiate only. Do not nix build. Do not just deploy.
let
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
  pin = builtins.readFile ../nix/official-dist-cargo-1.101.0.nix;
  toolchain = builtins.readFile ../nix/rust-toolchain.nix;
  crane = builtins.readFile ../nix/crane-rust.nix;
in
if
  !hasInfix "https://static.rust-lang.org/dist/2026-12-24/cargo-1.101.0-x86_64-unknown-linux-gnu.tar.xz" pin
then
  throw "official-dist cargo pin must contain the 2026-12-24 xz_url"
else if !hasInfix "sha256-PjRdJ3NtP9hNoSX22QI8STvOqjqKbVAHyzmIoo+8og4=" pin then
  throw "official-dist cargo pin must contain the dest-converted manifest xz_hash as Nix SRI"
else if !hasInfix "patchelf --set-interpreter" pin then
  throw "official-dist cargo pin must patchelf --set-interpreter"
else if hasInfix "autoPatchelfHook" pin then
  throw "official-dist cargo pin must not use autoPatchelfHook"
else if !hasInfix "stdenvNoCC" pin then
  throw "official-dist cargo pin must use stdenvNoCC"
else if !hasInfix "dontBuild = true" pin then
  throw "official-dist cargo pin must set dontBuild = true"
else if hasInfix "$NIX_CC" pin then
  throw "official-dist cargo pin must not use NIX_CC (stdenvNoCC leaves it empty)"
else if !hasInfix "stdenv.cc.bintools.dynamicLinker" pin then
  throw "official-dist cargo pin must interpolate stdenv.cc.bintools.dynamicLinker"
else if !hasInfix "callPackage ./official-dist-cargo-1.101.0.nix" toolchain then
  throw "nix/rust-toolchain.nix must join official-dist-cargo-1.101.0.nix"
else if !hasInfix "pkgs.rustc" toolchain then
  throw "nix/rust-toolchain.nix must keep rustc from the caller"
else if hasInfix "cargo = pkgsRust.cargo" crane then
  throw "nix/crane-rust.nix must not overlay nixpkgs-rust cargo"
else if !hasInfix "auditable ? false" pin then
  throw "official-dist cargo pin must accept auditable so cargo-auditable can override"
else if !hasInfix "cargo-auditable-cargo-wrapper" pin then
  throw "official-dist cargo pin must wrap with cargo-auditable-cargo-wrapper when auditable=true"
else
  "crane-cargo-cli-version-ok"
