# Surmount uptime monitor (default off).
#
# Mutual probes (surmount-1 and surmount-2) and witness external probes
# over clearnet and onion. Samples store the HA epoch and active slot.
# PostgreSQL uptime.probe_samples is the system of record; a local
# checksummed spool buffers while the database is down.
#
# Package pin: nix/packages/surmount-uptime-monitor.nix enrolled as
# pkgs.surmount-uptime-monitor (flake packages and overlay). Independent of
# surmount.enable. This file does not set enable on live hosts.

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
    hasPrefix
    ;

  um = config.surmount.uptime;
  hostPaths = import ./lib/host-paths.nix { inherit lib; };

  user = "surmount-uptime-monitor";
  group = "surmount-uptime-monitor";

  defaultSpool = "/var/lib/surmount-uptime-monitor/spool.jsonl";
  defaultWebhookKey = "/var/lib/surmount/secrets/uptime-monitor/webhook.sec";
  defaultPostgresSocket = "/run/postgresql";

  monitorBin = "${um.package}/bin/surmount-uptime-monitor";

  spoolInStore =
    hasPrefix "/nix/store/" um.spoolPath || hasPrefix "${builtins.storeDir}/" um.spoolPath;
  webhookKeyInStore =
    hasPrefix "/nix/store/" um.webhookKeyFile
    || hasPrefix "${builtins.storeDir}/" um.webhookKeyFile;
  postgresSocketInStore =
    hasPrefix "/nix/store/" um.postgresSocket
    || hasPrefix "${builtins.storeDir}/" um.postgresSocket;

  generatedConfig = {
    interval_secs = um.intervalSecs;
    direct_timeout_secs = um.directTimeoutSecs;
    onion_timeout_secs = um.onionTimeoutSecs;
    skip_overlapping = true;
    role = um.role;
    node = um.node;
    spool_path = um.spoolPath;
    max_spool_samples = 100000;
    sample_retention_days = 30;
    hourly_retention_months = 13;
    postgres = {
      socket = um.postgresSocket;
      database = um.postgresDatabase;
      schema = "uptime";
      table = "probe_samples";
    };
    ingest = {
      path = "/v1/probes";
      mtls = true;
    };
    alerts = {
      failure_threshold = 3;
      recovery_threshold = 3;
      repeat_interval_secs = 900;
      channels = [
        "email"
        "webhook"
      ];
      concurrent = true;
      email_destinations = um.emailDestinations;
      webhook_url = um.webhookUrl;
      webhook_key_credential = "webhook-key";
    };
    probes = {
      never_splora_rpc = true;
      restricted_by_default = true;
    };
  };

  configFile = pkgs.writeText "surmount-uptime-monitor.json" (builtins.toJSON generatedConfig);

  hardening = {
    ProtectSystem = "strict";
    PrivateTmp = true;
    NoNewPrivileges = true;
    RestrictAddressFamilies = [
      "AF_UNIX"
      "AF_INET"
      "AF_INET6"
    ];
    ProtectHome = true;
    ProtectKernelTunables = true;
    ProtectControlGroups = true;
    MemoryDenyWriteExecute = true;
    RestrictSUIDSGID = true;
    LockPersonality = true;
    RestrictRealtime = true;
    SystemCallArchitectures = "native";
    UMask = "0077";
  };
