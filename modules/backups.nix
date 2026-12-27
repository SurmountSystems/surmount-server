# restic backup skeleton for mail store + optional site data, plus
# PostgreSQL PITR through surmount-backup. Restic stays disabled until
# surmount.backups.repository and passwordFile are set. PITR is a
# separate opt-in (surmount.backups.pitr.enable) and does not wait on a
# replica. WAL archive stays on when replication is off. One-time restore
# drills are operator-run; nothing destructive here. Restore procedure:
# docs/BACKUPS-HA.md.
#
# Historical /mnt/hdd/backups/stalwart-mail (including 2026-12-12) is
# never a restic, WAL, prune, or PITR destination. The cold Stalwart
# tool is a different crate; this module does not retarget it.

{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.surmount;
  backups = cfg.backups;
  inherit (lib)
    mkEnableOption
    mkIf
    mkMerge
    mkOption
    mkDefault
    types
    literalExpression
    optional
    optionalAttrs
    ;
  backupsOn =
    cfg.enable && backups.enable && backups.repository != "" && backups.passwordFile != "";
  pitrOn = cfg.enable && backups.pitr.enable;
  pitrWired = pitrOn && backups.package != null;
  historicalStalwartParent = "/mnt/hdd/backups/stalwart-mail";
  carbonadoStageDir = "/var/lib/surmount-backup/carbonado-stage";
  resticCacheDir = "/var/lib/surmount-backup/restic-cache";
  postgresDataDir = "/var/lib/postgresql";
  hitsHistorical =
    path:
    let
      n = lib.removeSuffix "/" (toString path);
    in
    n != ""
    && (
      n == historicalStalwartParent || lib.hasPrefix (historicalStalwartParent + "/") n
    );
  isAbsHostPath =
    path:
    let
      p = toString path;
    in
    lib.hasPrefix "/" p && !(lib.hasInfix ".." p);
  resticRepoHitsHistorical =
    let
      r = backups.repository;
    in
    lib.hasPrefix "/" r && hitsHistorical r;
  pitrRepoHitsHistorical =
    let
      r = backups.pitr.resticRepo;
    in
    r != "" && lib.hasPrefix "/" r && hitsHistorical r;
  extraPathHitsHistorical = lib.any hitsHistorical backups.paths;
  resticDest =
    if backups.pitr.resticRepo != "" then backups.pitr.resticRepo else backups.repository;
  resticLocalPaths = optional (lib.hasPrefix "/" resticDest) resticDest;
  journalBurst = {
    SyslogIdentifier = "restic-backups-surmount";
    LogRateLimitIntervalSec = "30s";
    LogRateLimitBurst = 50000;
  };
  backupJournal = name: {
    SyslogIdentifier = name;
    StandardOutput = "journal";
    StandardError = "journal";
    LogRateLimitIntervalSec = "30s";
    LogRateLimitBurst = 50000;
  };
  backupHardening = {
    Type = "oneshot";
    Nice = 19;
    IOSchedulingClass = "idle";
    TimeoutStartSec = "6h";
    NoNewPrivileges = true;
    PrivateTmp = true;
    ProtectSystem = "strict";
    ProtectHome = true;
    ProtectKernelTunables = true;
    ProtectKernelModules = true;
    ProtectControlGroups = true;
    RestrictNamespaces = true;
    LockPersonality = true;
    MemoryDenyWriteExecute = true;
    RestrictRealtime = true;
    RestrictSUIDSGID = true;
    SystemCallArchitectures = "native";
    RestrictAddressFamilies = [
      "AF_UNIX"
      "AF_INET"
      "AF_INET6"
    ];
    UMask = "0077";
  };
  backupEnv = {
    SURMOUNT_BACKUP_WAL_DIR = backups.pitr.walArchiveDir;
    SURMOUNT_BACKUP_LOCAL_COPY = backups.localCopyDir;
    SURMOUNT_BACKUP_RUNNING_DATA_DIR = postgresDataDir;
    SURMOUNT_BACKUP_MAX_ARCHIVE_LAG_SECONDS = toString backups.pitr.maxArchiveLagSeconds;
    SURMOUNT_BACKUP_CARBONADO_STAGE = carbonadoStageDir;
    SURMOUNT_BACKUP_CARBONADO_ENABLE = if backups.carbonado.enable then "1" else "0";
    SURMOUNT_BACKUP_KEEP_DAILY = "14";
    SURMOUNT_BACKUP_KEEP_WEEKLY = "8";
    SURMOUNT_BACKUP_KEEP_MONTHLY = "6";
    RESTIC_CACHE_DIR = resticCacheDir;
  }
  // optionalAttrs (resticDest != "") {
    RESTIC_REPOSITORY = resticDest;
  }
  // optionalAttrs (backups.passwordFile != "") {
    RESTIC_PASSWORD_FILE = backups.passwordFile;
  };
  # Local postgresql.service only. Do not After= or Requires= a replica.
  # Backups do not require a replica unit.
  postgresAfter = [ "postgresql.service" ];
  postgresRequires = [ ];
  pitrReadWritePaths = [
    backups.pitr.walArchiveDir
    backups.localCopyDir
    carbonadoStageDir
    resticCacheDir
  ]
  ++ resticLocalPaths;
