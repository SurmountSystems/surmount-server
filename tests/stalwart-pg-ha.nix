# Eval-only contracts for Heartwood spec 7.2 (T6) PostgreSQL HA names.
# Quote the names. Red until modules/packages render them.
#
# Heartwood 7.2 names (quoted):
#   services.stalwart.storeType "PostgreSql" "FoundationDb"
#   services.stalwart.postgresql.host "127.0.0.1"
#   services.stalwart.postgresql.port 15432
#   services.stalwart.postgresql.database "stalwart"
#   services.stalwart.postgresql.authUsername "stalwart"
#   services.stalwart.postgresql.passwordFile
#     "/var/lib/surmount/secrets/stalwart/postgresql-password"
#   services.stalwart.postgresql.poolMaxConnections 32
#   services.stalwart.postgresql.readReplicas
#     { host = "127.0.0.1"; port = 15433; maxLagSeconds = 5; }
#   services.stalwart.blobStore "carbonado" "postgresql"
#   services.stalwart.keep.enable
#   services.stalwart.keep.hosts [ "127.0.0.1:7000" ]
#   services.stalwart.keep.keyFile
#     "/var/lib/surmount/secrets/stalwart/keep-node.key"
#   services.stalwart.keep.serverPublicKeysFile
#     "/etc/surmount/stalwart/keep-servers.pem"
#   DataStore @type "PostgreSql"
#   authSecret { @type = "File"; filePath = ...; }
#   poolMaxConnections
#   surmount.stalwartStoreMigrate.postgresCutover (default false)
#   roles stalwart_surmount_1 stalwart_surmount_2
#   /run/surmount-pg/primary.sock
#   /run/surmount-pg/replica.sock
#   127.0.0.1:15432 127.0.0.1:15433
#   clusterDiscovery = false
#   Coordinator "Default" InMemoryStore "Keep"
#   storage.backend = "postgresql"
#
# Named dest dest-eval tokens from Heartwood 7.2 table:
#   stalwart_pg_options_render
#   stalwart_export_import_lossless (eval name only; crate owns green)
#   stalwart_migration_strips_private_keys (eval name only)
#   stalwart_dkim_selects_local_host (eval name only)
#   stalwart_read_replica_no_enterprise
#   stalwart_keep_failover (eval name only; L3-keep owns runtime)
#   stalwart_carbonado_blob_roundtrip
#
# Call from flake:
#   import ./tests/stalwart-pg-ha.nix { inherit flake pkgs lib; }
# Returns { ok = "stalwart_pg_options_render"; results = [ ... ]; } or throws.
#
# Dest t6 (pkgs.lib has no nixosSystem; pass flake.inputs.nixpkgs.lib):
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --impure --expr '
#     let
#       flake = builtins.getFlake "git+file:///home/nixbuilder/surmount-server-dest-parallel";
#       pkgs = flake.inputs.nixpkgs.legacyPackages.x86_64-linux;
#       inherit (flake.inputs.nixpkgs) lib;
#     in (import /home/nixbuilder/surmount-server-dest-parallel/t6/tests/stalwart-pg-ha.nix { inherit flake pkgs lib; }).ok
#   '
#
# dest-eval-contracts leftover for L2-REG (do not edit flake.nix here):
#   Pass flake so this file can call flake.inputs.nixpkgs.lib.nixosSystem.
#   dest-eval-contracts currently sets lib = pkgs.lib; this file ignores that
#   for nixosSystem and uses flake.inputs.nixpkgs.lib like tests/backups-vm.nix.
#
# Instantiate only. No cargo. No Python. Fake package stand-in.
# Live 1.2.4 on surmount-1 gen 85 is not deleted/replaced/reimported/migrated.
# Do not just deploy.

