# Dest-eval: dest fetchzip and dest fetchpatch must preserve recursive
# unpack / postFetch instead of flattening to builtin:fetchurl flat mode.
# Named dest dest-eval token: fetchzip-fetchpatch-fod-ok
#
# Inspects drv attributes at eval (outputHashMode, builder, unpack,
# postFetch). Dummy url/hash. Does not realize FODs. Does not dest-build
# dest ci. Applies dest pkgs that already include
# fetchurlBootNativeBuildInputsOverlay. Does not copy wrapBoot.
#
# Success token is context-free so flake.nix builtins.toFile and
# dest-eval-contracts toFile can nix build at dest client 0. wrapBoot
# builder is dest bash; interpolating drv.builder into the token keeps
# derivation context and toFile refuses it.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 build .#checks.x86_64-linux.fetchzip-fetchpatch-fod
#
# Instantiate only. Do not just deploy.
{
  flake ? builtins.getFlake (toString ./..),
  ...
}:
let
  destPkgs =
    if !(flake ? nixosConfigurations) || !(flake.nixosConfigurations ? surmount-2) then
      throw "fetchzip-fetchpatch-fod: dest nixosConfigurations.surmount-2 missing"
    else
      flake.nixosConfigurations.surmount-2.pkgs;

  dummyHash = "sha256-47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=";

  unpackTrue =
    drv:
    let
      r = builtins.tryEval (drv.unpack or false);
    in
    r.success && r.value == true;

  postFetchSet =
    drv:
    let
      r = builtins.tryEval (drv.postFetch or "");
    in
    r.success && r.value != "";

  builderOf = drv: drv.builder or "missing";
  modeOf = drv: drv.outputHashMode or "missing";

  # Flatten compare still uses builderOf (builtin:fetchurl is context-free).
  # toFile cannot hold wrapBoot bash derivation context.
  builderLabel =
    drv:
    let
      raw = builderOf drv;
    in
    if raw == "builtin:fetchurl" then
      "builtin:fetchurl"
    else if raw == "missing" then
      "missing"
    else
      builtins.unsafeDiscardStringContext (baseNameOf raw);

  describe =
    drv:
    "name="
    + (drv.name or "missing")
    + " builder="
    + (builderLabel drv)
    + " outputHashMode="
    + (modeOf drv)
    + " unpack="
    + (if unpackTrue drv then "true" else "false")
    + " postFetch="
    + (if postFetchSet drv then "set" else "missing");

  # Flatten class: boot fetchurl without recursive unpack or postFetch.
  flattenedToBuiltinFlat =
    drv:
    builderOf drv == "builtin:fetchurl"
    && modeOf drv != "recursive"
    && !(unpackTrue drv)
    && !(postFetchSet drv);

  # fetchzip / fetchpatch are makeOverridable (attrset __functor).
  # builtins.isFunction is false for that shape. Call the attr.
  zip =
    if !(destPkgs ? fetchzip) then
      throw "fetchzip-fetchpatch-fod: dest pkgs.fetchzip missing"
    else
      destPkgs.fetchzip {
        name = "fetchzip-fod-contract-unpacked";
        url = "http://example.invalid/surmount-fetchzip-fod-contract.tar.gz";
        hash = dummyHash;
      };

  patch =
    if !(destPkgs ? fetchpatch) then
      throw "fetchzip-fetchpatch-fod: dest pkgs.fetchpatch missing"
    else
      destPkgs.fetchpatch {
        name = "fetchpatch-fod-contract.patch";
        url = "http://example.invalid/surmount-fetchpatch-fod-contract.patch";
        hash = dummyHash;
      };

  zipMode = modeOf zip;
  zipBuilder = builderOf zip;
  patchBuilder = builderOf patch;
  patchMode = modeOf patch;
in
if zipMode != "recursive" then
  throw (
    "fetchzip-fetchpatch-fod: fetchzip flattened to builtin:fetchurl flat mode ("
    + (describe zip)
    + "); must preserve outputHashMode = recursive / unpack / postFetch instead of flattening to builtin:fetchurl flat mode"
  )
else if flattenedToBuiltinFlat zip then
  throw (
    "fetchzip-fetchpatch-fod: fetchzip flattened to builtin:fetchurl flat mode ("
    + (describe zip)
    + "); must preserve outputHashMode = recursive / unpack / postFetch"
  )
else if !(unpackTrue zip) && zipBuilder == "builtin:fetchurl" && !(postFetchSet zip) then
  throw (
    "fetchzip-fetchpatch-fod: fetchzip dropped unpack / postFetch ("
    + (describe zip)
    + "); must preserve recursive unpack / postFetch"
  )
else if flattenedToBuiltinFlat patch then
  throw (
    "fetchzip-fetchpatch-fod: fetchpatch flattened to builtin:fetchurl flat mode ("
    + (describe patch)
    + "); must preserve postFetch / unpack / stripRoot instead of flattening to builtin:fetchurl flat mode"
  )
else if patchBuilder == "builtin:fetchurl" && !(postFetchSet patch) then
  throw (
    "fetchzip-fetchpatch-fod: fetchpatch flattened to builtin:fetchurl (outputHashMode="
    + patchMode
    + " builder="
    + patchBuilder
    + "); postFetch dropped; must preserve postFetch instead of flattening to builtin:fetchurl flat mode"
  )
else
  builtins.unsafeDiscardStringContext (
    "fetchzip-fetchpatch-fod-ok zip=" + (describe zip) + " patch=" + (describe patch)
  )