in
{
  options.surmount.backups = {
    package = mkOption {
      type = types.nullOr types.package;
      default = if pkgs ? surmount-backup then pkgs.surmount-backup else null;
      defaultText = literalExpression "pkgs.surmount-backup";
      description = ''
        Package that provides bin/surmount-backup. Overlay attr
        pkgs.surmount-backup (nix/packages/surmount-backup.nix). Null
        until that overlay exists; pitr.enable then fails closed.
      '';
    };

    localCopyDir = mkOption {
      type = types.str;
      default = "/mnt/hdd/backups/surmount-unified";
      description = ''
        Independent PITR and unified-backup destination on the extra disk.
        Must not be ${historicalStalwartParent} or any path under it
        (including 2026-12-12).
      '';
    };

    verifySchedule = mkOption {
      type = types.str;
      default = "Sun *-*-* 04:00:00";
      description = "systemd OnCalendar for surmount-backup verify (restic subset read, Carbonado sample).";
    };

    carbonado = {
      enable = mkEnableOption "Carbonado staging directory included in restic paths (not a live store scan)";
    };

    pitr = {
      enable = mkEnableOption ''
        PostgreSQL continuous WAL archiving and daily base backups through
        surmount-backup. Independent of replication: enabling this does not
        require a replica host, and WAL archive still runs when replication
        is off
      '';

      baseBackupSchedule = mkOption {
        type = types.str;
        default = "*-*-* 01:30:00";
        description = "systemd OnCalendar for the daily PITR base backup oneshot.";
      };

      walArchiveDir = mkOption {
        type = types.str;
        default = "/var/lib/surmount-backup/wal";
        description = ''
          Local durable WAL archive directory. archive_command writes here
          through surmount-backup wal-archive before upload. Must not be
          ${historicalStalwartParent} or any path under it (including
          2026-12-12).
        '';
      };

      maxArchiveLagSeconds = mkOption {
        type = types.ints.positive;
        default = 300;
        description = "Alert threshold for WAL archive lag (disaster-recovery RPO target is 5 minutes).";
      };

      resticRepo = mkOption {
        type = types.str;
        default = "";
        description = ''
          Optional restic repository URL for WAL and base backups. Empty
          uses surmount.backups.repository when that is set. Must not be a
          path under ${historicalStalwartParent} (including 2026-12-12).
        '';
      };
    };
  };

  config = mkMerge [
    {
      assertions = [
        {
          assertion = isAbsHostPath backups.localCopyDir && !(hitsHistorical backups.localCopyDir);
          message = ''
            surmount.backups.localCopyDir must be an absolute host path and
            must not be ${historicalStalwartParent} or a subdirectory of
            that historical Stalwart tree (including 2026-12-12). New PITR
            destination default is /mnt/hdd/backups/surmount-unified.
          '';
        }
        {
          assertion =
            isAbsHostPath backups.pitr.walArchiveDir && !(hitsHistorical backups.pitr.walArchiveDir);
          message = ''
            surmount.backups.pitr.walArchiveDir must be an absolute host path
            and must not be ${historicalStalwartParent} or a subdirectory of
            that historical Stalwart tree (including 2026-12-12). Default is
            /var/lib/surmount-backup/wal.
          '';
        }
        {
          assertion = !resticRepoHitsHistorical;
          message = ''
            surmount.backups.repository must not point at
            ${historicalStalwartParent} or a subdirectory of that tree
            (including 2026-12-12).
          '';
        }
        {
          assertion = !pitrRepoHitsHistorical;
          message = ''
            surmount.backups.pitr.resticRepo must not point at
            ${historicalStalwartParent} or a subdirectory of that tree
            (including 2026-12-12).
          '';
        }
        {
          assertion = !extraPathHitsHistorical;
          message = ''
            surmount.backups.paths must not include
            ${historicalStalwartParent} or a subdirectory of that tree
            (including 2026-12-12).
          '';
        }
        {
          assertion = !(hitsHistorical carbonadoStageDir);
          message = "Carbonado staging must not use the historical Stalwart backup tree (including 2026-12-12).";
        }
        {
          assertion = !pitrOn || backups.package != null;
          message = ''
            surmount.backups.pitr.enable requires surmount.backups.package
            (pkgs.surmount-backup). The overlay package is
            nix/packages/surmount-backup.nix.
          '';
        }
      ];
    }

    (mkIf backupsOn {
      services.restic.backups.surmount = {
        initialize = true;
        repository = backups.repository;
        passwordFile = backups.passwordFile;
        paths = [
          cfg.mailDataDir
          cfg.stateDir
        ]
        ++ backups.paths
        ++ optional backups.carbonado.enable carbonadoStageDir;
        # Live PostgreSQL and live RocksDB are not file-level restic
        # sources. PITR plus the Stalwart cold-backup crate cover those.
        extraBackupArgs = [
          "--exclude=${toString cfg.mailDataDir}/db"
          "--exclude=${postgresDataDir}"
        ];
        timerConfig = {
          OnCalendar = "daily";
          Persistent = true;
          RandomizedDelaySec = "1h";
        };
        # Prune policy is conservative; tighten once retention needs are clear.
        # PITR base-backup retention (14/8/6) is separate, on surmount-backup.
        pruneOpts = [
          "--keep-daily 7"
          "--keep-weekly 4"
          "--keep-monthly 6"
        ];
      };

      # restic already prints snapshot success and failure. Name the unit
      # and keep those lines when a backup overlaps a journal flood.
      # passwordFile stays a path. Nothing here enables the backup set.
      systemd.services.restic-backups-surmount.serviceConfig = journalBurst;
    })

    (mkIf pitrWired (
      let
        backupBin = "${backups.package}/bin/surmount-backup";
      in
      {
        environment.systemPackages = [ backups.package ];

        # WAL archiving is a primary duty of this PostgreSQL. It does not
        # wait on a replica, and it stays on when replication is off.
        services.postgresql.settings = {
          archive_mode = "on";
          archive_command = "${backupBin} wal-archive %p %f";
          # Forced segment switch so archive lag can stay under the 5 minute RPO.
          archive_timeout = 60;
          wal_level = mkDefault "replica";
        };

        systemd.tmpfiles.rules = [
          "d /var/lib/surmount-backup 0750 postgres postgres -"
          "d ${backups.pitr.walArchiveDir} 0750 postgres postgres -"
          "d ${backups.localCopyDir} 0750 postgres postgres -"
          "d ${carbonadoStageDir} 0750 postgres postgres -"
          "d ${resticCacheDir} 0750 postgres postgres -"
        ];

        systemd.services.postgresql.environment = backupEnv;

        systemd.services.surmount-backup-base = {
          description = "Surmount PostgreSQL PITR base backup (surmount-backup run)";
          # Local postgresql.service only. Not a replica unit.
          after = postgresAfter;
          requires = postgresRequires;
          path = [
            backups.package
            config.services.postgresql.package
          ];
          environment = backupEnv;
          serviceConfig =
            backupHardening
            // (backupJournal "surmount-backup-base")
            // {
              User = "postgres";
              Group = "postgres";
              # cli.rs: run [--dest DIR]. restore-pitr is operator-run, not a unit.
              ExecStart = "${backupBin} run --dest ${backups.localCopyDir}";
              ReadWritePaths = pitrReadWritePaths;
            };
        };

        systemd.timers.surmount-backup-base = {
          description = "Daily Surmount PostgreSQL PITR base backup";
          wantedBy = [ "timers.target" ];
          timerConfig = {
            OnCalendar = backups.pitr.baseBackupSchedule;
            Persistent = true;
            RandomizedDelaySec = "15min";
            Unit = "surmount-backup-base.service";
          };
        };

        systemd.services.surmount-backup-verify = {
          description = "Surmount unified backup verification (surmount-backup verify)";
          after = postgresAfter;
          requires = postgresRequires;
          path = [
            backups.package
            config.services.postgresql.package
          ];
          environment = backupEnv;
          serviceConfig =
            backupHardening
            // (backupJournal "surmount-backup-verify")
            // {
              User = "postgres";
              Group = "postgres";
              # cli.rs: verify --dest DIR.
              ExecStart = "${backupBin} verify --dest ${backups.localCopyDir}";
              ReadWritePaths = pitrReadWritePaths;
            };
        };

        systemd.timers.surmount-backup-verify = {
          description = "Weekly Surmount unified backup verification";
          wantedBy = [ "timers.target" ];
          timerConfig = {
            OnCalendar = backups.verifySchedule;
            Persistent = true;
            RandomizedDelaySec = "30min";
            Unit = "surmount-backup-verify.service";
          };
        };
      }
    ))
  ];
}
