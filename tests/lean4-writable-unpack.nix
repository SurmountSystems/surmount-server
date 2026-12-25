# Official Lean 4.37.1 tarball keep bins lean, lake, leanc, leanmake are
# 755. dest listing still has 555 on lean-beam, beam-daemon, and
# lean-beam-mcp. cp -a into $out keeps those modes. installPhase then
# runs patchelf --set-interpreter and fails with "patchelf: open:
# Permission denied" on 555 ELFs unless chmod -R u+w $out runs after
# the copy and before patchelf.
#
#   nix-instantiate --eval --strict tests/lean4-writable-unpack.nix
#
# Order is checked on commands only. Comment lines are dropped first, so
# prose that names patchelf --set-interpreter above the chmod (as the
# installPhase comment does) cannot pass or fail the order check.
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
  chmodOut = ''chmod -R u+w "$out"'';
  patchelfSet = "patchelf --set-interpreter";

  iCopyOut = indexOf copyOut text;
  iChmod = indexOf chmodOut text;
  iPatchelf = indexOf patchelfSet text;
in
if iCopyOut == null then
  throw "lean4-writable-unpack: nix/packages/lean4.nix does not copy the unpacked tree into $out with cp -a"
else if iPatchelf == null then
  throw "lean4-writable-unpack: nix/packages/lean4.nix does not run patchelf --set-interpreter on $out/bin"
else if iChmod == null then
  throw "lean4-writable-unpack: cp -a leaves official tarball ELFs not user-writable; chmod -R u+w $out is missing before patchelf"
else if !(iCopyOut < iChmod && iChmod < iPatchelf) then
  throw "lean4-writable-unpack: chmod -R u+w $out must run after cp -a into $out and before patchelf --set-interpreter"
else
  "lean4-writable-unpack-ok"