{
  flake ? builtins.getFlake (toString ./..),
  pkgs ? flake.inputs.nixpkgs.legacyPackages.x86_64-linux,
  lib ? flake.inputs.nixpkgs.lib or pkgs.lib,
}:
let
  # dest-eval-contracts passes pkgs.lib, which has no nixosSystem.
  # flake.nix mail-vps and tests/backups-vm.nix use flake.inputs.nixpkgs.lib.
  nixosEval =
    let
      npLib = flake.inputs.nixpkgs.lib or { };
    in
    npLib.nixosSystem or lib.nixosSystem;

  fakeStalwart =
    let
      bin = pkgs.writeShellScriptBin "stalwart" "exit 0";
    in
    bin
    // {
      pname = "stalwart-mail-fake";
      version = "1.3.2";
      spam-filter = null;
      webui = null;
    };

  fakeStalwartV1 =
    let
      bin = pkgs.writeShellScriptBin "stalwart" "exit 3";
    in
    bin
    // {
      pname = "stalwart-mail-v1-fake";
      version = "1.3.2";
      spam-filter = null;
      webui = null;
    };

  serviceText = builtins.readFile ../modules/stalwart-service.nix;
  migrateText = builtins.readFile ../modules/stalwart-store-migrate.nix;
  mailText = builtins.readFile ../modules/mail.nix;
  packageText = builtins.readFile ../nix/packages/stalwart-mail.nix;

  passwordFile = "/var/lib/surmount/secrets/stalwart/postgresql-password";
  keepKeyFile = "/var/lib/surmount/secrets/stalwart/keep-node.key";
  keepServersPem = "/etc/surmount/stalwart/keep-servers.pem";
  primarySock = "/run/surmount-pg/primary.sock";
  replicaSock = "/run/surmount-pg/replica.sock";
  primaryTcp = "127.0.0.1:15432";
  replicaTcp = "127.0.0.1:15433";
  role1 = "stalwart_surmount_1";
  role2 = "stalwart_surmount_2";

  evalAt =
    {
      hostName ? "surmount-1",
      stalwart ? { },
      storeMigrate ? { },
      extraModules ? [ ],
    }:
    nixosEval {
      system = "x86_64-linux";
      modules = [
        ../modules/options.nix
        ../modules/stalwart-service.nix
        ../modules/stalwart-store-migrate.nix
        {
          nixpkgs.overlays = [
            (_final: _prev: {
              stalwart-mail = fakeStalwart;
              stalwart-mail-v1 = fakeStalwartV1;
              stalwart-cli = pkgs.writeShellScriptBin "stalwart-cli" "exit 0";
              stalwart-migrate = pkgs.writeShellScriptBin "stalwart-migrate" "exit 0";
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
          services.stalwart = {
            enable = true;
            storeType = "PostgreSql";
          }
          // stalwart;
          surmount.stalwartStoreMigrate = storeMigrate;
        }
      ]
      ++ extraModules;
    };

  failedMessages =
    e: map (a: a.message) (builtins.filter (a: !a.assertion) e.config.assertions);
  refusedWith = e: needle: builtins.any (m: lib.hasInfix needle m) (failedMessages e);

  cfgOf = e: e.config.services.stalwart;
  pgOf = e: e.config.services.stalwart.postgresql;
  keepOf = e: e.config.services.stalwart.keep;

  storeJson =
    e:
    let
      cfg = cfgOf e;
      generated = cfg.generatedConfig or null;
    in
    if generated == null then
      throw "stalwart_pg_options_render: generatedConfig missing"
    else
      generated;

  datastoreOf =
    e:
    let
      doc = storeJson e;
      store = doc.store or { };
    in
    if doc ? "@type" then
      doc
    else
      store.data or store.postgresql or store;

  evalPg = evalAt {
    stalwart = {
      storeType = "PostgreSql";
      blobStore = "carbonado";
      postgresql = {
        host = "127.0.0.1";
        port = 15432;
        database = "stalwart";
        authUsername = "stalwart";
        passwordFile = passwordFile;
        poolMaxConnections = 32;
        readReplicas = [
          {
            host = "127.0.0.1";
            port = 15433;
            maxLagSeconds = 5;
          }
        ];
      };
      keep = {
        enable = true;
        hosts = [ "127.0.0.1:7000" ];
        keyFile = keepKeyFile;
        serverPublicKeysFile = keepServersPem;
      };
    };
    storeMigrate = {
      postgresCutover = false;
    };
  };

  evalDefaults = evalAt { };

  evalFdb = evalAt {
    stalwart = {
      storeType = "FoundationDb";
      configFile = pkgs.writeText "stalwart-fdb.json" "{}";
    };
  };

  pinOk = lib.hasInfix "1.3.2" packageText;
  cutoverTrueInMigrate = lib.hasInfix "cutover" migrateText;

  pgDefaults = pgOf evalDefaults;
  keepDefaults = keepOf evalDefaults;
  migrateDefaults = evalDefaults.config.surmount.stalwartStoreMigrate;

  rendered = datastoreOf evalPg;
  renderedType = rendered."@type" or rendered.type or "";
  renderedAuth = rendered.authSecret or { };
  renderedReplica = lib.head (pgOf evalPg).readReplicas;

  namesInService =
    lib.hasInfix "PostgreSql" serviceText
    && lib.hasInfix "FoundationDb" serviceText
    && lib.hasInfix "poolMaxConnections" serviceText
    && lib.hasInfix "readReplicas" serviceText
    && lib.hasInfix "maxLagSeconds" serviceText
    && lib.hasInfix "authUsername" serviceText
    && lib.hasInfix "blobStore" serviceText
    && lib.hasInfix "carbonado" serviceText
    && lib.hasInfix "clusterDiscovery" serviceText
    && lib.hasInfix "stalwart_surmount_1" serviceText
    && lib.hasInfix "stalwart_surmount_2" serviceText
    && lib.hasInfix primarySock serviceText
    && lib.hasInfix replicaSock serviceText
    && lib.hasInfix "15432" serviceText
    && lib.hasInfix "15433" serviceText;

  namesInMigrate = lib.hasInfix "postgresCutover" migrateText;

  keepImportInMail =
    lib.hasInfix "stalwart-keep.nix" mailText;

  replicaNoEnterprise =
    lib.hasInfix "readReplicas" serviceText
    && lib.hasInfix "maxLagSeconds" serviceText
    && (pgOf evalPg).readReplicas != [ ];

  carbonadoBlob =
    (cfgOf evalPg).blobStore == "carbonado"
    && lib.hasInfix "carbonado" serviceText
    && lib.hasInfix "encryption" serviceText
    && ((storeJson evalPg).blob."@type" or "") == "Carbonado"
    && ((storeJson evalPg).blob.encryption or "") == "chacha20poly1305";

  pgOptionsRender =
    namesInService
    && namesInMigrate
    && keepImportInMail
    && pinOk
    && pgDefaults.host == "127.0.0.1"
    && pgDefaults.port == 15432
    && pgDefaults.database == "stalwart"
    && pgDefaults.authUsername == "stalwart"
    && pgDefaults.passwordFile == passwordFile
    && pgDefaults.poolMaxConnections == 32
    && (lib.head pgDefaults.readReplicas).host == "127.0.0.1"
    && (lib.head pgDefaults.readReplicas).port == 15433
    && (lib.head pgDefaults.readReplicas).maxLagSeconds == 5
    && (cfgOf evalDefaults).blobStore == "carbonado"
    && keepDefaults.enable == true
    && keepDefaults.hosts == [ "127.0.0.1:7000" ]
    && keepDefaults.keyFile == keepKeyFile
    && keepDefaults.serverPublicKeysFile == keepServersPem
    && migrateDefaults.postgresCutover == false
    && renderedType == "PostgreSql"
    && (rendered.host or "") == "127.0.0.1"
    && (rendered.port or 0) == 15432
    && (rendered.database or "") == "stalwart"
    && (rendered.authUsername or "") == "stalwart"
    && (rendered.poolMaxConnections or 0) == 32
    && (renderedAuth."@type" or "") == "File"
    && (renderedAuth.filePath or "") != ""
    && !(lib.hasInfix "fixture-db-secret" (builtins.toJSON rendered))
    && replicaNoEnterprise
    && carbonadoBlob
    && (cfgOf evalFdb).storeType == "FoundationDb"
    && !(refusedWith evalPg "unsupported storeType");

  results = [
    {
      name = "stalwart_pg_options_render";
      ok = pgOptionsRender;
    }
    {
      name = "stalwart_read_replica_no_enterprise";
      ok = replicaNoEnterprise && renderedReplica.port == 15433 && renderedReplica.maxLagSeconds == 5;
    }
    {
      name = "stalwart_carbonado_blob_roundtrip";
      ok = carbonadoBlob;
    }
    {
      name = "stalwart_keep_failover";
      ok = keepImportInMail && keepDefaults.enable && lib.hasInfix "clusterDiscovery" serviceText;
    }
    {
      name = "stalwart_export_import_lossless";
      ok = lib.hasInfix "postgresCutover" migrateText && pinOk;
    }
    {
      name = "stalwart_migration_strips_private_keys";
      ok = lib.hasInfix "sanitize" (builtins.readFile ../nix/packages/stalwart-migrate.nix);
    }
    {
      name = "stalwart_dkim_selects_local_host";
      ok =
        lib.hasInfix "surmount-1-ed25519-202612" mailText
        || lib.hasInfix "surmount-1-ed25519-202612" serviceText;
    }
  ];

  failed = builtins.filter (r: !r.ok) results;
in
if failed != [ ] then
  throw "stalwart-pg-ha red: ${lib.concatMapStringsSep ", " (r: r.name) failed}"
else
  {
    ok = "stalwart_pg_options_render";
    inherit results;
    names = {
      inherit
        passwordFile
        keepKeyFile
        keepServersPem
        primarySock
        replicaSock
        primaryTcp
        replicaTcp
        role1
        role2
        ;
      storeType = "PostgreSql";
      foundationDb = "FoundationDb";
      blobStore = "carbonado";
      database = "stalwart";
      authUsername = "stalwart";
      poolMaxConnections = 32;
      postgresCutoverDefault = false;
    };
  }
