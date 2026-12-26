# Dest-contract: cargo-llvm-cov check overlay keeps doCheck true and
# skips only issue520 and real1 (fixture-only on rustc 1.101.0 / Cargo
# v2). Overlay must set LLVM_COV and LLVM_PROFDATA to LLVM 23 / rustc
# 1.101.0 llvm-tools (not LLVM 21). Text-only. Read overlay, overlays.nix,
# surmount-2 host, and the rust pin with builtins.readFile. Do not
# instantiate the drv. Do not flake eval. Dest dest-eval is dest-client 0.
# Horizon Nix is builders empty and max-jobs 0.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/cargo-llvm-cov-check-overlay.nix
#
# Success string: cargo-llvm-cov-check-overlay-ok
let
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
  overlayText = builtins.readFile ../nix/cargo-llvm-cov-check-overlay.nix;
  overlaysNixText = builtins.readFile ../nix/overlays.nix;
  hostText = builtins.readFile ../hosts/surmount-2/configuration.nix;
  rustPinText = builtins.readFile ../nix/mail-host-rust.nix;
  hasLlvm23Tools =
    hasInfix "1.101.0" overlayText
    && (
      hasInfix "llvm-tools" overlayText
      || hasInfix "llvmPackages_23" overlayText
      || hasInfix "llvm-23" overlayText
    );
in
if !hasInfix "doCheck = true" overlayText then
  throw "cargo-llvm-cov overlay must set doCheck = true"
else if hasInfix "doCheck = false" overlayText then
  throw "cargo-llvm-cov overlay must not set doCheck = false"
else if hasInfix "dontCheck" overlayText then
  throw "cargo-llvm-cov overlay must not skip the whole suite"
else if !hasInfix "(old.checkFlags or [" overlayText then
  throw "cargo-llvm-cov overlay must keep (old.checkFlags or [])"
else if !hasInfix "--skip=issue520" overlayText then
  throw "cargo-llvm-cov overlay must skip issue520"
else if !hasInfix "--skip=real1" overlayText then
  throw "cargo-llvm-cov overlay must skip real1"
else if !hasInfix "cargo-llvm-cov" hostText then
  throw "hosts/surmount-2/configuration.nix must still list cargo-llvm-cov"
else if !hasInfix "90fcc98f209dfeaaa598e945beb07f767fb5a383" rustPinText then
  throw "nix/mail-host-rust.nix must pin nixpkgs-rust 90fcc98f"
else if !hasInfix "import ./cargo-llvm-cov-check-overlay.nix" overlaysNixText then
  throw "overlays.nix must import cargo-llvm-cov-check-overlay.nix"
else if !hasInfix "LLVM_COV" overlayText then
  throw "cargo-llvm-cov overlay must set LLVM_COV"
else if !hasInfix "LLVM_PROFDATA" overlayText then
  throw "cargo-llvm-cov overlay must set LLVM_PROFDATA"
else if !hasInfix "/bin/llvm-cov" overlayText then
  throw "cargo-llvm-cov overlay LLVM_COV must point at llvm-cov"
else if !hasInfix "/bin/llvm-profdata" overlayText then
  throw "cargo-llvm-cov overlay LLVM_PROFDATA must point at llvm-profdata"
else if hasInfix "llvmPackages_21" overlayText then
  throw "cargo-llvm-cov overlay must not point coverage tools at LLVM 21"
else if hasInfix "llvm-21" overlayText then
  throw "cargo-llvm-cov overlay must not point coverage tools at LLVM 21"
else if !hasLlvm23Tools then
  throw "cargo-llvm-cov overlay must point LLVM_COV and LLVM_PROFDATA at LLVM 23 / rustc 1.101.0 llvm-tools"
else
  "cargo-llvm-cov-check-overlay-ok"
