# Dest-contract: overlay pkgs.btop 1.4.8 with aristocratos/btop
# commit 66f4335e (pull request 1863) so a paused terminal does not
# count toward the 30s runner stall. Text-only. Read overlay, patch,
# overlays.nix, modules/btop.nix, and the cargo-llvm-cov overlay with
# builtins.readFile. Do not instantiate the drv. Do not flake eval.
# Horizon Nix is builders empty and max-jobs 0.
#
#   nix --option builders '' --option max-jobs 0 eval --raw --file tests/btop-paused-terminal-overlay.nix
#
# Success string: btop-paused-terminal-overlay-ok
let
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
  overlayText = builtins.readFile ../nix/btop-paused-terminal-overlay.nix;
  patchText = builtins.readFile ../nix/patches/btop-paused-terminal-stall.patch;
  overlaysNixText = builtins.readFile ../nix/overlays.nix;
  moduleText = builtins.readFile ../modules/btop.nix;
  llvmOverlayText = builtins.readFile ../nix/cargo-llvm-cov-check-overlay.nix;
in
if !hasInfix "prev.btop.overrideAttrs" overlayText then
  throw "btop overlay must override prev.btop via overrideAttrs"
else if !hasInfix "old.patches or [" overlayText then
  throw "btop overlay patches must start from (old.patches or [])"
else if !hasInfix "./patches/btop-paused-terminal-stall.patch" overlayText then
  throw "btop overlay must append ./patches/btop-paused-terminal-stall.patch"
else if hasInfix "pname = \"" overlayText then
  throw "btop overlay must not change pname"
else if hasInfix "version = \"" overlayText then
  throw "btop overlay must keep old.version or leave version unset"
else if !hasInfix "import ./cargo-llvm-cov-check-overlay.nix" overlaysNixText then
  throw "overlays.nix must import cargo-llvm-cov-check-overlay.nix"
else if !hasInfix "import ./btop-paused-terminal-overlay.nix" overlaysNixText then
  throw "overlays.nix must import btop-paused-terminal-overlay.nix"
else if !hasInfix "pkgs.btop" moduleText then
  throw "modules/btop.nix must still contain pkgs.btop"
else if !hasInfix "doCheck = true" llvmOverlayText then
  throw "nix/cargo-llvm-cov-check-overlay.nix must still exist with doCheck true"
else if !hasInfix "atomic<bool> writing" patchText then
  throw "btop patch must add atomic<bool> writing"
else if !hasInfix "wait_idle" patchText then
  throw "btop patch must add wait_idle"
else if !hasInfix "writing = true" patchText then
  throw "btop patch must set writing true around the runner cout flush"
else if !hasInfix "writing = false" patchText then
  throw "btop patch must set writing false after the runner cout flush"
else if !hasInfix "wait_idle(10'000)" patchText then
  throw "btop patch must call wait_idle in Runner::run for the 10s wait"
else if !hasInfix "wait_idle(20'000)" patchText then
  throw "btop patch must call wait_idle in Runner::run for the 20s wait"
else if !hasInfix "wait_idle(30'000)" patchText then
  throw "btop patch must call wait_idle in Runner::stop for the 30s wait"
else if !hasInfix "not writing or Global::quitting or Global::should_quit" patchText then
  throw "btop patch must accrue stalled time only when not writing or quitting"
else if !hasInfix "(uint64_t)1'000" patchText then
  throw "btop patch must cap each stalled step at 1000ms"
else
  "btop-paused-terminal-overlay-ok"
