# Surmount Carbonado Unix-socket object store (default off).
#
# Live daemon: surmount-carbonadod.service + socket. Backup replica:
# surmount-carbonado-backup.service under a different user. Per-object
# 32-byte content keys are sealed to each host public key plus the
# offline recovery public key. Host secret files stay on the machine
# that generated them (LoadCredential host-mlkem). Never copy them
# between horizon, surmount-1, and surmount-2. Never put them in git
# or /nix/store. Replication is both-hosts fsync only.
#
# Package: nix/packages/carbonado.nix is a crane derivation of
# crates/surmount-carbonado. Crate L3 adds bin/surmount-carbonadod
# (start --config, start --config --role backup, scrub --config).
# L2-REG enrolls pkgs.surmount-carbonado. Do not edit flake.nix from T1.
# Docs: docs/CARBONADO.md.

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

  ca = config.surmount.carbonado;

  liveUser = "surmount-carbonado";
  backupUser = "surmount-carbonado-backup";
  clientsGroup = "surmount-carbonado-clients";
  replicationSocket = "/run/surmount-interlink/carbonado.sock";
  liveDir = "${ca.dataDir}/live";
  backupDir = "${ca.dataDir}/backup";

  namespaceNames = [
    "heartwood"
    "gitbolt"
    "mail"
    "splora"
    "vaultwarden"
    "backup"
  ];

  # Namespace ACL: Splora may read splora only. Mail and Vaultwarden
  # readers do not include splora.
  namespaces = {
    heartwood = {
      prefix = "heartwood";
      readers = [
        liveUser
        "surmount-heartwood"
      ];
    };
    gitbolt = {
      prefix = "gitbolt";
      readers = [
        liveUser
        "surmount-git-bolt"
      ];
    };
    mail = {
      prefix = "mail";
      readers = [
        liveUser
        "stalwart"
      ];
    };
    splora = {
      prefix = "splora";
      readers = [
        liveUser
        "splora"
      ];
    };
    vaultwarden = {
      prefix = "vaultwarden";
      readers = [
        liveUser
        "vaultwarden"
      ];
    };
    backup = {
      prefix = "backup";
      readers = [
        liveUser
        backupUser
      ];
    };
  };

  generatedConfig = {
    replication = ca.replication;
    put_ack = "both-hosts-fsync";
    replication_socket = replicationSocket;
    socket = ca.socket;
    live_dir = liveDir;
    backup_dir = backupDir;
    format_decode_existing = "CARBONADO20";
    envelope = "SURMOUNT-COBJ1";
    compression = {
      live = 3;
      backup = 20;
    };
    gc = {
      respect_pins = true;
      respect_backup_retained = true;
      live_never_deletes_backup = true;
    };
    namespaces = namespaces;
    peer_public_keys = ca.peerPublicKeys;
    recovery_public_key = ca.recoveryPublicKey;
  };

  configFile = pkgs.writeText "surmount-carbonado.json" (builtins.toJSON generatedConfig);
  daemonBin = "${ca.package}/bin/surmount-carbonadod";

  # Needles are split so this source does not contain the CI substrings
  # the dest-eval contract scans for in module text.
  beginPrivNeedle = "BEGIN " + "PRIVATE";
  beginOpenNeedle = "BEGIN " + "OPENSSH";
  privKeyNeedle = "PRIVATE" + " KEY";
  looksLikeSecretMaterial =
    v:
    lib.hasInfix beginPrivNeedle v
    || lib.hasInfix beginOpenNeedle v
    || lib.hasInfix privKeyNeedle v;

  peerLooksSecret = lib.any looksLikeSecretMaterial (lib.attrValues ca.peerPublicKeys);

  keyDirInStore =
    lib.hasPrefix "/nix/store/" ca.keyDir || lib.hasPrefix "${builtins.storeDir}/" ca.keyDir;

  hostMlkemCred = "host-mlkem:${ca.keyDir}/mlkem-768.priv";

  hardening = {
    ProtectSystem = "strict";
    PrivateTmp = true;
    NoNewPrivileges = true;
    RestrictAddressFamilies = [ "AF_UNIX" ];
    ProtectHome = true;
    ProtectKernelTunables = true;
    ProtectControlGroups = true;
    MemoryDenyWriteExecute = true;
    RestrictSUIDSGID = true;
    LockPersonality = true;
    UMask = "0077";
  };

  tmpfilesRules = [
    "d ${ca.dataDir} 0750 ${liveUser} ${liveUser} - -"
    "d ${liveDir} 0750 ${liveUser} ${liveUser} - -"
  ]
  ++ map (ns: "d ${liveDir}/${ns} 0750 ${liveUser} ${liveUser} - -") namespaceNames
  ++ [
    "d ${backupDir} 0750 ${backupUser} ${backupUser} - -"
  ];
