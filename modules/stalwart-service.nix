# Surmount-owned Stalwart 0.16+ service module.
#
# Why not stock nixpkgs Stalwart modules?
#   nixos-25.x: services/mail/stalwart-mail.nix (TOML + bin/stalwart-mail).
#   nixos-26.05+: services/mail/stalwart.nix renames options to services.stalwart
#   and still targets TOML / older packaging. Stalwart 0.16 dropped TOML: on-disk
#   config is a small config.json (DataStore only). Everything else (listeners,
#   accounts, spam, TLS) lives in the datastore as JMAP objects and is managed
#   via WebUI or stalwart-cli apply.
#   Upstream notes: resources/UPGRADING/v0_16.md in the stalwart tag we pin.
#
# Approach: claim the stock option name services.stalwart and dual-disable both
# stock module paths so they do not conflict. Surmount still owns 0.16 config.json
# generation; we are not adopting the stock TOML module body. Unit name stays
# stalwart-mail.service (and /var/lib/stalwart-mail, user/group) for state and
# ops stability; binary is `stalwart`.

{
  config,
  lib,
  pkgs,
  ...
}:

let
  cfg = config.services.stalwart;
  hostPaths = import ./lib/host-paths.nix { inherit lib; };
  # systemd LoadCredential dest for the PostgreSQL password host file.
  # Never the password body. Heartwood 7.2: authSecret File filePath.
  pgCredentialName = "postgresql-password";
  pgCredentialRuntimePath = "/run/credentials/stalwart-mail.service/${pgCredentialName}";
  # Heartwood 7.2 PostgreSQL HA names: local forwarder 127.0.0.1:15432
  # (primary) and 127.0.0.1:15433 (replica), Unix
  # /run/surmount-pg/primary.sock and /run/surmount-pg/replica.sock,
  # roles stalwart_surmount_1 and stalwart_surmount_2.
  dataStore =
    if cfg.storeType == "PostgreSql" then
      {
        "@type" = "PostgreSql";
        host = cfg.postgresql.host;
        port = cfg.postgresql.port;
        database = cfg.postgresql.database;
        authUsername = cfg.postgresql.authUsername;
        authSecret = {
          "@type" = "File";
          filePath = pgCredentialRuntimePath;
        };
        poolMaxConnections = cfg.postgresql.poolMaxConnections;
      }
    else
      {
        "@type" = cfg.storeType;
        path = cfg.storePath;
      }
      // lib.optionalAttrs (cfg.blobSize != null) { blobSize = cfg.blobSize; }
      // lib.optionalAttrs (cfg.bufferSize != null) { bufferSize = cfg.bufferSize; };
  # Heartwood 7.2 blob backend. carbonado is the default. JSON must
  # serialize the word carbonado plus an encryption marker. PostgreSql
  # DataStore fields stay on the same document (host, port, database,
  # user, authSecret File).
  generatedStore =
    dataStore
    // lib.optionalAttrs (cfg.blobStore == "carbonado") {
      blob = {
        "@type" = "Carbonado";
        path = "${cfg.dataDir}/carbonado";
        encryption = "chacha20poly1305";
      };
    };
  # 0.16 / 1.x DataStore JSON: tagged union with @type. RocksDb blobSize /
  # bufferSize match upstream RocksDbStore::default when omitted.
  # PostgreSql is typed Heartwood 7.2; FoundationDb still needs configFile.
  configJson =
    if cfg.configFile != null then
      cfg.configFile
    else
      pkgs.writeText "stalwart-config.json" (builtins.toJSON generatedStore);

  # Path-only EnvironmentFile for recovery pin. Leading "-" = ignore if missing
  # so the unit still starts after strip hygiene (no recovery.env on disk).
  recoveryEnvFiles = lib.optional (cfg.recoveryAdminEnvFile != "") "-${cfg.recoveryAdminEnvFile}";
