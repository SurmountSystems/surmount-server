# Bound vendor child Nix must use the vendor DB, not live
# /nix/var/nix/db/db.sqlite. Eval-only. Does not build the mail host.
#
# When wrap has already bound vendor files over /nix/store, nested
# --store "$extra" stays skipped (chown recapture 2026-12-08). Empty
# store_args then talks to the live daemon. Bound child must pass
# --store local?store=/nix/store&state=<vendor>/nix/var/nix so the
# vendor DB is <vendor>/nix/var/nix/db/db.sqlite. Unbound keeps
# --store "$extra". Same store_args at store sign, child nix, and
# nix-instantiate.
#
#   nix-instantiate --eval --strict --builders '' -A ok tests/vendor-child-store-db.nix
let
  hasInfix =
    needle: hay:
    let
      n = builtins.stringLength needle;
      h = builtins.stringLength hay;
      go =
        i:
        if i + n > h then
          false
        else if builtins.substring i n hay == needle then
          true
        else
          go (i + 1);
    in
    go 0;

  countInfix =
    needle: hay:
    let
      n = builtins.stringLength needle;
      h = builtins.stringLength hay;
      go =
        i: acc:
        if i + n > h then
          acc
        else if builtins.substring i n hay == needle then
          go (i + 1) (acc + 1)
        else
          go (i + 1) acc;
    in
    go 0 0;

  splitLines = text: builtins.filter builtins.isString (builtins.split "\n" text);

  uniqueRemaining = "bound child Nix empty store_args used live /nix/var/nix/db/db.sqlite";

  app = builtins.readFile ../nix/deploy-app.nix;
  startsComment =
    line:
    let
      trimLeft =
        s:
        if s == "" then
          s
        else if builtins.substring 0 1 s == " " then
          trimLeft (builtins.substring 1 (builtins.stringLength s - 1) s)
        else
          s;
      t = trimLeft line;
    in
    t != "" && builtins.substring 0 1 t == "#";
  commandLines = builtins.filter (line: !startsComment line) (splitLines app);
  commandText = builtins.concatStringsSep "\n" commandLines;

  truncatedState =
    (hasInfix "/nix/var\"" commandText && !(hasInfix "/nix/var/nix" commandText))
    || (hasInfix "/nix/var)" commandText && !(hasInfix "/nix/var/nix" commandText));
in
assert hasInfix uniqueRemaining uniqueRemaining;
assert
  hasInfix "childNixArgs" commandText
  || throw (
    "deploy-app.nix must keep childNixArgs for bound and unbound store_args; unique remaining "
    + uniqueRemaining
  );
assert
  hasInfix "local?store=/nix/store" commandText
  || throw (
    "bound childNixArgs must pass --store local?store=/nix/store (today store_args stays empty when bound); unique remaining "
    + uniqueRemaining
  );
assert
  hasInfix "nix/var/nix" commandText
  || throw (
    "bound childNixArgs state must be <vendor>/nix/var/nix so the vendor DB is db.sqlite under that directory, not a state= that ends at /nix/var; unique remaining "
    + uniqueRemaining
  );
assert
  !truncatedState
  || throw (
    "bound childNixArgs state= must not end at /nix/var without /nix; unique remaining "
    + uniqueRemaining
  );
assert
  hasInfix ''--store "$extra"'' commandText
  || throw ("unbound childNixArgs must keep --store \"$extra\"; unique remaining " + uniqueRemaining);
assert
  (countInfix "store_args[@]" commandText) == 3
  || throw (
    "store_args must still be interpolated at store sign, child nix, and nix-instantiate (3 sites); unique remaining "
    + uniqueRemaining
  );
assert
  hasInfix "store sign" commandText
  || throw (
    "store_args must still be interpolated at store sign; unique remaining " + uniqueRemaining
  );
assert
  hasInfix "nix-instantiate" commandText
  || throw (
    "store_args must still be interpolated at nix-instantiate; unique remaining " + uniqueRemaining
  );
assert
  !(hasInfix "require-sigs" commandText)
  || throw ("do not set require-sigs false; unique remaining " + uniqueRemaining);
assert
  !(hasInfix "pkgs.openssh" commandText)
  || throw ("do not put pkgs.openssh on vendor wrap PATH; unique remaining " + uniqueRemaining);
assert
  !(hasInfix "nsenter" commandText)
  || throw ("do not nsenter pid 1; unique remaining " + uniqueRemaining);
assert
  !(hasInfix "path:/mnt/hdd/projects/server" commandText)
  || throw ("forbidden vendor checkout flake ref; unique remaining " + uniqueRemaining);
{
  ok = "vendor-child-store-db-ok";
  inherit uniqueRemaining;
}
