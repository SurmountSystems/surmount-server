# Dest-eval: dest runtime names no shared-mime-info, hicolor-icon-theme,
# sound-theme-freedesktop, python3 (including python3Minimal), ghc, or
# haskell. Walk dest environment.systemPackages, environment.defaultPackages,
# system.path, and systemd service path. Match names after stripping
# /nix/store/<32-char-hash>-. No python3Minimal exception. glibc may use
# python3-minimal only at build time; this dest-eval does not walk
# nativeBuildInputs. Does not instantiate dest system.build.toplevel.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 build .#checks.x86_64-linux.dest-eval-contracts
#
# Instantiate only. Do not nix build dest ci. Do not just deploy.
{
  flake ? builtins.getFlake (toString ./..),
}:
let
  inherit (flake.inputs.nixpkgs) lib;
  dest = flake.nixosConfigurations.surmount-2;

  forbiddenMarks = [
    "shared-mime-info"
    "hicolor-icon-theme"
    "sound-theme-freedesktop"
    "python3"
    "ghc"
    "haskell"
  ];

  # Strip /nix/store/<32-char-hash>- before matching names.
  stripStorePrefix =
    text:
    let
      m = builtins.match "/nix/store/[0-9a-z]{32}-(.*)" text;
    in
    if m == null then text else builtins.head m;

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

  drvNameBits =
    drv:
    let
      n = stripStorePrefix (drv.name or "");
      p = stripStorePrefix (drv.pname or "");
      outTry = builtins.tryEval (
        stripStorePrefix (builtins.unsafeDiscardStringContext (drv.outPath or ""))
      );
      out = if outTry.success then outTry.value else "";
    in
    lib.filter (s: s != "") (
      [
        n
        p
      ]
      ++ lib.optional (out != "" && out != n && out != p) out
    );

  isForbiddenName = name: builtins.any (mark: lib.hasInfix mark name) forbiddenMarks;

  rootsFor =
    cfg:
    let
      pathDrv = cfg.config.system.path;
    in
    lib.concatLists [
      (asDrvs cfg.config.environment.systemPackages)
      (asDrvs (cfg.config.environment.defaultPackages or [ ]))
      (asDrvs pathDrv)
      (asDrvs (pathDrv.paths or [ ]))
      (asDrvs (lib.concatMap (svc: svc.path or [ ]) (builtins.attrValues cfg.config.systemd.services)))
    ];

  forbiddenHitsFrom =
    roots: lib.unique (builtins.filter isForbiddenName (lib.concatMap drvNameBits roots));

  forbiddenHits = cfg: forbiddenHitsFrom (rootsFor cfg);

  assertClean =
    name: cfg:
    let
      roots = rootsFor cfg;
      hits = forbiddenHitsFrom roots;
    in
    if roots == [ ] then
      throw ("runtime-headless-zero " + name + ": empty walk does not pass")
    else if hits != [ ] then
      throw ("runtime-headless-zero " + name + " names " + lib.concatStringsSep ", " hits)
    else
      true;

  destFixture =
    extra:
    lib.nixosSystem {
      system = "x86_64-linux";
      modules = [
        (
          { pkgs, ... }:
          {
            nixpkgs.hostPlatform = "x86_64-linux";
            system.stateVersion = "26.05";
            networking.hostName = "surmount-2";
            fileSystems."/" = {
              device = "nodev";
              fsType = "ext4";
            };
            boot.loader.grub.enable = false;
            documentation.enable = false;
            environment.defaultPackages = lib.mkForce [ ];
            xdg.mime.enable = false;
            xdg.icons.enable = false;
            xdg.sounds.enable = false;
            environment.systemPackages = extra pkgs;
          }
        )
      ];
    };

  pythonInjected = destFixture (pkgs: [ pkgs.python3 ]);
  ghcInjected = destFixture (pkgs: [ pkgs.ghc ]);
  mimeInjected = destFixture (pkgs: [ pkgs.shared-mime-info ]);

  mustThrowNaming =
    fixtureName: mark: cfg:
    let
      hits = forbiddenHits cfg;
      r = builtins.tryEval (assertClean fixtureName cfg);
    in
    if r.success then
      throw ("runtime-headless-zero: dest-eval of injected " + fixtureName + " must throw")
    else if !(builtins.any (n: lib.hasInfix mark n) hits) then
      throw ("runtime-headless-zero: dest-eval of injected " + fixtureName + " must throw naming " + mark)
    else
      true;

  runtime_headless_zero_ok_clean_dest = assertClean "surmount-2" dest;
  runtime_headless_zero_throws_on_injected_python3 =
    mustThrowNaming "python3" "python3"
      pythonInjected;
  runtime_headless_zero_throws_on_injected_ghc = mustThrowNaming "ghc" "ghc" ghcInjected;
  runtime_headless_zero_throws_on_injected_shared_mime_info =
    mustThrowNaming "shared-mime-info" "shared-mime-info"
      mimeInjected;
in
assert runtime_headless_zero_ok_clean_dest;
assert runtime_headless_zero_throws_on_injected_python3;
assert runtime_headless_zero_throws_on_injected_ghc;
assert runtime_headless_zero_throws_on_injected_shared_mime_info;
"runtime-headless-zero-ok"
