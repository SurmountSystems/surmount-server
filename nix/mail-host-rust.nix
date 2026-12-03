# Compilers for the mail-host overlay. Same github rev as flake input
# nixpkgs-rust. 1_100.nix there sets rustcVersion = "1.100.1" and
# bootstrapVersion = "1.100.1". Do not pass the mail-host channel.
# Live eval of f0a05442b535f5273e2b2252700f7f776a0bccd7 prints 1.99.1.
# Do not retarget this fetchTree onto that rev.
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
