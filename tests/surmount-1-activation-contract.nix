# Dest mill instantiate-only dest-eval of mail-vps activation (SER-37).
# Named dest dest-eval tokens:
#   surmount-1-management-ui-no-pg-namespace
#   surmount-1-arti-uid-tmpfiles-z
# Postgres is off (mail-vps default). Unset SURMOUNT_STORAGE_BACKEND is not
# JSON (ConnectConfig::from_env defaults to Postgresql). A `-` prefix on
# /run/postgresql alone is not enough. Do not mill dest sqlite. Do not
# nix build. Do not realize mail-vps etc/toplevel.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/surmount-1-activation-contract.nix
let
  flake = builtins.getFlake (toString ./..);
  pkgs = flake.inputs.nixpkgs.legacyPackages.x86_64-linux;
  lib = flake.inputs.nixpkgs.lib;
  baseLib = if builtins.isAttrs lib then lib else import (flake.inputs.nixpkgs + "/lib");
  resolvedNixosSystem =
    if baseLib ? nixosSystem then
      baseLib.nixosSystem
    else
      args:
      import (flake.inputs.nixpkgs + "/nixos/lib/eval-config.nix") (
        {
          lib = baseLib;
          system = args.system or null;
        }
        // args
      );
  evalLib = if baseLib ? nixosSystem then baseLib else baseLib // { nixosSystem = resolvedNixosSystem; };

  fakeUi = pkgs.writeText "surmount-management-ui-fake" "";

  evalMail =
    extra:
    evalLib.nixosSystem {
      system = "x86_64-linux";
      specialArgs = {
        specialArgs = { };
      };
      modules = [
        ../modules/options.nix
        ../modules/management-ui.nix
        ../modules/arti-hidden-service.nix
        {
          nixpkgs.overlays = [
            (_final: prev: {
              surmount-management-ui = fakeUi;
            })
          ];
          system.stateVersion = "26.05";
          networking.hostName = "surmount-1-activation-dest-eval";
          fileSystems."/" = {
            device = "nodev";
            fsType = "ext4";
          };
          boot.loader.grub.enable = false;
          users.groups.nixbuilder = { };
          users.users.nixbuilder = {
            isNormalUser = true;
            group = "nixbuilder";
          };
          surmount.enable = true;
          surmount.managementUi.package = fakeUi;
          surmount.artiHiddenService.enable = true;
        }
        { surmount = extra; }
      ];
    };

  on = evalMail { };
  cfg = on.config;
  pgOn = cfg.services.postgresql.enable or false;
  svc = cfg.systemd.services.surmount-management-ui or { };
  sc = svc.serviceConfig or { };
  after = svc.after or [ ];
  wants = svc.wants or [ ];
  extraGroups = cfg.users.users.surmount-ui.extraGroups or [ ];
  envRaw = sc.Environment or [ ];
  envList = if builtins.isList envRaw then envRaw else [ (toString envRaw) ];
  envBlob = builtins.concatStringsSep "\n" envList;
  pathTokens =
    v:
    let
      asList = if builtins.isList v then v else [ v ];
      asStr = builtins.replaceStrings [ "\n" ] [ " " ] (
        builtins.concatStringsSep " " (map toString asList)
      );
    in
    builtins.filter (p: p != "") (evalLib.splitString " " asStr);
  roRaw = sc.ReadOnlyPaths or [ ];
  roList = pathTokens roRaw;
  roBlob = builtins.concatStringsSep " " roList;
  unprefixedPg = builtins.filter (p: p == "/run/postgresql" || p == "/run/postgresql/") roList;
  artiUser = cfg.users.users.arti or { };
  artiGroup = cfg.users.groups.arti or { };
  artiUid = artiUser.uid or null;
  artiGid = artiGroup.gid or null;
  tmpfiles = cfg.systemd.tmpfiles.rules or [ ];
  zSecrets = builtins.filter (r: builtins.match "Z /var/lib/surmount/secrets/arti .*" r != null) tmpfiles;
  zState = builtins.filter (r: builtins.match "Z /var/lib/surmount/arti .*" r != null) tmpfiles;
  zOnion = builtins.filter (
    r: builtins.match "Z /run/surmount-secrets/arti/onion-service .*" r != null
  ) tmpfiles;
  zSecretsExact = builtins.elem "Z /var/lib/surmount/secrets/arti 0750 arti arti -" tmpfiles;
