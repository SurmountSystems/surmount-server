# Compilers for the mail-host overlay. Same github rev as flake input
# nixpkgs-rust. 1_100.nix there sets rustcVersion = "1.100.1" and
# bootstrapVersion = "1.100.1". Do not pass the mail-host channel.
# Small default rust is 1.99.1. Small rust_1_100 is 1.100.0. Neither
# meets live rustc 1.100.1. Do not unify onto f56b7191.
#
# Hydra cache.nixos.org narinfo (quoted Stream C, 2026-12-14):
# rustc-unwrapped mpcsl3zr 200; rustc wrapper ywxxzd1 200;
# cargo 4w7i8bjh 404. Mail-host still overlays that cargo so the
# version does not drop to 1.99.1. Horizon wrap cargo is a different
# object (official-dist 1.100.1). This file is not
# horizon-substitutable-cargo.nix and is not crane-rust.nix.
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
