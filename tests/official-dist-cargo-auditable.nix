# Dest-contract: official-dist cargo 1.100.1 accepts cargo.override
# { auditable = false } (cargo-auditable bootstrap) and wraps through
# cargo-auditable-cargo-wrapper when auditable=true. Does not drop
# cargo-auditable. Overlay file on disk stays unwrapped cargo-1.100.1.
# Does not apply that overlay through mkPkgsBare.
#
#   nix --option builders '' --option max-jobs 0 eval --impure --raw --expr 'import ./tests/official-dist-cargo-auditable.nix {}'
#
# Instantiate only. Do not nix build. Do not just deploy. Do not
# instantiate mail-vps or surmount-1 toplevels.
{
  flake ? builtins.getFlake (toString ./..),
}:
let
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
  pkgs = import flake.inputs.nixpkgs {
    system = "x86_64-linux";
    overlays = [ (import ../nix/horizon-rust-1.100.1-overlay.nix) ];
  };
  cargo = pkgs.cargo;
  off = cargo.override { auditable = false; };
  on = cargo.override { auditable = true; };
  auditableDrv = pkgs.cargo-auditable;
  offName = off.name or "";
  onName = on.name or "";
  defaultName = cargo.name or "";
  offPname = off.pname or "";
  offVersion = off.version or "";
  auditableName = auditableDrv.name or "";
  auditableDrvPath = builtins.unsafeDiscardStringContext auditableDrv.drvPath;
  onDrvPath = builtins.unsafeDiscardStringContext on.drvPath;
in
if defaultName != "cargo-1.100.1" then
  throw ("overlay default cargo name is not cargo-1.100.1: " + defaultName)
else if offPname != "cargo" then
  throw ("overlay cargo.override { auditable = false } pname is not cargo: " + offPname)
else if offVersion != "1.100.1" then
  throw ("overlay cargo.override { auditable = false } version is not 1.100.1: " + offVersion)
else if offName != "cargo-1.100.1" then
  throw ("overlay cargo.override { auditable = false } name is not cargo-1.100.1: " + offName)
else if !hasInfix "auditable-cargo-1.100.1" onName then
  throw (
    "overlay cargo.override { auditable = true } must wrap as auditable-cargo-1.100.1: " + onName
  )
else if !hasInfix "cargo-auditable" auditableName then
  throw ("overlay cargo-auditable name dropped cargo-auditable: " + auditableName)
else if !(hasInfix "/nix/store/" auditableDrvPath && hasInfix ".drv" auditableDrvPath) then
  throw ("overlay cargo-auditable.drvPath is not a store drv: " + auditableDrvPath)
else if !(hasInfix "/nix/store/" onDrvPath && hasInfix ".drv" onDrvPath) then
  throw ("overlay cargo.override { auditable = true } drvPath is not a store drv: " + onDrvPath)
else
  "official-dist-cargo-auditable-ok off="
  + offName
  + " on="
  + onName
  + " cargo-auditable="
  + auditableName
