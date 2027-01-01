# After copy into $out, nix/packages/lean4.nix must remove leantar,
# nanoda_bin, and con-ron from $out/bin and $out/extra-packages if either
# location exists. Keep lean, lake, leanc, leanmake. Named evaluation
# only. Do not instantiate the lean4 derivation or the surmount-2 toplevel.
#
# Official v4.37.1 linux tarball layout (dest store path
# /nix/store/pb9hxr1nbp26md3n67d4pb9fvql6y527-lean-4.37.1-linux.tar.zst):
#   lean-4.37.1-linux/bin/leantar
#   lean-4.37.1-linux/bin/nanoda_bin
#   lean-4.37.1-linux/bin/con-ron
# extra-packages is absent from that tarball. dest also lists extra bin
# con-leche (clang/C++, no rustc .comment). Remove both locations for
# leantar, nanoda_bin, and con-ron anyway.
#
#   nix --option builders '' --option max-jobs 0 eval --raw --file tests/lean4-no-subfloor-bins.nix
#
# Order is checked on commands only. Comment lines are dropped first.
let
  source = builtins.readFile ../nix/packages/lean4.nix;
  isComment = line: builtins.match "[[:space:]]*#.*" line != null;
  text = builtins.concatStringsSep "\n" (
    builtins.filter (line: !isComment line) (
      builtins.filter builtins.isString (builtins.split "\n" source)
    )
  );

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

  copyOut = ''cp -a bin include lib share src LICENSE LICENSES "$out/"'';
  rmBin = ''rm -f "$out/bin/leantar" "$out/bin/nanoda_bin" "$out/bin/con-ron"'';
  rmExtra = ''rm -f "$out/extra-packages/leantar" "$out/extra-packages/nanoda_bin" "$out/extra-packages/con-ron"'';
  keepLean = ''test -x "$out/bin/lean"'';
  keepLake = ''test -x "$out/bin/lake"'';
  keepLeanc = ''test -x "$out/bin/leanc"'';
  keepLeanmake = ''test -x "$out/bin/leanmake"'';
  keepMk = ''test -f "$out/share/lean/lean.mk"'';

  iCopy = indexOf copyOut text;
  iRmBin = indexOf rmBin text;
  iRmExtra = indexOf rmExtra text;
  iLean = indexOf keepLean text;
  iLake = indexOf keepLake text;
  iLeanc = indexOf keepLeanc text;
  iLeanmake = indexOf keepLeanmake text;
  iMk = indexOf keepMk text;
in
if iCopy == null then
  throw "lean4-no-subfloor-bins: nix/packages/lean4.nix does not copy the unpacked tree into $out with cp -a"
else if iRmBin == null then
  throw "lean4-no-subfloor-bins: $out/bin may still contain leantar, nanoda_bin, or con-ron; rm those names after copy"
else if iRmExtra == null then
  throw "lean4-no-subfloor-bins: $out/extra-packages may still contain leantar, nanoda_bin, or con-ron; rm those names after copy"
else if !(iCopy < iRmBin && iCopy < iRmExtra) then
  throw "lean4-no-subfloor-bins: remove leantar, nanoda_bin, and con-ron after the copy into $out"
else if iLean == null then
  throw "lean4-no-subfloor-bins: $out/bin/lean must remain"
else if iLake == null then
  throw "lean4-no-subfloor-bins: $out/bin/lake must remain"
else if iLeanc == null then
  throw "lean4-no-subfloor-bins: $out/bin/leanc must remain"
else if iLeanmake == null then
  throw "lean4-no-subfloor-bins: $out/bin/leanmake must remain"
else if iMk == null then
  throw "lean4-no-subfloor-bins: share/lean/lean.mk must remain for leanmake"
else
  "lean4-no-subfloor-bins-ok"
