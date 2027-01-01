# Eval-only contracts for Heartwood spec 7.6 (T10) that belong to the Nix
# module and package: PostgreSQL when enabled, DATABASE_URL never in the
# Nix store, per-host token keys (never copy rsa_key between hosts).
#
# Named dest dest-eval tokens:
#   vaultwarden_enabled_requires_postgres
#   vaultwarden_database_url_not_in_store
#   vaultwarden_per_host_tokens
#   vaultwarden_package_pin
#
# Crate test vaultwarden_sqlite_migration_types belongs to L3-migrate
# (crates/surmount-vaultwarden-migrate). Runtime test
# vaultwarden_attachment_failover belongs to L3-fork (SurmountSystems/vaultwarden
# Carbonado adapter). This file does not claim those two green.
#
# Call from flake (T13):
#   import ./tests/vaultwarden-pg.nix { inherit flake pkgs lib; }
# Returns { ok = "vaultwarden_..."; results = [ ... ]; } or throws.
#
# Dest t10 (pkgs.lib has no nixosSystem; pass flake.inputs.nixpkgs.lib):
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --impure --expr '
#     let
#       flake = builtins.getFlake "git+file:///home/nixbuilder/surmount-server-dest-parallel";
#       pkgs = flake.inputs.nixpkgs.legacyPackages.x86_64-linux;
#       inherit (flake.inputs.nixpkgs) lib;
#     in (import /home/nixbuilder/surmount-server-dest-parallel/t10/tests/vaultwarden-pg.nix { inherit flake pkgs lib; }).ok
#   '
#
# Instantiate only. No cargo. No Python. Fake package stand-in (eval strings only).
# Dest-eval imports nix/packages/vaultwarden.nix with `{ inherit lib; }`
# (no rustPlatform) so the pin attrset is returned, not a derivation.
# Default Vaultwarden stays disabled. Do not just deploy.

