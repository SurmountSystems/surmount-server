# PostgreSQL 18 HA (default off). No Python. Controller is
# surmount-pg-ha. PostgreSQL runs under a unit bound to the
# controller (BindsTo=, PartOf=). Product pin:
# synchronous_commit = remote_apply.
#
# L2-REG enrolls pkgs.surmount-pg-ha. This module does not edit
# crates. Host private keys never move.

{
  config,
  lib,
  pkgs,
  ...
}:
let
  inherit (lib)
    mkEnableOption
    mkIf
    mkMerge
    mkOption
    types
    literalExpression
    ;

  pg = config.surmount.pgHa;
  hostPaths = import ./lib/host-paths.nix { inherit lib; };

  nodeIs1 = pg.nodeName == "surmount-1";
  derivedPeer = if pg.nodeName == "surmount-2" then "surmount-1" else "surmount-2";
  peerName = if pg.peer != null then pg.peer else derivedPeer;
  peerApp =
    if peerName == "surmount-1" then
      "surmount_1"
    else
      "surmount_2";
  selfApp =
    if pg.nodeName == "surmount-2" then
      "surmount_2"
    else
      "surmount_1";

  dataDirInStore = lib.hasPrefix "/nix/store/" pg.dataDir;
  stateDirInStore = lib.hasPrefix "/nix/store/" pg.stateDir;
  pg18 =
    lib.hasPrefix "18" (pg.package.version or "")
    || (pg.package.version or "") == "18";

  controllerBin = "${pg.controllerPackage}/bin/surmount-pg-ha";
  postgresBinDir = "${pg.package}/bin";

  hardening = {
    NoNewPrivileges = true;
    ProtectSystem = "strict";
    ProtectHome = true;
    PrivateTmp = true;
    RestrictSUIDSGID = true;
    LockPersonality = true;
    MemoryDenyWriteExecute = true;
    RestrictRealtime = true;
    SystemCallArchitectures = "native";
    UMask = "0077";
  };

  generatedConfig = {
    node_name = pg.nodeName;
    preferred_primary = pg.preferredPrimary;
    peer = peerName;
    data_dir = pg.dataDir;
    state_path = "${pg.stateDir}/state.json";
    postgres_bin_dir = postgresBinDir;
    port = pg.port;
    socket_dir = pg.socketDir;
    lease_socket = "${pg.runtimeDir}/lease.sock";
    peer_lease_socket = "/run/surmount-interlink/controller.sock";
    timings = {
      inherit (pg.timings)
        lease_renew_ms
        self_fence_after_ms
        lease_ttl_ms
        promote_after_ms
        ;
    };
    synchronous_commit = pg.synchronousCommit;
    settings = {
      wal_level = "replica";
      fsync = "on";
      full_page_writes = "on";
      wal_log_hints = "on";
      wal_compression = "on";
      synchronous_commit = pg.synchronousCommit;
      synchronous_standby_names = "FIRST 1 (${peerApp})";
      hot_standby = "on";
      hot_standby_feedback = "on";
      max_wal_senders = 10;
      max_replication_slots = 10;
      wal_keep_size = "4GB";
      max_slot_wal_keep_size = "32GB";
      archive_mode = "on";
      archive_timeout = 60;
      max_connections = 300;
      listen_addresses = lib.concatStringsSep "," pg.listenAddresses;
      unix_socket_directories = pg.socketDir;
      application_name = selfApp;
    };
    initdb = [
      "--data-checksums"
      "--locale=C"
      "--encoding=UTF8"
    ];
    databases = [
      "surmount"
      "stalwart"
      "vaultwarden"
    ];
    schemas.surmount = [
      "ha"
      "carbonado"
      "heartwood"
      "gitbolt"
      "ui"
      "bus"
      "splora"
      "backup"
    ];
    epoch_table = "ha.cluster_epoch";
    require_epoch = true;
    no_superuser_service_roles = true;
    fencing = {
      inherit (pg.fencing) mode;
      external_driver = pg.fencing.externalDriver;
    };
    forward = {
      primary_sock = "/run/surmount-pg/primary.sock";
      replica_sock = "/run/surmount-pg/replica.sock";
      primary_tcp = 15432;
      replica_tcp = 15433;
    };
    commands = [
      "bootstrap"
      "status"
      "switchover"
      "rejoin"
      "fence-status"
      "resume-degraded"
      "migrate"
      "run"
      "watchdog"
    ];
    switchover_lossless = true;
    initial_role = if nodeIs1 then "primary" else "standby";
    replication_app_name = selfApp;
    peer_replication_app_name = peerApp;
  };

  configFile = pkgs.writeText "surmount-pg-ha.json" (builtins.toJSON generatedConfig);
