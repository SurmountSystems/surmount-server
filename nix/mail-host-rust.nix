# wrapRustcWith and non-compiler attrs from nixpkgs-rust 90fcc98f.
# Same github rev as flake input nixpkgs-rust. Do not pass the mail-host
# channel. Compilers are official dist 1.101.0 via wrapRustcWith in
# nix/horizon-rust-1.101.0-overlay.nix. This file stays unoverlaid so
# that overlay can import it without recursion.
# Unoverlaid cargo-auditable on this rev uses rustc 1.100.1. Overlays
# rebuild cargo-auditable with wrapRustcWith 1.101.0 from this set's
# makeRustPlatform / callPackage. Do not overlay this import.
# Mail-vps overlay compilers must callPackage from this set so wrap
# .drv identity matches dest-eval pin (mail-host-rust plus that overlay).
# 1_100.nix on this rev sets rustcVersion = "1.100.1" and
# bootstrapVersion = "1.100.1". Unoverlaid pkgs.rustc.version is 1.100.1.
# Small default rust is 1.99.1. Small rust_1_100 is 1.100.0. Neither is
# the live compiler. Do not unify onto f56b7191.
#
# Hydra cache.nixos.org narinfo (quoted Stream C, 2026-12-14):
# rustc-unwrapped mpcsl3zr 200; rustc wrapper ywxxzd1 200;
# cargo 4w7i8bjh 404. Official-dist cargo 1.101.0 is the live cargo.
# This file is not horizon-substitutable-cargo.nix and is not
# crane-rust.nix.
#
# Call as: import ./mail-host-rust.nix { system = prev.stdenv.hostPlatform.system; }
{ system }:
import (builtins.fetchTree {
  type = "github";
  owner = "NixOS";
  repo = "nixpkgs";
  rev = "90fcc98f209dfeaaa598e945beb07f767fb5a383";
  narHash = "sha256-GX20KCOqG+ND/9/2bdv8V1WHUKvD4FX9knImQbZkUWE=";
}) { inherit system; }
