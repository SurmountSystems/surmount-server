# Dest-eval: packages.stalwart-mail-v1 is repository pin 1.3.2.
# --file against the dest working tree. Not git+file of HEAD (unsigned
# flake.nix edits are invisible to git+file of HEAD). Not a path: flake
# of this checkout. Does not instantiate
# nixosConfigurations.mail-vps.config.system.build.toplevel.
#
#   nix --option builders '' --option max-jobs 0 eval --raw --file tests/stalwart-mail-v1-pin.nix
#
# Throws until flake.nix calls version = "1.3.2" for stalwart-mail-v1,
# nix/packages/stalwart-mail.nix has a "1.3.2" pins entry, has no
# "1.2.4" pins entry, and the package src URL names /v1.3.2/.
# 1.3.2 is the repository pin for the cutover-target package. The live
# mail server stays on 1.2.4. Do not call 1.3.2 live.
let
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;

  flakeText = builtins.readFile ../flake.nix;
  pkgText = builtins.readFile ../nix/packages/stalwart-mail.nix;

  v1Call = ''stalwart-mail-v1 = pkgs.callPackage ./nix/packages/stalwart-mail.nix { version = "1.3.2"; };'';
  pin132 = ''"1.3.2" = {'';
  pin124 = ''"1.2.4" = {'';
  srcUrlTemplate = "releases/download/v\${version}/";
in
if !hasInfix v1Call flakeText then
  throw ''flake.nix must call stalwart-mail-v1 with version = "1.3.2"''
else if !hasInfix pin132 pkgText then
  throw ''nix/packages/stalwart-mail.nix must have a "1.3.2" pins entry''
else if hasInfix pin124 pkgText then
  throw ''nix/packages/stalwart-mail.nix must not have a "1.2.4" pins entry''
else if !(hasInfix srcUrlTemplate pkgText && hasInfix v1Call flakeText) then
  throw "package src URL must name /v1.3.2/ via v\${version} with stalwart-mail-v1 version 1.3.2"
else
  "stalwart-mail-v1-pin-ok"
