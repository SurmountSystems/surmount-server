# Remaining wraps under nix/packages/ in this write-set must use
# pkgs.makeBinaryWrapper (not pkgs.makeWrapper). wrapProgram comes from
# that package and compiles a C wrapper. Installed wrappers must not
# start with #!/nix/store/.../bash. Named evaluation only. Does not
# instantiate a derivation. Does not nix build.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/make-binary-wrapper.nix
#
# Write-set wrap files: surmount-deploy-host, lzbt-systemd, speedtest,
# surmount-host-probe, surmount-leftover-homes, surmount-rekey,
# surmount-host-cutover, surmount-niced-builder, surmount-static-sites,
# surmount-private-data, surmount-host-logs, surmount-e2e.
# stalwart-mail.nix must not list unused makeWrapper. Keep patchelf.
# Do not add autoPatchelfHook.
let
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;

  stripComments =
    text:
    builtins.concatStringsSep "\n" (
      builtins.filter (line: builtins.match "[[:space:]]*#.*" line == null) (
        builtins.filter builtins.isString (builtins.split "\n" text)
      )
    );

  readPkg = name: stripComments (builtins.readFile (../nix/packages + ("/" + name)));

  wrapFiles = [
    "surmount-deploy-host.nix"
    "lzbt-systemd.nix"
    "speedtest.nix"
    "surmount-host-probe.nix"
    "surmount-leftover-homes.nix"
    "surmount-rekey.nix"
    "surmount-host-cutover.nix"
    "surmount-niced-builder.nix"
    "surmount-static-sites.nix"
    "surmount-private-data.nix"
    "surmount-host-logs.nix"
    "surmount-e2e.nix"
  ];

  texts = map (name: {
    inherit name;
    text = readPkg name;
  }) wrapFiles;

  stillMakeWrapper = builtins.filter (p: hasInfix "makeWrapper" p.text) texts;
  missingBinary = builtins.filter (p: !hasInfix "makeBinaryWrapper" p.text) texts;
  missingWrapProgram = builtins.filter (p: !hasInfix "wrapProgram" p.text) texts;
  hasRun = builtins.filter (p: hasInfix "--run" p.text) texts;

  namesOf = xs: builtins.concatStringsSep ", " (map (p: p.name) xs);

  stalwart = readPkg "stalwart-mail.nix";
  lzbt = readPkg "lzbt-systemd.nix";
in
if stillMakeWrapper != [ ] then
  throw (
    "make-binary-wrapper: remaining wraps still use makeWrapper (not makeBinaryWrapper): "
    + namesOf stillMakeWrapper
  )
else if missingBinary != [ ] then
  throw ("make-binary-wrapper: remaining wraps must list makeBinaryWrapper: " + namesOf missingBinary)
else if missingWrapProgram != [ ] then
  throw (
    "make-binary-wrapper: remaining wraps must call wrapProgram from makeBinaryWrapper: "
    + namesOf missingWrapProgram
  )
else if hasRun != [ ] then
  throw ("make-binary-wrapper: makeBinaryWrapper has no --run; drop --run in " + namesOf hasRun)
else if hasInfix "makeWrapper" stalwart then
  throw "make-binary-wrapper: stalwart-mail.nix must not list unused makeWrapper"
else if hasInfix "autoPatchelfHook" stalwart then
  throw "make-binary-wrapper: stalwart-mail.nix must not add autoPatchelfHook (that pulls Python)"
else if !hasInfix "patchelf" stalwart then
  throw "make-binary-wrapper: stalwart-mail.nix must keep patchelf"
else if hasInfix "makeWrapper $out/bin/lzbt-systemd" lzbt then
  throw "make-binary-wrapper: lzbt-systemd.nix must call wrapProgram from makeBinaryWrapper, not makeWrapper"
else if !hasInfix "$out/bin/lzbt" lzbt then
  throw "make-binary-wrapper: lzbt-systemd.nix must still install $out/bin/lzbt (mainProgram)"
else
  "make-binary-wrapper-ok"