in
if !(cfg.systemd.services ? surmount-management-ui) then
  throw "surmount-1-activation: surmount-management-ui.service must exist"
else if pgOn then
  throw "surmount-1-activation: dest-eval must keep services.postgresql.enable off (mail-vps default)"
else if unprefixedPg != [ ] then
  throw (
    "surmount-1-activation: ReadOnlyPaths must not quote unprefixed /run/postgresql when postgres is off; got: "
    + roBlob
  )
else if !(evalLib.hasInfix "SURMOUNT_STORAGE_BACKEND=json" envBlob) then
  throw "surmount-1-activation: Environment must emit SURMOUNT_STORAGE_BACKEND=json when postgres is off"
else if evalLib.hasInfix "SURMOUNT_STORAGE_BACKEND=postgresql" envBlob then
  throw "surmount-1-activation: Environment must not emit SURMOUNT_STORAGE_BACKEND=postgresql when postgres is off"
else if evalLib.hasInfix "SURMOUNT_DATABASE_SOCKET=" envBlob then
  throw "surmount-1-activation: Environment must omit SURMOUNT_DATABASE_SOCKET when postgres is off"
else if evalLib.hasInfix "DATABASE_URL=" envBlob then
  throw "surmount-1-activation: Environment must omit DATABASE_URL when postgres is off"
else if builtins.elem "postgresql.service" after then
  throw "surmount-1-activation: after= must omit postgresql.service when postgres is off"
else if builtins.elem "postgresql.service" wants then
  throw "surmount-1-activation: wants= must omit postgresql.service when postgres is off"
else if builtins.elem "surmount-arti" extraGroups then
  throw "surmount-1-activation: extraGroups must not include surmount-arti"
else if !(builtins.elem "arti" extraGroups) then
  throw "surmount-1-activation: extraGroups must include arti when artiHiddenService.enable"
else if builtins.elem "postgres" extraGroups then
  throw "surmount-1-activation: extraGroups must omit postgres when postgres is off"
else if !(cfg.users.users ? arti) then
  throw "surmount-1-activation: users.users.arti must exist when artiHiddenService.enable"
else if artiUid != 994 then
  throw (
    "surmount-1-activation: users.users.arti.uid must be 994; got: "
    + (if artiUid == null then "null" else toString artiUid)
  )
else if artiGid != 992 then
  throw (
    "surmount-1-activation: users.groups.arti.gid must be 992; got: "
    + (if artiGid == null then "null" else toString artiGid)
  )
else if !zSecretsExact then
  throw (
    "surmount-1-activation: systemd.tmpfiles.rules must include Z /var/lib/surmount/secrets/arti 0750 arti arti -; got: "
    + builtins.concatStringsSep " | " zSecrets
  )
else if zState == [ ] then
  throw "surmount-1-activation: systemd.tmpfiles.rules must include Z /var/lib/surmount/arti 0750 arti arti -"
else if zOnion == [ ] then
  throw "surmount-1-activation: systemd.tmpfiles.rules must include Z /run/surmount-secrets/arti/onion-service 0750 arti arti -"
else
  ''
    surmount-1-management-ui-no-pg-namespace
    ReadOnlyPaths=${roBlob}
    SURMOUNT_STORAGE_BACKEND=json
    extraGroups=${builtins.concatStringsSep "," extraGroups}
    surmount-1-arti-uid-tmpfiles-z
    uid=${toString artiUid} gid=${toString artiGid}
    ${builtins.concatStringsSep "\n" zSecrets}
    ${builtins.concatStringsSep "\n" zState}
    ${builtins.concatStringsSep "\n" zOnion}
  ''