{
  flake ? builtins.getFlake (toString ./..),
  pkgs ? flake.inputs.nixpkgs.legacyPackages.x86_64-linux,
  lib ? flake.inputs.nixpkgs.lib or pkgs.lib,
}:
let
  # dest-eval-contracts may pass pkgs.lib, which has no nixosSystem.
  # flake.nix mail-vps and tests/backups-vm.nix use flake.inputs.nixpkgs.lib.
  nixosEval =
    let
      npLib = flake.inputs.nixpkgs.lib or { };
    in
    npLib.nixosSystem or lib.nixosSystem;

  # Stock nixos vaultwarden uses lib.getExe (needs meta.mainProgram).
  fakeBin = pkgs.writeText "vaultwarden-fake" "";
  fakeVw = fakeBin // {
    pname = "vaultwarden-fake";
    override = _: fakeVw;
    webvault = pkgs.writeTextDir "share/vaultwarden/vault/index.html" "ok";
    meta = (fakeBin.meta or { }) // {
      mainProgram = "vaultwarden";
    };
  };

  moduleText = builtins.readFile ../modules/vaultwarden.nix;
  packagePath = ../nix/packages/vaultwarden.nix;
  packageText =
    if builtins.pathExists packagePath then builtins.readFile packagePath else "";
  # Dest-eval contract: `{ inherit lib; }` returns the pin, not buildRustPackage.
  packagePin = import packagePath { inherit lib; };
  packageFnArgs = builtins.functionArgs (import packagePath);

  adminEnv = "/var/lib/surmount/secrets/vaultwarden/admin.env";
  databaseEnv = "/var/lib/surmount/secrets/vaultwarden/database.env";
  storeKey = "/nix/store/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-rsa_key";
  sharedRsa = "/var/lib/vaultwarden/rsa_key";
  host1Key = "/var/lib/surmount/secrets/vaultwarden/surmount-1/rsa_key";
  host2Key = "/var/lib/surmount/secrets/vaultwarden/surmount-2/rsa_key";
  fixtureUrl = "postgres://vaultwarden:fixture-db-secret-not-for-store@127.0.0.1:15432/vaultwarden";

  publicKeys = {
    surmount-1 = "surmount-1-token-public-placeholder";
    surmount-2 = "surmount-2-token-public-placeholder";
  };

  enabledBase = {
    enable = true;
    adminTokenEnvFile = adminEnv;
    dbBackend = "postgresql";
    databaseUrlEnvFile = databaseEnv;
    tokenSigningKeyId = "surmount-1";
    tokenSigningPrivateKeyPath = host1Key;
    tokenSigningPublicKeys = publicKeys;
  };

  evalAt =
    {
      hostName ? "surmount-1",
      vaultwarden ? { },
      extraModules ? [ ],
    }:
    nixosEval {
      system = "x86_64-linux";
      modules = [
        ../modules/options.nix
        ../modules/vaultwarden.nix
        {
          nixpkgs.overlays = [
            (_final: _prev: {
              vaultwarden = fakeVw;
            })
          ];
          system.stateVersion = "26.05";
          networking.hostName = hostName;
          fileSystems."/" = {
            device = "nodev";
            fsType = "ext4";
          };
          boot.loader.grub.enable = false;
          surmount.enable = true;
          surmount.vaultwarden = vaultwarden;
        }
      ]
      ++ extraModules;
    };

  evalVw = vaultwarden: evalAt { inherit vaultwarden; };

  failedMessages =
    e: map (a: a.message) (builtins.filter (a: !a.assertion) e.config.assertions);
  refusedWith = e: needle: builtins.any (m: lib.hasInfix needle m) (failedMessages e);

  envOf =
    e:
    let
      u = e.config.systemd.services.vaultwarden or { };
      sc = u.serviceConfig.Environment or [ ];
      scList = if builtins.isList sc then sc else [ sc ];
      envAttrs = u.environment or { };
      fromAttrs = lib.mapAttrsToList (k: v: "${k}=${toString v}") envAttrs;
    in
    lib.concatStringsSep "\n" (scList ++ fromAttrs);

  envFilesOf =
    e:
    let
      v = e.config.services.vaultwarden.environmentFile or [ ];
    in
    if builtins.isList v then v else [ v ];

  conditionPathsOf =
    e:
    let
      v = (e.config.systemd.services.vaultwarden.unitConfig.ConditionPathExists or [ ]);
    in
    if builtins.isList v then v else [ v ];

  etcTextOf =
    e: name:
    let
      entry = e.config.environment.etc.${name} or null;
    in
    if entry == null then
      ""
    else if (entry.text or null) != null then
      entry.text
    else
      "";

  hasInfixCI =
    needle: haystack: lib.hasInfix (lib.toLower needle) (lib.toLower haystack);

  off = evalVw { };

  sqliteOn = evalVw {
    enable = true;
    adminTokenEnvFile = adminEnv;
    dbBackend = "sqlite";
  };

  mysqlOn = evalVw {
    enable = true;
    adminTokenEnvFile = adminEnv;
    dbBackend = "mysql";
  };

  pgOn = evalAt {
    hostName = "surmount-1";
    vaultwarden = enabledBase;
  };

  pgOnHost2 = evalAt {
    hostName = "surmount-2";
    vaultwarden = enabledBase // {
      tokenSigningKeyId = "surmount-2";
      tokenSigningPrivateKeyPath = host2Key;
    };
  };

  urlInConfig = evalVw (
    enabledBase
    // {
      extraConfig.DATABASE_URL = fixtureUrl;
    }
  );

  storePrivate = evalVw (
    enabledBase
    // {
      tokenSigningPrivateKeyPath = storeKey;
    }
  );

  sharedPrivate = evalVw (
    enabledBase
    // {
      tokenSigningPrivateKeyPath = sharedRsa;
    }
  );

  missingDatabase = evalVw (
    enabledBase
    // {
      databaseUrlEnvFile = "";
    }
  );

  vaultwarden_enabled_requires_postgres =
    let
      pkgHasPg = lib.hasInfix "postgresql" packageText;
    in
    assert off.config.surmount.vaultwarden.enable == false;
    assert (off.config.services.vaultwarden.enable or false) == false;
    assert off.config.surmount.vaultwarden.dbBackend == "sqlite";
    assert !(off.config.systemd.services ? vaultwarden)
      || (off.config.systemd.services.vaultwarden.enable or true) == false
      || failedMessages off != [ ];
    assert refusedWith sqliteOn "postgresql";
    assert refusedWith mysqlOn "postgresql";
    assert failedMessages pgOn == [ ];
    assert pgOn.config.services.vaultwarden.enable == true;
    assert pgOn.config.services.vaultwarden.dbBackend == "postgresql";
    assert pgOn.config.services.vaultwarden.configurePostgres == false;
    assert pkgHasPg;
    assert lib.hasInfix "dbBackend" moduleText;
    assert lib.hasInfix "postgresql" moduleText;
    assert !(lib.hasInfix "python3" (lib.toLower moduleText));
    assert !(lib.hasInfix "python3" (lib.toLower packageText));
    assert packagePin.rev != null;
    assert packagePin.doCheck == true;
    assert packagePin.rustcVersion == "1.101.0";
    assert packagePin.src != null;
    assert packagePin.src != "";
    "vaultwarden_enabled_requires_postgres";

  vaultwarden_database_url_not_in_store =
    let
      cfgJson = builtins.toJSON (pgOn.config.services.vaultwarden.config or { });
      envBlob = envOf pgOn;
      notes = etcTextOf pgOn "surmount/vaultwarden-notes";
      files = envFilesOf pgOn;
      cond = conditionPathsOf pgOn;
      extraUrl = refusedWith urlInConfig "DATABASE_URL";
    in
    assert extraUrl;
    assert refusedWith missingDatabase "databaseUrlEnvFile";
    assert !(pgOn.config.services.vaultwarden.config ? DATABASE_URL)
      || (pgOn.config.services.vaultwarden.config.DATABASE_URL or null) == null;
    assert !(lib.hasInfix "DATABASE_URL=" cfgJson);
    assert !(lib.hasInfix fixtureUrl cfgJson);
    assert !(lib.hasInfix fixtureUrl envBlob);
    assert !(lib.hasInfix fixtureUrl notes);
    assert !(lib.hasInfix "fixture-db-secret-not-for-store" (cfgJson + envBlob + notes));
    assert builtins.elem databaseEnv files;
    assert builtins.elem adminEnv files;
    assert builtins.elem databaseEnv cond;
    assert !(lib.hasPrefix "/nix/store/" databaseEnv);
    assert lib.hasInfix "DATABASE_URL" moduleText;
    assert lib.hasInfix "forbiddenStoreConfigKeys" moduleText;
    "vaultwarden_database_url_not_in_store";

  vaultwarden_per_host_tokens =
    let
      env1 = envOf pgOn;
      env2 = envOf pgOnHost2;
      pubs = etcTextOf pgOn "surmount/vaultwarden-token-public-keys.json";
      key1 = pgOn.config.systemd.services.vaultwarden.environment.RSA_KEY_FILENAME or "";
      key2 = pgOnHost2.config.systemd.services.vaultwarden.environment.RSA_KEY_FILENAME or "";
      id1 = pgOn.config.systemd.services.vaultwarden.environment.SURMOUNT_TOKEN_KEY_ID or "";
      id2 = pgOnHost2.config.systemd.services.vaultwarden.environment.SURMOUNT_TOKEN_KEY_ID or "";
    in
    assert refusedWith storePrivate "/nix/store";
    assert refusedWith sharedPrivate "rsa_key";
    assert failedMessages pgOn == [ ];
    assert failedMessages pgOnHost2 == [ ];
    assert key1 == host1Key;
    assert key2 == host2Key;
    assert key1 != key2;
    assert id1 == "surmount-1";
    assert id2 == "surmount-2";
    assert lib.hasInfix "surmount-1" pubs;
    assert lib.hasInfix "surmount-2" pubs;
    assert !(hasInfixCI "BEGIN PRIVATE" pubs);
    assert !(hasInfixCI "PRIVATE KEY" pubs);
    assert !(lib.hasInfix sharedRsa env1);
    assert !(lib.hasInfix sharedRsa env2);
    assert !(lib.hasInfix storeKey env1);
    assert builtins.elem host1Key (conditionPathsOf pgOn);
    assert builtins.elem host2Key (conditionPathsOf pgOnHost2);
    assert lib.hasInfix "SurmountSystems/vaultwarden" packageText;
    assert lib.hasInfix "1.101.0" packageText;
    assert lib.hasInfix "rsa_key" moduleText;
    assert lib.hasInfix "tokenSigning" moduleText;
    assert !(lib.hasInfix "pgloader" (lib.toLower (moduleText + packageText)));
    "vaultwarden_per_host_tokens";

  # Pin dest-eval: import with `{ inherit lib; }` (no rustPlatform).
  # vaultwarden_attachment_failover stays dest fork cargo, not this eval.
  vaultwarden_package_pin =
    assert builtins.pathExists packagePath;
    assert lib.hasInfix "SurmountSystems/vaultwarden" packageText;
    assert lib.hasInfix "1.101.0" packageText;
    assert lib.hasInfix "postgresql" packageText;
    assert lib.hasInfix "wrapRustcWith" packageText;
    assert !(lib.hasInfix "python3" (lib.toLower packageText));
    assert packageFnArgs.lib == false;
    assert packageFnArgs.rustPlatform or false;
    assert !(packagePin ? type && packagePin.type == "derivation");
    assert packagePin.rev != null;
    assert builtins.isString packagePin.rev;
    assert builtins.stringLength packagePin.rev == 40;
    assert packagePin.rev == "7a10c27a9591567906f90071b7bf0f6370a3a64f";
    assert packagePin.vaultwarden.rev == packagePin.rev;
    assert packagePin.doCheck == true;
    assert packagePin.rustcVersion == "1.101.0";
    assert packagePin.wrapRustcWith == "1.101.0";
    assert packagePin.src != null;
    assert packagePin.src != "";
    assert lib.hasInfix "forks/vaultwarden" (toString packagePin.src);
    assert packagePin.cargoLock != null;
    assert lib.hasInfix "Cargo.lock" (toString packagePin.cargoLock);
    assert packagePin.dbBackend == "postgresql";
    assert packagePin.features == [ "postgresql" ];
    assert packagePin.pythonInterpreter == false;
    assert packagePin.cargoTestFilter == "vaultwarden_";
    assert packageFnArgs.makeWrapper or false;
    assert packageFnArgs.cmake or false;
    assert packagePin.carbonadoHostLocal.root == "/var/lib/vaultwarden/carbonado";
    assert packagePin.carbonadoHostLocal.masterFile == "/var/lib/vaultwarden/carbonado-master";
    assert packagePin.carbonadoHostLocal.envRoot == "SURMOUNT_CARBONADO_ROOT";
    assert packagePin.carbonadoHostLocal.envMasterFile == "SURMOUNT_CARBONADO_MASTER_FILE";
    assert lib.hasInfix "SURMOUNT_CARBONADO_ROOT" packageText;
    assert lib.hasInfix "SURMOUNT_CARBONADO_MASTER_FILE" packageText;
    assert lib.hasInfix "SURMOUNT_CARBONADO_ROOT" moduleText;
    assert lib.hasInfix "SURMOUNT_CARBONADO_MASTER_FILE" moduleText;
    assert !(lib.hasInfix "SURMOUNT_CARBONADO_MASTER=" moduleText);
    assert lib.hasInfix "/var/lib/vaultwarden/carbonado" packageText;
    assert lib.hasInfix "/var/lib/vaultwarden/carbonado-master" packageText;
    assert lib.hasInfix "wrapProgram" packageText;
    assert !(lib.hasInfix "SURMOUNT_CARBONADO_MASTER=" packageText);
    "vaultwarden_package_pin";

  results = [
    vaultwarden_enabled_requires_postgres
    vaultwarden_database_url_not_in_store
    vaultwarden_per_host_tokens
    vaultwarden_package_pin
  ];
in
{
  inherit results;
  ok = lib.concatStringsSep " " results;
}