in
{
  options.surmount.uptime = {
    enable = mkEnableOption ''
      Surmount uptime monitor (mutual and witness probes). Default off.
      Independent of surmount.enable. This module does not enable live
      hosts
    '';

    package = mkOption {
      type = types.package;
      default = pkgs.surmount-uptime-monitor;
      defaultText = literalExpression "pkgs.surmount-uptime-monitor";
      description = ''
        Package with bin/surmount-uptime-monitor from
        nix/packages/surmount-uptime-monitor.nix (flake packages and overlay).
      '';
    };

    node = mkOption {
      type = types.nullOr (
        types.enum [
          "surmount-1"
          "surmount-2"
          "surmount-witness"
        ]
      );
      default = null;
      description = ''
        This machine's HA node id when enable is true. Null while the
        unit is off so live hosts are not implied.
      '';
    };

    role = mkOption {
      type = types.enum [
        "production"
        "witness"
      ];
      default = "production";
      description = ''
        production: mutual probes over the direct link and restricted
        onion. witness: external clearnet and public onion probes.
      '';
    };

    intervalSecs = mkOption {
      type = types.ints.between 10 15;
      default = 10;
      description = "Probe interval in seconds. Allowed range is 10 through 15.";
    };

    directTimeoutSecs = mkOption {
      type = types.ints.positive;
      readOnly = true;
      default = 3;
      description = "Direct (clearnet / encrypted-link) probe timeout in seconds.";
    };

    onionTimeoutSecs = mkOption {
      type = types.ints.positive;
      readOnly = true;
      default = 8;
      description = "Onion probe timeout in seconds.";
    };

    spoolPath = mkOption {
      type = types.str;
      default = defaultSpool;
      description = ''
        Local append-only spool while PostgreSQL is down. Cap 100000
        samples. Host path string, never a Nix path literal.
      '';
    };

    postgresSocket = mkOption {
      type = types.str;
      default = defaultPostgresSocket;
      description = "PostgreSQL Unix socket directory (peer auth). Strict host path.";
    };

    postgresDatabase = mkOption {
      type = types.str;
      default = "surmount";
      description = "Shared Surmount PostgreSQL database. Schema uptime holds probe_samples.";
    };

    emailDestinations = mkOption {
      type = types.listOf types.str;
      default = [ ];
      description = ''
        Alert mailbox addresses. Not secrets. Empty until host-local
        sets them. Required non-empty when enable is true.
      '';
    };

    webhookUrl = mkOption {
      type = types.str;
      default = "";
      description = ''
        Signed HTTPS webhook URL. Not a secret. Empty until host-local
        sets it. Required https:// when enable is true.
      '';
    };

    webhookKeyFile = mkOption {
      type = types.str;
      default = defaultWebhookKey;
      description = ''
        Host-local webhook HMAC file, root:root 0400. A string, never a
        Nix path (a path literal would copy into /nix/store). Delivered
        only through LoadCredential webhook-key.
      '';
    };

    generatedConfig = mkOption {
      type = types.attrs;
      internal = true;
      readOnly = true;
      description = "Public uptime monitor config (no host secret files).";
    };
  };

  config = mkMerge [
    {
      surmount.uptime.generatedConfig = generatedConfig;

      assertions = [
        {
          assertion = !um.enable || um.node != null;
          message = "surmount.uptime.node must be set when surmount.uptime.enable is true.";
        }
        {
          assertion = !um.enable || (um.intervalSecs >= 10 && um.intervalSecs <= 15);
          message = "surmount.uptime.intervalSecs must be between 10 and 15.";
        }
        {
          assertion = !um.enable || um.directTimeoutSecs == 3;
          message = "surmount.uptime.directTimeoutSecs must be 3.";
        }
        {
          assertion = !um.enable || um.onionTimeoutSecs == 8;
          message = "surmount.uptime.onionTimeoutSecs must be 8.";
        }
        {
          assertion = !um.enable || hostPaths.strictHostPath um.spoolPath;
          message = ''
            surmount.uptime.spoolPath must be a strict absolute host path
            (charset /[A-Za-z0-9._/-]+, no ".." or "//").
          '';
        }
        {
          assertion = !um.enable || !spoolInStore;
          message = "surmount.uptime.spoolPath must not be a /nix/store path.";
        }
        {
          assertion = !um.enable || hostPaths.strictHostPath um.postgresSocket;
          message = ''
            surmount.uptime.postgresSocket must be a strict absolute host path
            (charset /[A-Za-z0-9._/-]+, no ".." or "//").
          '';
        }
        {
          assertion = !um.enable || !postgresSocketInStore;
          message = "surmount.uptime.postgresSocket must not be a /nix/store path.";
        }
        {
          assertion = !um.enable || hostPaths.strictHostPath um.webhookKeyFile;
          message = ''
            surmount.uptime.webhookKeyFile must be a strict absolute host path
            (charset /[A-Za-z0-9._/-]+, no ".." or "//").
          '';
        }
        {
          assertion = !um.enable || !webhookKeyInStore;
          message = ''
            surmount.uptime.webhookKeyFile must not be a /nix/store path:
            the webhook signing key is host-local only.
          '';
        }
        {
          assertion = !um.enable || um.emailDestinations != [ ];
          message = "surmount.uptime.emailDestinations must be non-empty when enable is true.";
        }
        {
          assertion = !um.enable || lib.hasPrefix "https://" um.webhookUrl;
          message = "surmount.uptime.webhookUrl must start with https:// when enable is true.";
        }
      ];
    }

    (mkIf um.enable {
      users.groups.${group} = { };

      users.users.${user} = {
        isSystemUser = true;
        group = group;
        description = "Surmount uptime monitor";
        home = "/var/empty";
        createHome = false;
      };

      environment.systemPackages = [ um.package ];

      systemd.services.surmount-uptime-monitor = {
        description = "Surmount uptime monitor (mutual and external probes)";
        wantedBy = [ "multi-user.target" ];
        wants = [
          "network-online.target"
          "postgresql.service"
        ];
        after = [
          "network-online.target"
          "postgresql.service"
        ];
        serviceConfig = hardening
        // {
          Type = "simple";
          User = user;
          Group = group;
          ExecStartPre = "${pkgs.coreutils}/bin/test -x ${monitorBin}";
          ExecStart = "${monitorBin} --config ${configFile}";
          LoadCredential = [ "webhook-key:${um.webhookKeyFile}" ];
          Restart = "on-failure";
          RestartSec = "5s";
          StateDirectory = "surmount-uptime-monitor";
          StateDirectoryMode = "0700";
          RuntimeDirectory = "surmount-uptime-monitor";
          RuntimeDirectoryMode = "0750";
          ConfigurationDirectory = "surmount-uptime-monitor";
        };
      };
    })
  ];
}
