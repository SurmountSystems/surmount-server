# Dest-contract: Bitcoin Core 32.2 source pin and mutinynet assertion.
# Text-only. Read overlay, package, mutinynet, mail-host overlays, and
# flake.nix with builtins.readFile. Do not instantiate bitcoind.
# Do not flake eval. Dest dest-eval is dest-client 0. Horizon Nix is
# builders empty and max-jobs 0.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/bitcoind-32.2.nix
#
# Success string: bitcoind-32.2-ok
let
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
  overlayText = builtins.readFile ../nix/bitcoind-32.2-overlay.nix;
  packageText = builtins.readFile ../nix/packages/bitcoind.nix;
  mutinynetText = builtins.readFile ../nix/packages/bitcoind-mutinynet.nix;
  mailHostOverlaysText = builtins.readFile ../nix/mail-host-overlays.nix;
  flakeText = builtins.readFile ../flake.nix;
  sri = "sha256-aQtnvdrcXobxKzdbI1JPVdM2CNOSeNDQ5Tka9Z0ZvGs=";
  hex = "690b67bddadc5e86f12b375b23524f55d33608d39278d0d0e5391af59d19bc6b";
  tarball = "bitcoin-32.2.tar.gz";
  sumsSri = "sha256-Zc0RKdh17/zT2kTBbDGSaKP2HPhA8v9Rerbywf6XC44=";
  sumsHex = "65cd1129d875effcd3da44c16c319268a3f61cf840f2ff517ab6f2c1fe970b8e";
  ascSri = "sha256-AXGsgyCuTpHvonuKnjDdDh5TmEQJ7CFhhH3vqxtXWto=";
  ascHex = "0171ac8320ae4e91efa27b8a9e30dd0e1e53984409ec2161847defab1b575ada";
in
if !hasInfix "32.2" overlayText then
  throw "bitcoind overlay must pin 32.2"
else if !hasInfix "32.2" packageText then
  throw "bitcoind package must pin 32.2"
else if !hasInfix tarball packageText then
  throw "bitcoind package must fetch bitcoin-32.2.tar.gz"
else if !hasInfix sri packageText then
  throw "bitcoind package must use GPG-verified SRI hash"
else if !hasInfix sumsSri packageText then
  throw "bitcoind package must FOD 32.2 SHA256SUMS"
else if !hasInfix ascSri packageText then
  throw "bitcoind package must FOD 32.2 SHA256SUMS.asc"
else if !hasInfix hex (builtins.readFile ./bitcoind-32.2.nix) then
  throw "bitcoind dest-eval must quote GPG-verified hex"
else if !hasInfix sumsHex (builtins.readFile ./bitcoind-32.2.nix) then
  throw "bitcoind dest-eval must quote SHA256SUMS hex"
else if !hasInfix ascHex (builtins.readFile ./bitcoind-32.2.nix) then
  throw "bitcoind dest-eval must quote SHA256SUMS.asc hex"
else if !hasInfix "bitcoind.version == \"32.2\"" mutinynetText then
  throw "bitcoind-mutinynet must assert bitcoind.version == 32.2"
else if hasInfix "32.1" mutinynetText then
  throw "bitcoind-mutinynet must not name 32.1"
else if hasInfix "doCheck = false" packageText then
  throw "bitcoind package must not force doCheck false"
else if hasInfix "doCheck = false" overlayText then
  throw "bitcoind overlay must not force doCheck false"
else if !hasInfix "bitcoind = prev.callPackage ./packages/bitcoind.nix" overlayText then
  throw "bitcoind overlay must callPackage packages/bitcoind.nix"
else if !hasInfix "import ./bitcoind-32.2-overlay.nix" mailHostOverlaysText then
  throw "mail-host-overlays.nix must import bitcoind-32.2-overlay.nix"
else if !hasInfix "callPackage ./nix/packages/bitcoind.nix" flakeText then
  throw "flake.nix must callPackage nix/packages/bitcoind.nix"
else if !hasInfix "stock 32.2 package" flakeText then
  throw "flake.nix mutinynet comment must name stock 32.2"
else
  "bitcoind-32.2-ok"
