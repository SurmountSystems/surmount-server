# Dest-eval: dest and mail-vps install closures have 0 Python name
# marks, with the glibc python3Minimal configure-interpreter exception.
# Walks like t73 (Python name marks; depth 1; perl keyed by name).
# Dest install must not name hydra cargo-1.100.1 (4w7i8bjh), including
# dest rustfmt wrapping that cargo on PATH. Depth-1 python-name walk
# is not enough: hydra cargo has no python runtime requisites.
# Dest pkgs.cargo / pkgs.rustfmt / pkgs.rustc / pkgs.clippy and dest
# systemPackages must be real official-dist cargo-1.101.0 / rustfmt-1.101.0
# / rustc-wrapper-1.101.0 / clippy-1.101.0, not emptyDirectory overlay
# stubs. Checks drv attributes (name, pname, meta, installPhase)
# so dest-eval does not realize the dest NixOS toplevel.
# Does not instantiate config.system.build.toplevel.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --impure --raw --expr 'import ./tests/runtime-python-zero.nix {}'
#
# Instantiate only. Do not nix build. Do not just deploy.
{
  flake ? builtins.getFlake (toString ./..),
}:
let
  inherit (flake.inputs.nixpkgs) lib;

  pythonMarks = [
    "python"
    "python3"
    "pythonPackages"
    "dbus-python"
    "pandas"
    "json-schema-for-humans"
  ];

  isPipComponent =
    text:
    let
      pieces = builtins.filter builtins.isString (builtins.split "[^A-Za-z0-9]+" text);
    in
    builtins.elem "pip" pieces;

  textMarkedPython =
    text:
    text != "" && (builtins.any (mark: lib.hasInfix mark text) pythonMarks || isPipComponent text);

  isPythonDrv = drv: textMarkedPython (drv.name or "") || textMarkedPython (drv.pname or "");

  asDrvs =
    value:
    if value == null then
      [ ]
    else if lib.isDerivation value then
      [ value ]
    else if builtins.isList value then
      lib.concatMap asDrvs value
    else
      [ ];

  edgeNames = [
    "buildInputs"
    "nativeBuildInputs"
    "propagatedBuildInputs"
    "propagatedNativeBuildInputs"
    "checkInputs"
    "nativeCheckInputs"
    "installCheckInputs"
    "nativeInstallCheckInputs"
    "depsBuildBuild"
    "depsBuildBuildPropagated"
    "depsBuildTarget"
    "depsBuildTargetPropagated"
    "depsHostHost"
    "depsHostHostPropagated"
    "depsTargetTarget"
    "depsTargetTargetPropagated"
    "depsBuildHost"
    "depsBuildHostPropagated"
    "depsHostTarget"
    "depsHostTargetPropagated"
    "paths"
    "propagatedUserEnvPackages"
  ];

  runtimeEdgeNames = [
    "buildInputs"
    "propagatedBuildInputs"
    "depsHostTarget"
    "depsHostTargetPropagated"
    "propagatedUserEnvPackages"
    "paths"
  ];

  directDeps = pkg: lib.concatMap (name: asDrvs (pkg.${name} or null)) edgeNames;
  drvId = drv: drv.name or drv.pname or "";
  listedIn =
    names: pkg: dep:
    let
      id = drvId dep;
    in
    id != ""
    && builtins.any (other: drvId other == id) (
      lib.concatMap (name: asDrvs (pkg.${name} or null)) names
    );

  isGlibcLibrary =
    drv: (drv.pname or "") == "glibc" || builtins.match "glibc-[0-9].*" (drv.name or "") != null;

  optionalDrvs = value: asDrvs value;
  drvLabel = drv: drv.name or drv.pname or "unknown";
  closureKey =
    drv:
    let
      label = drvLabel drv;
    in
    if lib.hasPrefix "perl" label then
      "name:" + label
    else
      builtins.unsafeDiscardStringContext drv.outPath;

  walkHost =
    name: cfg:
    let
      roots = lib.concatLists [
        (asDrvs cfg.config.environment.systemPackages)
        (asDrvs (cfg.config.environment.defaultPackages or [ ]))
        (optionalDrvs cfg.config.system.path)
        (optionalDrvs (cfg.config.system.extraDependencies or [ ]))
        (optionalDrvs (cfg.config.networking.firewall.package or null))
        (optionalDrvs (cfg.pkgs.nixos-firewall-tool or null))
        (optionalDrvs (cfg.config.nix.package or null))
        (asDrvs (lib.concatMap (svc: svc.path or [ ]) (builtins.attrValues cfg.config.systemd.services)))
        (asDrvs (
          lib.concatMap (etc: optionalDrvs (etc.source or null)) (
            builtins.attrValues cfg.config.environment.etc
          )
        ))
      ];
      startSet = builtins.attrValues (
        builtins.listToAttrs (
          map (drv: {
            name = closureKey drv;
            value = {
              key = closureKey drv;
              inherit drv;
              viaKey = null;
              viaName = "root";
              depth = 0;
            };
          }) roots
        )
      );
      rawClosure = builtins.genericClosure {
        inherit startSet;
        operator =
          item:
          let
            depth = item.depth or 0;
          in
          if depth >= 1 then
            [ ]
          else
            map (drv: {
              key = closureKey drv;
              inherit drv;
              viaKey = item.key;
              viaName = drvLabel item.drv;
              depth = depth + 1;
            }) (directDeps item.drv);
      };
      rawByKey = builtins.listToAttrs (
        map (item: {
          name = item.key;
          value = item;
        }) rawClosure
      );
      isGlibcConfigureInterpreter =
        item:
        let
          via = item.viaKey or null;
          parent = if via == null then null else rawByKey.${via} or null;
        in
        parent != null
        && isPythonDrv item.drv
        && isGlibcLibrary parent.drv
        && !listedIn runtimeEdgeNames parent.drv item.drv;
      closure = builtins.filter (item: !isGlibcConfigureInterpreter item) rawClosure;
      closureByKey = builtins.listToAttrs (
        map (item: {
          name = item.key;
          value = item;
        }) closure
      );
      pythonIntro =
        item: n:
        if item == null || n > 24 then
          [ ]
        else
          [ (item.drv.name or item.drv.pname or "unknown") ]
          ++ (
            if item.viaKey or null == null then
              [ ]
            else
              pythonIntro (closureByKey.${item.viaKey} or null) (n + 1)
          );
      badPython = builtins.filter (item: isPythonDrv item.drv) closure;
      nonGlibcPython = builtins.filter (
        item:
        let
          via = item.viaKey or null;
          parent = if via == null then null else closureByKey.${via} or null;
        in
        isPythonDrv item.drv
        && !(parent != null && isGlibcLibrary parent.drv && !listedIn runtimeEdgeNames parent.drv item.drv)
      ) badPython;
      badPythonDesc = lib.concatMapStringsSep ", " (
        item:
        (item.drv.name or item.drv.pname or "unknown")
        + " via "
        + lib.concatStringsSep " <- " (pythonIntro item 0)
      ) nonGlibcPython;
    in
    if startSet == [ ] then
      throw ("runtime-python-zero " + name + ": empty walk does not pass")
    else if nonGlibcPython != [ ] then
      throw ("runtime-python-zero " + name + " install closure names Python: " + badPythonDesc)
    else
      name + "-python-zero";

  mailOk = walkHost "mail-vps" flake.nixosConfigurations.mail-vps;
  destOk = walkHost "surmount-2" flake.nixosConfigurations.surmount-2;

  # Unsigned hydra cargo-1.100.1. Official-dist cargo stays on crane
  # wrap PATH (hdbcm0w9), not dest install.
  hydraCargoStoreHash = "4w7i8bjhf4kmfbf54ll9ch42gzyjw962";

  asString =
    value:
    if value == null then
      ""
    else if builtins.isString value then
      value
    else
      "";

  safeAttrString =
    drv: attr:
    let
      r = builtins.tryEval (asString (drv.${attr} or null));
    in
    if r.success then r.value else "";

  namesHydraCargo =
    drv:
    let
      n = drv.name or "";
      out = builtins.unsafeDiscardStringContext (drv.outPath or "");
    in
    n == "cargo-1.100.1" && lib.hasInfix hydraCargoStoreHash out;

  wrapsHydraCargo =
    drv:
    lib.hasInfix hydraCargoStoreHash (
      safeAttrString drv "postInstall"
      + safeAttrString drv "postFixup"
      + safeAttrString drv "buildCommand"
    );

  destCfg = flake.nixosConfigurations.surmount-2;
  destPkgs = destCfg.pkgs;
  destHydraHits =
    let
      pkgsHits = builtins.filter (drv: namesHydraCargo drv || wrapsHydraCargo drv) [
        destPkgs.cargo
        destPkgs.rustfmt
      ];
      pkgHits = builtins.filter (drv: namesHydraCargo drv || wrapsHydraCargo drv) (
        asDrvs destCfg.config.environment.systemPackages
      );
    in
    pkgsHits ++ pkgHits;
  destHydraNames = lib.unique (map drvLabel destHydraHits);
  destHydraDesc = lib.concatStringsSep ", " destHydraNames;
  destHydraOk =
    if destHydraHits == [ ] then
      "surmount-2-hydra-cargo-zero"
    else
      throw (
        "runtime-python-zero surmount-2 install names hydra cargo-1.100.1: "
        + destHydraDesc
        + " wraps "
        + hydraCargoStoreHash
        + "-cargo-1.100.1"
      );

  destCargo = destPkgs.cargo;
  destRustfmt = destPkgs.rustfmt;
  destRustc = destPkgs.rustc;
  destClippy = destPkgs.clippy;
  destRustfmtNightly =
    let
      r = builtins.tryEval (destRustfmt.override { asNightly = true; });
    in
    if r.success then r.value else destRustfmt;

  destSystemPackages = asDrvs destCfg.config.environment.systemPackages;

  isEmptyStub =
    drv:
    let
      n = drv.name or "";
      p = drv.pname or "";
    in
    lib.hasInfix "empty-directory" n
    || lib.hasInfix "empty-directory" p
    || p == "emptyDirectory"
    || n == "empty-directory";

  hasBinMarker =
    drv: bin:
    let
      main = drv.meta.mainProgram or "";
      blob = safeAttrString drv "installPhase" + safeAttrString drv "buildCommand";
    in
    main == bin || lib.hasInfix ("$out/bin/" + bin) blob || lib.hasInfix ("bin/" + bin) blob;

  destCargoOut = builtins.unsafeDiscardStringContext (destCargo.outPath or "");
  destCargoDesc = destCargo.meta.description or "";
  destRustfmtDesc = destRustfmt.meta.description or "";
  destClippyDesc = destClippy.meta.description or "";
  destRustcName = destRustc.name or "";
  destRustcVersion = destRustc.version or "";

  destCargoReal =
    !isEmptyStub destCargo
    && (destCargo.pname or "") == "cargo"
    && (destCargo.name or "") == "cargo-1.101.0"
    && !lib.hasInfix hydraCargoStoreHash destCargoOut
    && hasBinMarker destCargo "cargo"
    && lib.hasInfix "Official dist cargo 1.101.0" destCargoDesc;

  destRustfmtReal =
    !isEmptyStub destRustfmt
    && (destRustfmt.pname or "") == "rustfmt"
    && (destRustfmt.name or "") == "rustfmt-1.101.0"
    && hasBinMarker destRustfmt "rustfmt"
    && lib.hasInfix "Official dist rustfmt 1.101.0" destRustfmtDesc
    && !isEmptyStub destRustfmtNightly
    && hasBinMarker destRustfmtNightly "rustfmt";

  destRustcReal =
    !isEmptyStub destRustc
    && destRustcVersion == "1.101.0"
    && (destRustcName == "rustc-wrapper-1.101.0" || destRustcName == "rustc-1.101.0")
    && hasBinMarker destRustc "rustc";

  destClippyReal =
    !isEmptyStub destClippy
    && (destClippy.pname or "") == "clippy"
    && (destClippy.name or "") == "clippy-1.101.0"
    && hasBinMarker destClippy "cargo-clippy"
    && lib.hasInfix "Official dist clippy 1.101.0" destClippyDesc;

  destSystemCargoReal = builtins.any (
    drv:
    !isEmptyStub drv
    && (drv.pname or "") == "cargo"
    && (drv.name or "") == "cargo-1.101.0"
    && hasBinMarker drv "cargo"
  ) destSystemPackages;

  destSystemRustfmtReal = builtins.any (
    drv:
    !isEmptyStub drv
    && (drv.pname or "") == "rustfmt"
    && (drv.name or "") == "rustfmt-1.101.0"
    && hasBinMarker drv "rustfmt"
  ) destSystemPackages;

  destSystemRustcReal = builtins.any (
    drv:
    !isEmptyStub drv
    && (drv.version or "") == "1.101.0"
    && ((drv.name or "") == "rustc-wrapper-1.101.0" || (drv.name or "") == "rustc-1.101.0")
  ) destSystemPackages;

  destSystemClippyReal = builtins.any (
    drv: !isEmptyStub drv && (drv.pname or "") == "clippy" && (drv.name or "") == "clippy-1.101.0"
  ) destSystemPackages;

  destToolchainMiss =
    (if isEmptyStub destCargo || isEmptyStub destRustfmt then " empty-directory stub" else "")
    + (if !hasBinMarker destCargo "cargo" then " missing bin/cargo" else "")
    + (if !hasBinMarker destRustfmt "rustfmt" then " missing bin/rustfmt" else "")
    + (
      if !lib.hasInfix "Official dist cargo 1.101.0" destCargoDesc then
        " cargo is not official-dist cargo 1.101.0"
      else
        ""
    )
    + (
      if !lib.hasInfix "Official dist rustfmt 1.101.0" destRustfmtDesc then
        " rustfmt is not official-dist rustfmt 1.101.0"
      else
        ""
    )
    + (
      if destRustcName != "rustc-wrapper-1.101.0" && destRustcName != "rustc-1.101.0" then
        " rustc is not official-dist rustc 1.101.0 wrapRustcWith"
      else
        ""
    )
    + (
      if !lib.hasInfix "Official dist clippy 1.101.0" destClippyDesc then
        " clippy is not official-dist clippy 1.101.0"
      else
        ""
    );

  destToolchainOk =
    if
      destCargoReal
      && destRustfmtReal
      && destRustcReal
      && destClippyReal
      && destSystemCargoReal
      && destSystemRustfmtReal
      && destSystemRustcReal
      && destSystemClippyReal
    then
      "surmount-2-real-cargo-rustfmt"
    else
      throw (
        "runtime-python-zero surmount-2 dest cargo/rustfmt is not real official-dist cargo-1.101.0 / rustfmt-1.101.0: pkgs.cargo="
        + (destCargo.name or "missing")
        + " pkgs.rustfmt="
        + (destRustfmt.name or "missing")
        + " pkgs.rustc="
        + destRustcName
        + " pkgs.clippy="
        + (destClippy.name or "missing")
        + destToolchainMiss
      );
in
mailOk + " " + destOk + " " + destHydraOk + " " + destToolchainOk + " runtime-python-zero-ok"
