# Dest-contract: cargo-llvm-cov check overlay keeps doCheck true and
# skips only issue520 and real1 (fixture-only on rustc 1.100.1 / Cargo
# v2). Text-only. Read overlay, overlays.nix, surmount-2 host, and the
# rust pin with builtins.readFile. Do not instantiate the drv. Do not
# flake eval. Horizon Nix is builders empty and max-jobs 0.
#
#   nix --option builders '' --option max-jobs 0 eval --raw --file tests/cargo-llvm-cov-check-overlay.nix
#
# Success string: cargo-llvm-cov-check-overlay-ok
let
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
  overlayText = builtins.readFile ../nix/cargo-llvm-cov-check-overlay.nix;
  overlaysNixText = builtins.readFile ../nix/overlays.nix;
  hostText = builtins.readFile ../hosts/surmount-2/configuration.nix;
  rustPinText = builtins.readFile ../nix/mail-host-rust.nix;
in
if !hasInfix "doCheck = true" overlayText then
  throw "cargo-llvm-cov overlay must set doCheck = true"
else if hasInfix "doCheck = false" overlayText then
  throw "cargo-llvm-cov overlay must not set doCheck = false"
else if !hasInfix "old.checkFlags" overlayText then
  throw "cargo-llvm-cov overlay must keep old.checkFlags"
else if !hasInfix "--skip=issue520" overlayText then
  throw "cargo-llvm-cov overlay must skip issue520"
else if !hasInfix "--skip=real1" overlayText then
  throw "cargo-llvm-cov overlay must skip real1"
else if hasInfix "LLVM_COV" overlayText then
  throw "cargo-llvm-cov overlay must not set LLVM_COV"
else if hasInfix "LLVM_PROFDATA" overlayText then
  throw "cargo-llvm-cov overlay must not set LLVM_PROFDATA"
else if !hasInfix "cargo-llvm-cov" hostText then
  throw "hosts/surmount-2/configuration.nix must still list cargo-llvm-cov"
else if !hasInfix "90fcc98f209dfeaaa598e945beb07f767fb5a383" rustPinText then
  throw "nix/mail-host-rust.nix must pin nixpkgs-rust 90fcc98f"
else if !hasInfix "import ./cargo-llvm-cov-check-overlay.nix" overlaysNixText then
  throw "overlays.nix must import cargo-llvm-cov-check-overlay.nix"
else
  "cargo-llvm-cov-check-overlay-ok"
