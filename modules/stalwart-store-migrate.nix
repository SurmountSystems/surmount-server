# Gate for the Stalwart 0.16 to 1.x store cutover. Default is off.
#
# Why a gate: the live store under surmount.mailDataDir (RocksDB at
# ${mailDataDir}/db) was written by Stalwart 0.16 and Stalwart 1.x refuses it
# ("The data store was created by a Stalwart version prior to 1.0"). Only
# stalwart-migrate (pkgs.stalwart-migrate) turns it into a v1 store, and it
# writes a new, empty directory. This module is the switch that points the
# service at that directory once the final run is done.
#
# cutover = false (default): this module changes nothing about the service.
#   services.stalwart.package stays the live 0.16.27 pin, storePath stays
#   ${mailDataDir}/db, ExecStart is unchanged. Only the stalwart-migrate tool
#   is added to systemPackages so incremental runs can start from the host.
#
# cutover = true: services.stalwart.package becomes the 1.x pin
#   (pkgs.stalwart-mail-v1) and services.stalwart.storePath becomes
#   v1StorePath, so the unit runs the 1.x engine on the migrated store.
#   modules/mail.nix sets storePath with mkDefault, so this assignment wins.
#   Evaluation throws unless acceptSkippedObjects is also true: the operator
#   states that the report of the final run (dropped settings, unreadable
#   0.16 objects) was read. A 0.16 store is never opened by the 1.x engine
#   and the old directory is never touched, so rollback is the previous
#   generation plus the untouched old store.
#
# Operator order for the real cutover (the deploy is the last step, never the
# first; docs/MIGRATION.md has the full runbook):
#   1. Cold backup of the live store, checked with SHA256SUMS.
#   2. stalwart-migrate prepare, then run (incremental, live) as often as
#      wanted. Nothing here changes yet.
#   3. Stop stalwart-mail, run stalwart-migrate run --final into v1StorePath
#      (owner stalwart-mail), then verify.
#   4. Set cutover and acceptSkippedObjects, deploy. The switch starts the 1.x
#      engine on v1StorePath. Set updateRolePermissions for that first
#      deploy only, then remove it.

{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.surmount.stalwartStoreMigrate;
  liveStorePath = "${config.surmount.mailDataDir}/db";
  # stalwart-migrate 1.1.0 writes stores for Stalwart v1.2.3 and newer.
  minV1Version = "1.2.3";
  v1Version = cfg.v1Package.version or "0";
in
{
  options.surmount.stalwartStoreMigrate = {
    cutover = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = ''
        When true, services.stalwart runs v1Package on v1StorePath. Default
        false: the live 0.16 engine keeps the existing store. Evaluation
        throws unless acceptSkippedObjects is also true.
      '';
    };

    acceptSkippedObjects = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = ''
        Explicit accept required before cutover can evaluate. Set it only
        after reading stalwart-migrate report for the final run: the dropped
        settings and the 0.16 objects that were unreadable (and so not
        migrated) are accepted as they are.
      '';
    };

    v1StorePath = lib.mkOption {
      type = lib.types.path;
      default = "${config.surmount.mailDataDir}/db-v1";
      defaultText = lib.literalExpression ''"''${config.surmount.mailDataDir}/db-v1"'';
      description = ''
        Directory of the migrated v1 RocksDB store. It must be the --target
        of the final stalwart-migrate run and must not be the live 0.16
        store. It stays under mailDataDir, which the unit may write and the
        backup paths already cover.
      '';
    };

    v1Package = lib.mkOption {
      type = lib.types.package;
      default = pkgs.stalwart-mail-v1;
      defaultText = lib.literalExpression "pkgs.stalwart-mail-v1";
      description = "Stalwart 1.x engine that runs after cutover.";
    };

    migratePackage = lib.mkOption {
      type = lib.types.package;
      default = pkgs.stalwart-migrate;
      defaultText = lib.literalExpression "pkgs.stalwart-migrate";
      description = "stalwart-migrate, installed on the host for incremental and final runs.";
    };

    updateRolePermissions = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = ''
        Only with cutover. Sets STALWART_UPDATE_ROLE_PERMISSIONS=true so the
        first 1.x start adds the permissions new in the pinned release to the
        default roles (the 1.2.4 upgrade notes ask for this). Remove it after
        that start: the variable is meant for one restart.
      '';
    };

    postgresCutover = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = ''
        When true, services.stalwart.storeType becomes PostgreSql. Requires
        cutover (v1 engine already on). Does not reset storePath, package, or
        the 0.16-to-1.x RocksDB target. Default false: live 1.2.4 on
        surmount-1 gen 85 stays RocksDB. Do not flip cutover here.
      '';
    };
  };

  config = lib.mkMerge [
    {
      environment.systemPackages = [ cfg.migratePackage ];

      # NixOS eval throws from system.build.toplevel via checkAssertWarn,
      # which forces each assertion. The throws are inside these thunks so
      # module collection does not fire them when cutover is off.
      assertions = [
        {
          assertion =
            if cfg.cutover && !cfg.acceptSkippedObjects then
              throw ''
                surmount.stalwartStoreMigrate.cutover refuses to evaluate unless
                surmount.stalwartStoreMigrate.acceptSkippedObjects is true.
                Read the final stalwart-migrate report first: dropped settings
                and unreadable 0.16 objects are not migrated.
              ''
            else
              true;
          message = "surmount.stalwartStoreMigrate.acceptSkippedObjects is required with cutover.";
        }
        {
          assertion = !cfg.cutover || lib.versionAtLeast v1Version minV1Version;
          message = ''
            surmount.stalwartStoreMigrate.v1Package must be Stalwart
            ${minV1Version} or newer (stalwart-migrate 1.1.0 writes stores for
            that release). Found ${v1Version}.
          '';
        }
        {
          assertion = !cfg.cutover || toString cfg.v1StorePath != toString liveStorePath;
          message = ''
            surmount.stalwartStoreMigrate.v1StorePath must differ from the live
            0.16 store (${liveStorePath}). The 1.x engine refuses that store and
            the migration target must be a new directory.
          '';
        }
        {
          assertion = cfg.cutover || !cfg.updateRolePermissions;
          message = "surmount.stalwartStoreMigrate.updateRolePermissions only applies with cutover.";
        }
        {
          assertion = !cfg.postgresCutover || cfg.cutover;
          message = "surmount.stalwartStoreMigrate.postgresCutover requires cutover (v1 engine).";
        }
      ];
    }

    (lib.mkIf cfg.cutover {
      services.stalwart = {
        package = cfg.v1Package;
        extraEnvironment = lib.mkIf cfg.updateRolePermissions {
          STALWART_UPDATE_ROLE_PERMISSIONS = "true";
        };
      };
    })

    # postgresCutover must not reset storePath, package, or backend after
    # the 0.16-to-1.x switch. RocksDB v1 path only while still on RocksDB.
    (lib.mkIf (cfg.cutover && !cfg.postgresCutover) {
      services.stalwart.storePath = cfg.v1StorePath;
    })

    (lib.mkIf cfg.postgresCutover {
      services.stalwart.storeType = "PostgreSql";
    })
  ];
}
