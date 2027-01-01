# The Splora toolchain src copy must make $out writable before it
# overwrites flake.nix. cp -a of a Nix store tree leaves flake.nix mode
# 0444. A second cp onto that path then fails with Permission denied.
#
#   nix-instantiate --eval --strict tests/splora-toolchain-src-writable.nix
let
  text = builtins.readFile ../nix/splora-toolchain.nix;

  indexOf =
    needle: hay:
    let
      n = builtins.stringLength needle;
      h = builtins.stringLength hay;
      go =
        i:
        if i + n > h then
          null
        else if builtins.substring i n hay == needle then
          i
        else
          go (i + 1);
    in
    go 0;

  copyStore = ''cp -a "$sploraSrc"/. "$out"/'';
  chmodOut = ''chmod -R u+w "$out"'';
  copyFlake = ''cp "$flake" "$out/flake.nix"'';

  iCopyStore = indexOf copyStore text;
  iChmod = indexOf chmodOut text;
  iCopyFlake = indexOf copyFlake text;
in
if iCopyStore == null then
  throw "splora-toolchain-src-writable: nix/splora-toolchain.nix does not copy the Splora store tree with cp -a"
else if iCopyFlake == null then
  throw "splora-toolchain-src-writable: nix/splora-toolchain.nix does not copy the patched flake.nix into $out"
else if iChmod == null then
  throw "splora-toolchain-src-writable: cp -a leaves flake.nix mode 0444; chmod -R u+w $out is missing before the patched flake.nix copy"
else if !(iCopyStore < iChmod && iChmod < iCopyFlake) then
  throw "splora-toolchain-src-writable: chmod -R u+w $out must run after cp -a of the store tree and before cp of flake.nix"
else
  "splora-toolchain-src-writable-ok"
