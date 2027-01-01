# qemu-ga wrap copies a store ELF then patchelf. chmod 555 before
# patchelf fails with "patchelf: open: Permission denied". chmod u+w
# (or chmod -R u+w) must run after the copy and before patchelf.
# Optional chmod 555 may run after patchelf only. Do not chmod the
# store source. Do not use autoPatchelfHook.
#
#   nix --option builders '' --option max-jobs 0 eval --file tests/qemu-ga-writable-wrap.nix --raw
#   nix-instantiate --eval --strict tests/qemu-ga-writable-wrap.nix
let
  text = builtins.readFile ../nix/overlays.nix;
  marker = ''srcPkgs.runCommand "qemu-ga-11.1.2"'';
  splitWrap = builtins.split marker text;
  wrap =
    if builtins.length splitWrap != 3 then
      ""
    else
      builtins.substring 0 2500 (builtins.elemAt splitWrap 2);
  wrapLines = builtins.filter builtins.isString (builtins.split "\n" wrap);

  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;

  findLine =
    pred:
    let
      n = builtins.length wrapLines;
      go =
        i:
        if i >= n then
          null
        else if pred (builtins.elemAt wrapLines i) then
          i
        else
          go (i + 1);
    in
    go 0;

  copyNeedle = ''cp ''${qemuGa}/bin/qemu-ga "$out/bin/qemu-ga"'';
  iCopy = findLine (line: hasInfix copyNeedle line);
  iPatchelf = findLine (line: hasInfix "patchelf --set-interpreter" line);
  iChmodW = findLine (
    line: hasInfix "$out" line && (hasInfix "chmod u+w" line || hasInfix "chmod -R u+w" line)
  );
  iChmod555 = findLine (line: hasInfix "chmod 555" line && hasInfix "qemu-ga" line);
  iStoreChmod = findLine (
    line: hasInfix "chmod" line && hasInfix "\${qemuGa}" line && !(hasInfix "$out" line)
  );
  iAutoPatchelf = findLine (line: hasInfix "autoPatchelfHook" line);
in
if builtins.length splitWrap != 3 then
  throw "qemu-ga-writable-wrap: nix/overlays.nix does not define srcPkgs.runCommand \"qemu-ga-11.1.2\" exactly once"
else if iCopy == null then
  throw "qemu-ga-writable-wrap: nix/overlays.nix does not copy \${qemuGa}/bin/qemu-ga into $out/bin/qemu-ga"
else if iPatchelf == null then
  throw "qemu-ga-writable-wrap: nix/overlays.nix does not run patchelf --set-interpreter on $out/bin/qemu-ga"
else if iStoreChmod != null then
  throw "qemu-ga-writable-wrap: wrap must not chmod the store source \${qemuGa}"
else if iAutoPatchelf != null then
  throw "qemu-ga-writable-wrap: wrap must not use autoPatchelfHook"
else if iChmod555 != null && !(iPatchelf < iChmod555) then
  throw "qemu-ga-writable-wrap: chmod 555 must not precede patchelf (patchelf: open: Permission denied)"
else if iChmodW == null then
  throw "qemu-ga-writable-wrap: copied store ELF is not user-writable; chmod u+w (or chmod -R u+w) on $out is missing before patchelf"
else if !(iCopy < iChmodW && iChmodW < iPatchelf) then
  throw "qemu-ga-writable-wrap: chmod u+w (or chmod -R u+w) on $out must run after the qemu-ga copy and before patchelf --set-interpreter"
else
  "qemu-ga-writable-wrap-ok"