in
{
  # Replace stock nixpkgs Stalwart modules entirely.
  # 25.05 path + 26.05 path. We claim services.stalwart; disable stock so
  # neither TOML module conflicts with our options or unit.
  disabledModules = [
    "services/mail/stalwart-mail.nix"
    "services/mail/stalwart.nix"
  ];

  # Separate module so the secret ban can see a direct unit
  # environment assignment. Do not read
  # config.systemd.services.stalwart-mail.environment: that is the
  # merged attrsOf value, and NixOS discharges every service while
  # building it, which overflows the stack and re-enters
  # system.build.toplevel. Do not read
  # options.systemd.services.stalwart-mail either: that attribute is
  # not on the option. The secret ban stays. Read the parent
  # definitions list only far enough to see the stalwart-mail key,
  # then only that key's environment attribute names. Other units
  # and merged values such as PATH are not read.
  imports = [
    (
      {
        config,
        lib,
        options,
        ...
      }:
      {
        config = lib.mkIf config.services.stalwart.enable {
          assertions = [
            {
              assertion =
                let
                  recoveryAdminEnvName = "STALWART_RECOVERY_ADMIN";
                  # `?` does not force attribute values, so PATH and other
                  # environment strings are not read. Do not unwrap mkMerge
                  # or mkIf here: walking those wrappers re-enters
                  # system.build.toplevel.
                  hasSecret =
                    def:
                    (
                      builtins.isAttrs def
                      && def ? stalwart-mail
                      && builtins.isAttrs def.stalwart-mail
                      && def.stalwart-mail ? environment
                      && builtins.isAttrs def.stalwart-mail.environment
                      && def.stalwart-mail.environment ? ${recoveryAdminEnvName}
                    );
                in
                !(builtins.any hasSecret options.systemd.services.definitions);
              message = ''
                systemd.services.stalwart-mail.environment must not set
                STALWART_RECOVERY_ADMIN (secret would enter the Nix store).
                Use recoveryAdminEnvFile for a host EnvironmentFile path only,
                or temporary unlock drop-in from nix run .#stalwart-recovery-unlock.
              '';
            }
          ];
        };
      }
    )
  ];

  options.services.stalwart = {
    enable = lib.mkEnableOption "Stalwart mail and collaboration server (Surmount 0.16+ module)";

    package = lib.mkOption {
      type = lib.types.package;
      default = pkgs.stalwart-mail;
      defaultText = lib.literalExpression "pkgs.stalwart-mail";
      description = "Stalwart package (must provide bin/stalwart for 0.16+).";
    };

    dataDir = lib.mkOption {
      type = lib.types.path;
      default = "/var/lib/stalwart-mail";
      description = "State directory root (RocksDB path defaults under this).";
    };

    storeType = lib.mkOption {
      type = lib.types.enum [
        "RocksDb"
        "Sqlite"
        "PostgreSql"
        "FoundationDb"
      ];
      default = "RocksDb";
      description = ''
        On-disk DataStore @type written into config.json.
        RocksDb and Sqlite remain local single-node defaults. PostgreSql
        renders typed Heartwood 7.2 options (no secret bodies). FoundationDb
        still needs a hand-written configFile.
      '';
    };

    blobStore = lib.mkOption {
      type = lib.types.enum [
        "carbonado"
        "postgresql"
      ];
      default = "carbonado";
      description = ''
        Blob backend for message bodies and attachments. carbonado is the
        Heartwood 7.2 default. postgresql keeps blobs in the SQL store.
      '';
    };

    postgresql = lib.mkOption {
      type = lib.types.submodule {
        options = {
          host = lib.mkOption {
            type = lib.types.str;
            default = "127.0.0.1";
            description = "PostgreSQL primary TCP host (surmount-pg-ha forwarder).";
          };
          port = lib.mkOption {
            type = lib.types.port;
            default = 15432;
            description = "PostgreSQL primary TCP port (127.0.0.1:15432).";
          };
          database = lib.mkOption {
            type = lib.types.str;
            default = "stalwart";
            description = "PostgreSQL database name.";
          };
          authUsername = lib.mkOption {
            type = lib.types.str;
            default = "stalwart";
            description = ''
              Stalwart SQL login name. Per-host roles with the same grants
              are stalwart_surmount_1 and stalwart_surmount_2.
            '';
          };
          passwordFile = lib.mkOption {
            type = lib.types.str;
            default = "/var/lib/surmount/secrets/stalwart/postgresql-password";
            description = ''
              Host path to the database password. Loaded via systemd
              credentials. Never inlined into Nix or config.json.
            '';
          };
          poolMaxConnections = lib.mkOption {
            type = lib.types.ints.positive;
            default = 32;
            description = "Stalwart PostgreSql poolMaxConnections.";
          };
          primarySocket = lib.mkOption {
            type = lib.types.str;
            default = "/run/surmount-pg/primary.sock";
            description = "Unix socket surmount-pg-ha forwards to the current primary.";
          };
          replicaSocket = lib.mkOption {
            type = lib.types.str;
            default = "/run/surmount-pg/replica.sock";
            description = "Unix socket surmount-pg-ha forwards to the local replica.";
          };
          hostRoles = lib.mkOption {
            type = lib.types.attrsOf lib.types.str;
            default = {
              surmount-1 = "stalwart_surmount_1";
              surmount-2 = "stalwart_surmount_2";
            };
            description = "Per-host PostgreSQL roles (same grants; no shared password).";
          };
          readReplicas = lib.mkOption {
            type = lib.types.listOf (
              lib.types.submodule {
                options = {
                  host = lib.mkOption {
                    type = lib.types.str;
                    description = "Replica TCP host.";
                  };
                  port = lib.mkOption {
                    type = lib.types.port;
                    description = "Replica TCP port (127.0.0.1:15433).";
                  };
                  maxLagSeconds = lib.mkOption {
                    type = lib.types.ints.unsigned;
                    default = 5;
                    description = "Fall back to primary when replica lag exceeds this.";
                  };
                };
              }
            );
            default = [
              {
                host = "127.0.0.1";
                port = 15433;
                maxLagSeconds = 5;
              }
            ];
            description = ''
              Read replicas without Enterprise license gating (Surmount fork).
              Eligible IMAP/JMAP/search reads; write-after-read stays on primary.
            '';
          };
        };
      };
      default = { };
      description = "Typed PostgreSql DataStore (Heartwood 7.2).";
    };

    keep = lib.mkOption {
      type = lib.types.submodule {
        options = {
          enable = lib.mkOption {
            type = lib.types.bool;
            default = true;
            description = ''
              Stalwart Keep. InMemoryStore Keep, Coordinator Default.
              clusterDiscovery = false; omit shared cluster secret.
            '';
          };
          hosts = lib.mkOption {
            type = lib.types.listOf lib.types.str;
            default = [ "127.0.0.1:7000" ];
            description = "Keep peers (inter-node forwarded).";
          };
          keyFile = lib.mkOption {
            type = lib.types.str;
            default = "/var/lib/surmount/secrets/stalwart/keep-node.key";
            description = "Per-host Keep raw public-key material (host path).";
          };
          serverPublicKeysFile = lib.mkOption {
            type = lib.types.str;
            default = "/etc/surmount/stalwart/keep-servers.pem";
            description = "Peer Keep public keys.";
          };
          clusterDiscovery = lib.mkOption {
            type = lib.types.bool;
            default = false;
            description = "Direct shard discovery. Heartwood 7.2: false.";
          };
        };
      };
      default = { };
      description = "Stalwart Keep typed options. Runtime unit is modules/stalwart-keep.nix.";
    };

    generatedConfig = lib.mkOption {
      type = lib.types.attrs;
      internal = true;
      default = { };
      description = "Rendered DataStore attrset (no secret bodies). Eval contracts read this.";
    };

    storePath = lib.mkOption {
      type = lib.types.path;
      default = "${cfg.dataDir}/db";
      defaultText = lib.literalExpression ''"''${config.services.stalwart.dataDir}/db"'';
      description = "Filesystem path for RocksDB / SQLite store.";
    };

    blobSize = lib.mkOption {
      type = lib.types.nullOr lib.types.ints.unsigned;
      default = null;
      description = "Optional RocksDB blobSize override (upstream default 16834).";
    };

    bufferSize = lib.mkOption {
      type = lib.types.nullOr lib.types.ints.unsigned;
      default = null;
      description = "Optional RocksDB bufferSize override (upstream default 134217728).";
    };

    configFile = lib.mkOption {
      type = lib.types.nullOr lib.types.path;
      default = null;
      description = ''
        If set, use this path as --config instead of generating config.json
        from storeType/storePath. Must be a 0.16 DataStore JSON document.
      '';
    };

    openFirewall = lib.mkOption {
      type = lib.types.bool;
      default = false;
      description = ''
        Open a conservative set of mail / collab ports. Prefer networking.nix
        for an auditable Surmount port list; leave false there.
      '';
    };

    user = lib.mkOption {
      type = lib.types.str;
      default = "stalwart-mail";
      description = "System user for the service.";
    };

    group = lib.mkOption {
      type = lib.types.str;
      default = "stalwart-mail";
      description = "System group for the service.";
    };

    credentials = lib.mkOption {
      type = lib.types.attrsOf lib.types.str;
      default = { };
      description = ''
        systemd LoadCredential map. Values are host paths; names appear under
        /run/credentials/stalwart-mail.service/.
      '';
      example = {
        admin_password = "/run/keys/stalwart_admin_password";
      };
    };

    extraEnvironment = lib.mkOption {
      type = lib.types.attrsOf lib.types.str;
      default = { };
      description = ''
        Extra environment for the unit (non-secret only). Useful keys include
        STALWART_HOSTNAME, STALWART_PUBLIC_URL, STALWART_RECOVERY_MODE.
        Never put STALWART_RECOVERY_ADMIN (or any password) here: it would
        land in the Nix store. Use recoveryAdminEnvFile (path only) for a
        durable recovery pin, or temporary private systemd drop-in from
        nix run .#stalwart-recovery-unlock. Prefer strip after permanent
        admin API key (hygiene).
      '';
    };

    recoveryAdminEnvFile = lib.mkOption {
      type = lib.types.str;
      default = "";
      example = "/var/lib/surmount/secrets/stalwart/recovery.env";
      description = ''
        Host path to a systemd EnvironmentFile that may set
        STALWART_RECOVERY_ADMIN=user:password (KEY=value lines; mode 0600;
        never in git). Path only is declared in the unit so reboot survives
        while the pin is intentionally kept. Empty (default) = no unit
        EnvironmentFile for recovery: prefer strip after permanent admin
        API key, or temporary unlock drop-in. Never put the password body
        in Nix or extraEnvironment. Unit uses EnvironmentFile=-path so a
        missing file after strip does not fail the unit. Install material
        via nix run .#stalwart-recovery-unlock / secrets-install-host
        (kind stalwart-recovery-admin). See docs/OPS.md, docs/SECRETS.md.
      '';
    };

    # Kept so older mail.nix references to settings do not explode during
    # migration. 0.16 ignores TOML; settings are not written to disk here.
    logRetention = lib.mkOption {
      type = lib.types.str;
      default = "30d";
      example = "14d";
      description = ''
        How long files under /var/log/stalwart are kept. Stalwart's Log
        tracer (the default tracer of the 0.16 and 1.x registry) starts a new
        file every day and never deletes old ones, and the unit only writes
        the directory systemd creates for it (LogsDirectory). A systemd-tmpfiles
        age rule removes older files and nothing else. Use a systemd time span
        such as 30d.
      '';
    };

    settings = lib.mkOption {
      type = lib.types.attrs;
      default = { };
      description = ''
        Deprecated for 0.16+. Previously fed a TOML config. Surmount now
        generates config.json only. Use WebUI / stalwart-cli apply for
        listeners, spam, TLS, accounts. This attrset is accepted and ignored
        so older fragments do not fail evaluation.
      '';
    };
  };

  config = lib.mkIf cfg.enable {
    services.stalwart.generatedConfig = generatedStore;

    assertions = [
      {
        assertion =
          cfg.storeType == "RocksDb"
          || cfg.storeType == "Sqlite"
          || cfg.storeType == "PostgreSql"
          || cfg.configFile != null;
        message = "services.stalwart: unsupported storeType without configFile";
      }
      {
        assertion =
          cfg.storeType != "PostgreSql"
          || hostPaths.strictHostPath cfg.postgresql.passwordFile;
        message = ''
          services.stalwart.postgresql.passwordFile must be a strict absolute
          host path when storeType is PostgreSql. Password body never in Nix.
        '';
      }
      {
        assertion =
          !cfg.keep.enable
          || (
            hostPaths.strictHostPath cfg.keep.keyFile
            && hostPaths.strictHostPath cfg.keep.serverPublicKeysFile
          );
        message = ''
          services.stalwart.keep.keyFile and serverPublicKeysFile must be
          strict absolute host paths when Keep is enabled.
        '';
      }
      {
        assertion = hostPaths.optionalStrictHostPath cfg.recoveryAdminEnvFile;
        message = ''
          services.stalwart.recoveryAdminEnvFile must be empty or a strict
          absolute host path (/[A-Za-z0-9._/-]+, no metacharacters).
          Path only; never put STALWART_RECOVERY_ADMIN password in Nix.
        '';
      }
      {
        # Password body must never land in the store via Environment=.
        # Caller keys are cfg.extraEnvironment. A direct
        # systemd.services.stalwart-mail.environment assignment is
        # checked by the imported module above, via that option's
        # definitions, not via the merged environment value.
        assertion = !(cfg.extraEnvironment ? STALWART_RECOVERY_ADMIN);
        message = ''
          services.stalwart.extraEnvironment must not set STALWART_RECOVERY_ADMIN
          (secret would enter the Nix store). Use recoveryAdminEnvFile for a
          host EnvironmentFile path only, or temporary unlock drop-in from
          nix run .#stalwart-recovery-unlock. Prefer strip after permanent
          admin API key.
        '';
      }
    ];

    users.groups = lib.mkIf (cfg.group == "stalwart-mail") {
      stalwart-mail = { };
    };
    users.users = lib.mkIf (cfg.user == "stalwart-mail") {
      stalwart-mail = {
        isSystemUser = true;
        group = cfg.group;
      };
    };

    systemd.tmpfiles.rules = [
      "d '${cfg.dataDir}' 0750 ${cfg.user} ${cfg.group} - -"
      "d '${cfg.storePath}' 0750 ${cfg.user} ${cfg.group} - -"
      # Store files match the 0.16 store on surmount-1: 0600 files, owner
      # stalwart-mail. The unit's UMask 0077 gives that to files the engine
      # writes. stalwart-migrate --owner sets owner only and left 0644 files
      # in db-v1 (2026-12-12). Z on the glob is a separate path from the d
      # line above, so the two lines do not conflict. "~" keeps the execute
      # bits a file already has: files (no x bits) become 0600, and any
      # subdirectory would become 0700, never a non-searchable 0600.
      "Z '${cfg.storePath}/*' ~0700 ${cfg.user} ${cfg.group} - -"
      # Age-based cleanup only (type e: adjust an existing directory, never
      # create it). LogsDirectory below creates it and owns its mode.
      "e /var/log/stalwart - - - ${cfg.logRetention} -"
    ];

    systemd.services.stalwart-mail = {
      description = "Stalwart Mail and Collaboration Server";
      wantedBy = [ "multi-user.target" ];
      after = [
        "local-fs.target"
        "network.target"
      ];

      environment = {
        STALWART_HOSTNAME = lib.mkDefault config.networking.hostName;
        # stdout tracer -> journald (SyslogIdentifier=stalwart-mail). Never put
        # recovery passwords or API tokens in extraEnvironment.
        RUST_LOG = lib.mkDefault "info";
      }
      // cfg.extraEnvironment;

      serviceConfig = {
        Type = "simple";
        User = cfg.user;
        Group = cfg.group;
        ExecStart = "${lib.getExe cfg.package} --config=${configJson}";
        LimitNOFILE = 65536;
        KillMode = "process";
        KillSignal = "SIGINT";
        Restart = "on-failure";
        RestartSec = 5;
        # Ordinary CFS. Mail is the database process. No fifo, rr, or realtime I/O.
        Nice = -20;
        SyslogIdentifier = "stalwart-mail";
        StandardOutput = "journal";
        StandardError = "journal";
        # RUST_LOG stays info (no message bodies). Raise the per-unit
        # burst so auth and SMTP info lines are not dropped at 10000/30s.
        LogRateLimitIntervalSec = "30s";
        LogRateLimitBurst = 50000;
        LoadCredential =
          (lib.mapAttrsToList (key: value: "${key}:${value}") cfg.credentials)
          ++ lib.optional (cfg.storeType == "PostgreSql") "${pgCredentialName}:${cfg.postgresql.passwordFile}";

        ReadWritePaths = [ cfg.dataDir ];
        CacheDirectory = "stalwart-mail";
        StateDirectory = "stalwart-mail";
        # systemd creates StateDirectory with 0755 and re-applies that mode at
        # every start, which overrode the 0750 tmpfiles rule for dataDir
        # (found 0755 on surmount-1, 2026-12-12). Mail lives under it.
        StateDirectoryMode = "0750";
        # Stalwart's default Log tracer writes /var/log/stalwart. Without this
        # directory every start logged "Log collector error: Failed to create
        # log file" (2026-12-12) because ProtectSystem=strict hides /var/log.
        # The tracer's events also go to journald; the files feed the WebUI
        # log viewer. Pruned by logRetention above.
        LogsDirectory = "stalwart";
        LogsDirectoryMode = "0750";

        AmbientCapabilities = [ "CAP_NET_BIND_SERVICE" ];
        CapabilityBoundingSet = [ "CAP_NET_BIND_SERVICE" ];

        DeviceAllow = [ "" ];
        LockPersonality = true;
        MemoryDenyWriteExecute = true;
        PrivateDevices = true;
        PrivateUsers = false;
        ProcSubset = "pid";
        PrivateTmp = true;
        ProtectClock = true;
        ProtectControlGroups = true;
        ProtectHome = true;
        ProtectHostname = true;
        ProtectKernelLogs = true;
        ProtectKernelModules = true;
        ProtectKernelTunables = true;
        ProtectProc = "invisible";
        ProtectSystem = "strict";
        RestrictAddressFamilies = [
          "AF_INET"
          "AF_INET6"
          "AF_UNIX"
        ];
        RestrictNamespaces = true;
        RestrictRealtime = true;
        RestrictSUIDSGID = true;
        SystemCallArchitectures = "native";
        SystemCallFilter = [
          "@system-service"
          "~@privileged"
        ];
        UMask = "0077";
      }
      # Path-only EnvironmentFile for recovery pin (never password body).
      // lib.optionalAttrs (recoveryEnvFiles != [ ]) {
        EnvironmentFile = recoveryEnvFiles;
      };
    };

    environment.systemPackages = [
      cfg.package
    ];

    # Conservative mail-plane ports only. Deliberately omits 80/443: product
    # clearnet HTTPS is management-ui (Axum), not Stalwart. Prefer leave
    # openFirewall false; modules/networking.nix owns production firewall.
    # 8080 listed only if you opt into openFirewall (not recommended public).
    networking.firewall.allowedTCPPorts = lib.mkIf cfg.openFirewall [
      25
      465
      587
      993
      995
      4190
      8080
    ];
  };
}