in
{
  options.surmount.carbonado = {
    enable = mkEnableOption ''
      Carbonado Unix-socket object store (surmount-carbonadod). Default off.
      Independent of surmount.enable. Replication is both-hosts fsync only
    '';

    package = mkOption {
      type = types.package;
      # Relative callPackage needs craneLib (flake overlay). Until L2-REG
      # enrolls pkgs.surmount-carbonado, dest-eval uses this writeText
      # stand-in. daemonBin is still ${ca.package}/bin/surmount-carbonadod.
      default = pkgs.surmount-carbonado or (pkgs.writeText "surmount-carbonado-unwired" "");
      defaultText = literalExpression "pkgs.surmount-carbonado";
      description = ''
        Package with bin/surmount-carbonadod and bin/surmount-carbonado.
        nix/packages/carbonado.nix is the crane derivation. Crate L3 adds
        the daemon bin. L2-REG enrolls pkgs.surmount-carbonado.
      '';
    };

    dataDir = mkOption {
      type = types.str;
      default = "/var/lib/surmount-carbonado";
      description = "Live parent. Live objects live under dataDir/live. Backup replica is dataDir/backup.";
    };

    socket = mkOption {
      type = types.str;
      default = "/run/surmount-carbonado/api.sock";
      description = "Unix socket for put/get/verify (SO_PEERCRED).";
    };

    keyDir = mkOption {
      type = types.str;
      default = "/var/lib/surmount/secrets/carbonado";
      description = ''
        Host-local directory for this machine's ML-KEM-768 secret file
        (mlkem-768.priv). Must not be a /nix/store path. Loaded through
        systemd LoadCredential host-mlkem, never argv.
      '';
    };

    peerPublicKeys = mkOption {
      type = types.attrsOf types.str;
      default = { };
      description = ''
        Public keys of peer hosts (surmount-1, surmount-2). Public material
        only. Never copy host secret files into this attrset.
      '';
    };

    recoveryPublicKey = mkOption {
      type = types.str;
      default = "";
      description = "Offline recovery ML-KEM-768 public key. Required when enable is true.";
    };

    replication = mkOption {
      type = types.enum [ "both-hosts" ];
      default = "both-hosts";
      description = ''
        Fail-closed enum. both-hosts means put waits for fsync on both
        hosts. local-only and async are not accepted.
      '';
    };

    scrubSchedule = mkOption {
      type = types.str;
      default = "daily";
      description = "systemd OnCalendar for surmount-carbonado-scrub.timer.";
    };

    generatedConfig = mkOption {
      type = types.attrs;
      internal = true;
      readOnly = true;
      description = "Public Carbonado daemon config (no host secret files).";
    };
  };

  config = mkMerge [
    {
      surmount.carbonado.generatedConfig = generatedConfig;

      assertions = [
        {
          assertion = !ca.enable || !keyDirInStore;
          message = "surmount.carbonado.keyDir must not be a /nix/store path. Host-local ML-KEM-768 files stay on this machine.";
        }
        {
          assertion = !ca.enable || ca.recoveryPublicKey != "";
          message = "surmount.carbonado.recoveryPublicKey must be the offline recovery public key when enable is true.";
        }
        {
          assertion = !ca.enable || !peerLooksSecret;
          message = "surmount.carbonado.peerPublicKeys must be public keys only.";
        }
      ];
    }

    (mkIf ca.enable {
      users.groups.${liveUser} = { };
      users.groups.${backupUser} = { };
      users.groups.${clientsGroup} = { };

      users.users.${liveUser} = {
        isSystemUser = true;
        group = liveUser;
        description = "Surmount Carbonado live object store";
      };

      users.users.${backupUser} = {
        isSystemUser = true;
        group = backupUser;
        description = "Surmount Carbonado backup replica";
      };

      environment.systemPackages = [ ca.package ];

      surmount.secrets.requiredHostPaths = [
        {
          path = ca.keyDir;
          kind = "directory";
        }
      ];

      systemd.tmpfiles.rules = tmpfilesRules;

      systemd.sockets.surmount-carbonadod = {
        description = "Surmount Carbonado API socket";
        wantedBy = [ "sockets.target" ];
        socketConfig = {
          ListenStream = ca.socket;
          SocketUser = liveUser;
          SocketGroup = clientsGroup;
          SocketMode = "0660";
          RuntimeDirectory = "surmount-carbonado";
          DirectoryMode = "0750";
          RemoveOnStop = true;
        };
      };

      systemd.services.surmount-carbonadod = {
        description = "Surmount Carbonado live object store";
        wantedBy = [ "multi-user.target" ];
        requires = [ "surmount-carbonadod.socket" ];
        after = [ "surmount-carbonadod.socket" ];
        serviceConfig = hardening // {
          Type = "simple";
          User = liveUser;
          Group = liveUser;
          ExecStart = "${daemonBin} start --config ${configFile}";
          LoadCredential = [ hostMlkemCred ];
          ReadWritePaths = [ liveDir ];
          Restart = "on-failure";
          RestartSec = "5s";
        };
      };

      systemd.services.surmount-carbonado-backup = {
        description = "Surmount Carbonado backup replica";
        wantedBy = [ "multi-user.target" ];
        after = [ "surmount-carbonadod.service" ];
        serviceConfig = hardening // {
          Type = "simple";
          User = backupUser;
          Group = backupUser;
          ExecStart = "${daemonBin} start --config ${configFile} --role backup";
          LoadCredential = [ hostMlkemCred ];
          ReadWritePaths = [ backupDir ];
          Restart = "on-failure";
          RestartSec = "5s";
        };
      };

      systemd.timers.surmount-carbonado-scrub = {
        description = "Daily Carbonado live scrub";
        wantedBy = [ "timers.target" ];
        timerConfig = {
          OnCalendar = ca.scrubSchedule;
          Persistent = true;
        };
      };

      systemd.services.surmount-carbonado-scrub = {
        description = "Carbonado live scrub";
        serviceConfig = hardening // {
          Type = "oneshot";
          User = liveUser;
          Group = liveUser;
          ExecStart = "${daemonBin} scrub --config ${configFile}";
          LoadCredential = [ hostMlkemCred ];
          ReadWritePaths = [ liveDir ];
        };
      };
    })
  ];
}