in
{
  options.surmount.pgHa = {
    enable = mkEnableOption ''
      PostgreSQL 18 HA with surmount-pg-ha. Default off. Independent of
      surmount.enable. Product GUC is remote_apply
    '';

    package = mkOption {
      type = types.package;
      default = pkgs.postgresql_18;
      defaultText = literalExpression "pkgs.postgresql_18";
      description = "Real PostgreSQL 18 package (postgres, initdb, pg_ctl, pg_basebackup, pg_rewind, psql).";
    };

    controllerPackage = mkOption {
      type = types.package;
      default = pkgs.writeText "surmount-pg-ha-unwired" "";
      defaultText = literalExpression "pkgs.surmount-pg-ha";
      description = ''
        Package with bin/surmount-pg-ha. L2-REG enrolls pkgs.surmount-pg-ha
        from nix/packages/surmount-pg-ha.nix.
      '';
    };

    nodeName = mkOption {
      type = types.nullOr (
        types.enum [
          "surmount-1"
          "surmount-2"
        ]
      );
      default = null;
      description = "This host. Required when enable is true.";
    };

    preferredPrimary = mkOption {
      type = types.enum [
        "surmount-1"
        "surmount-2"
      ];
      default = "surmount-1";
      description = "Preferred primary. Production pin is surmount-1.";
    };

    peer = mkOption {
      type = types.nullOr (
        types.enum [
          "surmount-1"
          "surmount-2"
        ]
      );
      default = null;
      description = "Peer host. Defaults to the other of surmount-1 / surmount-2.";
    };

    dataDir = mkOption {
      type = types.str;
      default = "/var/lib/surmount-postgresql/18";
      description = "PostgreSQL 18 data directory. postgres:postgres 0700.";
    };

    stateDir = mkOption {
      type = types.str;
      default = "/var/lib/surmount-pg-ha";
      description = "Controller state.json parent. Never a store path.";
    };

    socketDir = mkOption {
      type = types.str;
      default = "/run/postgresql";
      description = "Unix socket directory. Local peer auth.";
    };

    runtimeDir = mkOption {
      type = types.str;
      default = "/run/surmount-pg-ha";
      description = "Lease socket parent.";
    };

    port = mkOption {
      type = types.port;
      default = 5432;
      description = "PostgreSQL port. Loopback and inter-node only.";
    };

    listenAddresses = mkOption {
      type = types.listOf types.str;
      default = [ "127.0.0.1" ];
      description = "listen_addresses. Remote clients use the inter-node tunnel.";
    };

    synchronousCommit = mkOption {
      type = types.enum [ "remote_apply" ];
      default = "remote_apply";
      description = "Product pin. Dest tests and this module refuse any other GUC.";
    };

    timings = {
      lease_renew_ms = mkOption {
        type = types.ints.positive;
        default = 3000;
        description = "Primary lease renew interval.";
      };
      self_fence_after_ms = mkOption {
        type = types.ints.positive;
        default = 12000;
        description = "Primary self-fences after this many ms without a lease send.";
      };
      lease_ttl_ms = mkOption {
        type = types.ints.positive;
        default = 15000;
        description = "Lease TTL. systemd WatchdogSec matches this.";
      };
      promote_after_ms = mkOption {
        type = types.ints.positive;
        default = 30000;
        description = "Standby promotes after this many ms without a valid lease.";
      };
    };

    fencing = {
      mode = mkOption {
        type = types.enum [
          "self-fence"
          "external"
        ];
        default = "self-fence";
        description = "self-fence is the default. external requires fencing.externalDriver.";
      };
      externalDriver = mkOption {
        type = types.nullOr types.str;
        default = null;
        description = "External fence driver path. Required when mode is external.";
      };
    };

    migrationDirs = mkOption {
      type = types.listOf types.str;
      default = [ ];
      description = "SQL migration directories for surmount-pg-ha migrate. Empty list is ok.";
    };

    generatedConfig = mkOption {
      type = types.attrs;
      internal = true;
      readOnly = true;
      description = "Public HA config (no host secret files).";
    };
  };

  config = mkMerge [
    {
      surmount.pgHa.generatedConfig = generatedConfig;

      assertions = [
        {
          assertion = !pg.enable || pg.nodeName != null;
          message = "surmount.pgHa.nodeName must be surmount-1 or surmount-2 when enable is true.";
        }
        {
          assertion = !pg.enable || pg.nodeName != peerName;
          message = "surmount.pgHa.nodeName and peer must differ.";
        }
        {
          assertion = !pg.enable || peerName == derivedPeer;
          message = "surmount.pgHa.peer must be the other of surmount-1 / surmount-2.";
        }
        {
          assertion = !pg.enable || pg.synchronousCommit == "remote_apply";
          message = "surmount.pgHa.synchronousCommit must be remote_apply.";
        }
        {
          assertion = !pg.enable || pg18;
          message = "surmount.pgHa.package must be PostgreSQL 18.";
        }
        {
          assertion = !pg.enable || !dataDirInStore;
          message = "surmount.pgHa.dataDir must not be a /nix/store path.";
        }
        {
          assertion = !pg.enable || !stateDirInStore;
          message = "surmount.pgHa.stateDir must not be a /nix/store path.";
        }
        {
          assertion = !pg.enable || hostPaths.strictHostPath pg.dataDir;
          message = "surmount.pgHa.dataDir must be a strict absolute host path.";
        }
        {
          assertion = !pg.enable || pg.timings.self_fence_after_ms < pg.timings.promote_after_ms;
          message = "self_fence_after_ms must be strictly less than promote_after_ms.";
        }
        {
          assertion = !pg.enable || pg.timings.lease_ttl_ms > pg.timings.self_fence_after_ms;
          message = "lease_ttl_ms must be greater than self_fence_after_ms.";
        }
        {
          assertion = !pg.enable || pg.fencing.mode != "external" || pg.fencing.externalDriver != null;
          message = "surmount.pgHa.fencing.externalDriver is required when fencing.mode is external.";
        }
        {
          assertion = !pg.enable || !(config.services.postgresql.enable or false);
          message = "surmount.pgHa owns PostgreSQL. Leave services.postgresql.enable false.";
        }
      ];
    }

    (mkIf pg.enable {
      users.groups.postgres = { };
      users.groups.surmount-pg-ha = { };

      users.users.postgres = {
        isSystemUser = true;
        group = "postgres";
        home = pg.dataDir;
        description = "PostgreSQL 18 (surmount-pg-ha)";
      };

      users.users.surmount-pg-ha = {
        isSystemUser = true;
        group = "surmount-pg-ha";
        extraGroups = [ "postgres" ];
        description = "Surmount PostgreSQL HA controller";
      };

      environment.systemPackages = [
        pg.package
        pg.controllerPackage
      ];

      systemd.watchdog.runtimeTime = "15s";

      systemd.tmpfiles.rules = [
        "d ${pg.dataDir} 0700 postgres postgres - -"
        "d ${pg.stateDir} 0700 surmount-pg-ha surmount-pg-ha - -"
        "d /var/lib/surmount-postgresql 0750 postgres postgres - -"
        "d /run/surmount-pg 0750 postgres postgres - -"
      ];

      environment.etc."surmount/pg-ha.json".source = configFile;

      systemd.services.surmount-pg-ha = {
        description = "Surmount PostgreSQL 18 HA controller";
        wantedBy = [ "multi-user.target" ];
        wants = [
          "surmount-postgresql.service"
          "network-online.target"
        ];
        before = [ "surmount-postgresql.service" ];
        after = [ "network-online.target" ];
        environment = {
          POSTGRES_BINDIR = postgresBinDir;
          SURMOUNT_PG_BINDIR = postgresBinDir;
        };
        serviceConfig = hardening // {
          Type = "simple";
          User = "root";
          Group = "surmount-pg-ha";
          ExecStart = "${controllerBin} run --config ${configFile}";
          Restart = "on-failure";
          RestartSec = "2s";
          WatchdogSec = "15s";
          RuntimeDirectory = "surmount-pg-ha";
          RuntimeDirectoryMode = "0750";
          ConfigurationDirectory = "surmount";
          ReadWritePaths = [
            pg.dataDir
            pg.stateDir
            pg.socketDir
            "/run/surmount-pg"
          ];
          RestrictAddressFamilies = [
            "AF_UNIX"
            "AF_INET"
            "AF_INET6"
          ];
        };
      };

      systemd.services.surmount-postgresql = {
        description = "PostgreSQL 18 (bound to surmount-pg-ha)";
        wantedBy = [ "multi-user.target" ];
        bindsTo = [ "surmount-pg-ha.service" ];
        partOf = [ "surmount-pg-ha.service" ];
        after = [ "surmount-pg-ha.service" ];
        environment = {
          POSTGRES_BINDIR = postgresBinDir;
        };
        serviceConfig = hardening // {
          Type = "simple";
          User = "postgres";
          Group = "postgres";
          ExecStart = "${postgresBinDir}/postgres -D ${pg.dataDir}";
          ExecReload = "${pkgs.coreutils}/bin/kill -HUP $MAINPID";
          Restart = "on-failure";
          RestartSec = "2s";
          RuntimeDirectory = "postgresql";
          RuntimeDirectoryMode = "0750";
          ReadWritePaths = [
            pg.dataDir
            pg.socketDir
          ];
          RestrictAddressFamilies = [
            "AF_UNIX"
            "AF_INET"
            "AF_INET6"
          ];
        };
      };
    })
  ];
}
