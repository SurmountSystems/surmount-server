# Inner Nix client for surmount-deploy-host: nixpkgs nixVersions.nix_2_36
# (upstream Nix 2.36.0, not Determinate Nix), substituted from
# cache.nixos.org with its full runtime closure.
#
# 2026-12-12: the old derivation copied bin/nix out of the upstream
# tarball's embedded store. That output registered zero references, so
# its interpreter (/nix/store/r3hvhzl5...-glibc-2.44-57) was never in the
# closure and the wrapped `nix` could not exec on horizon ("cannot
# execute: required file not found"). A real nixpkgs package keeps the
# references, so the binary runs wherever the closure is copied.
#
# Do not apply glibc-2.44-overlay.nix. Host nixpkgs glibc is already 2.44.
#
# pkgs is mkPkgsBare (host channel plus nix/horizon-rust-1.100.1-overlay.nix).
# A plain import nixpkgs built the nix-2.36.0 manual and functional tests
# (mdbook, git, mercurial, maturin, ast-serialize) with host-channel rust
# 1.99.1. With the overlay those builders take rust 1.100.1, so
# nix-2.36.0 is a local build, not a cache.nixos.org substitute.
#
# Call as: import ./deploy-host-nix.nix { pkgs = mkPkgsBare system; }
{ pkgs }:
let
  nix = pkgs.nixVersions.nix_2_36;
  isDeterminate =
    builtins.match ".*[Dd]eterminate.*" (nix.name or "") != null
    || builtins.match ".*[Dd]eterminate.*" ((nix.meta or { }).description or "") != null;
in
assert
  nix.version == "2.36.0"
  || throw "deploy-host-nix: nixVersions.nix_2_36 is ${nix.version}, want 2.36.0";
assert !isDeterminate || throw "deploy-host-nix: Determinate Nix is not the inner client";
nix
