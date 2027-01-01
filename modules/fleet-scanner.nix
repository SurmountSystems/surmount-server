# fleet-scanner (default off).
#
# Operator-facing name is fleet-scanner. Specs never use that token.
# 0017 names a service on the designated server host. It does not name
# systemd. Mapping onto systemd.timers.surmount-fleet-scanner is inferred.
# 0018 Radars SHALL wake on cron. Mapping that onto OnCalendar is inferred.
#
# Ingest uses stored 0015 fleet-probe rows already on this host. Ingest
# SHALL NOT open a socket. The service MUST NOT open a network listener.
# Independent of surmount.enable. This file does not set enable on live
# hosts. Mail-host timers such as speedtest stay the default-off pattern.
#
# Package: overlay pkgs.fleet-scanner when enrolled. Default null so
# dest-eval of this module does not wait on the CLI package.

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

  cfg = config.surmount.fleetScanner;
  scannerBin = "${cfg.package}/bin/fleet-scanner";
in
{
  options.surmount.fleetScanner = {
    enable = mkEnableOption ''
      fleet-scanner oneshot timer (ingest stored 0015 fleet-probe rows).
      Default off. Independent of surmount.enable. This module does not
      enable live hosts
    '';

    package = mkOption {
      type = types.nullOr types.package;
      default = pkgs.fleet-scanner or null;
      defaultText = literalExpression "pkgs.fleet-scanner or null";
      description = ''
        Package with bin/fleet-scanner. Required when enable is true.
        Null while default-off so eval does not wait on the CLI overlay.
      '';
    };

    onCalendar = mkOption {
      type = types.str;
      default = "hourly";
      description = ''
        systemd OnCalendar for surmount-fleet-scanner.timer (0018 Radars
        wake on cron; mapping inferred).
      '';
    };
  };

  config = mkMerge [
    {
      assertions = [
        {
          assertion = !cfg.enable || cfg.package != null;
          message = ''
            surmount.fleetScanner.package must be set when
            surmount.fleetScanner.enable is true (bin/fleet-scanner).
            Default-off leaves package null so eval does not wait on
            the CLI overlay.
          '';
        }
      ];
    }

    (mkIf cfg.enable {
      systemd.services.surmount-fleet-scanner = {
        description = "fleet-scanner ingest of stored fleet-probe rows";
        serviceConfig = {
          Type = "oneshot";
          ExecStart = scannerBin;
          DynamicUser = true;
          SyslogIdentifier = "surmount-fleet-scanner";
          StandardOutput = "journal";
          StandardError = "journal";
          NoNewPrivileges = true;
          PrivateTmp = true;
          PrivateNetwork = true;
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
          UMask = "0077";
          # Ingest is local stored rows. No AF_INET/AF_INET6. No listener.
          RestrictAddressFamilies = [ "AF_UNIX" ];
          IPAddressDeny = "any";
        };
      };

      systemd.timers.surmount-fleet-scanner = {
        description = "Periodic fleet-scanner ingest";
        wantedBy = [ "timers.target" ];
        timerConfig = {
          OnCalendar = cfg.onCalendar;
          Persistent = true;
          Unit = "surmount-fleet-scanner.service";
        };
      };
    })
  ];
}
