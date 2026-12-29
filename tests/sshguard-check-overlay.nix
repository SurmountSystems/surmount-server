# Dest-contract: sshguard 2.6.0 check overlay keeps doCheck true and
# fixes the expect timeout race in test-sshg-blocker (set timeout 1
# plus sleep 1 plus sshg-blocker -p 1). Do not skip the 13-test suite.
# sshguard stays default single-address. Text-only. Read overlay and
# overlays.nix with builtins.readFile. Do not instantiate the drv.
# Do not flake eval. Dest dest-eval is dest-client 0. Horizon Nix is
# builders empty and max-jobs 0.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/sshguard-check-overlay.nix
#
# Success string: sshguard-check-overlay-ok
let
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
  overlayText = builtins.readFile ../nix/sshguard-check-overlay.nix;
  overlaysNixText = builtins.readFile ../nix/overlays.nix;
in
if !hasInfix "doCheck = true" overlayText then
  throw "sshguard overlay must set doCheck = true"
else if hasInfix "doCheck = false" overlayText then
  throw "sshguard overlay must not set doCheck = false"
else if hasInfix "dontCheck" overlayText then
  throw "sshguard overlay must not skip the whole suite"
else if !hasInfix "prev.sshguard.overrideAttrs" overlayText then
  throw "sshguard overlay must override prev.sshguard via overrideAttrs"
else if !hasInfix "src/blocker/test-sshg-blocker" overlayText then
  throw "sshguard overlay must patch src/blocker/test-sshg-blocker"
else if !hasInfix "set timeout 1" overlayText then
  throw "sshguard overlay must replace set timeout 1"
else if !hasInfix "set timeout 10" overlayText then
  throw "sshguard overlay must set timeout 10"
else if !hasInfix "sleep 1" overlayText then
  throw "sshguard overlay must replace sleep 1"
else if !hasInfix "sleep 2" overlayText then
  throw "sshguard overlay must set sleep 2"
else if hasInfix "IPV4_SUBNET" overlayText then
  throw "sshguard overlay must not set IPV4_SUBNET"
else if hasInfix "IPV6_SUBNET" overlayText then
  throw "sshguard overlay must not set IPV6_SUBNET"
else if hasInfix "IPV4_SUBNET" overlaysNixText then
  throw "overlays.nix must not set IPV4_SUBNET"
else if hasInfix "IPV6_SUBNET" overlaysNixText then
  throw "overlays.nix must not set IPV6_SUBNET"
else if !hasInfix "import ./sshguard-check-overlay.nix" overlaysNixText then
  throw "overlays.nix must import sshguard-check-overlay.nix"
else
  "sshguard-check-overlay-ok"
