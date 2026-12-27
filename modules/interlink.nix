# Inter-node TLS 1.3 tunnel (default off). Binary surmount-interlink
# from crates/surmount-pg-ha. Listen 7443. Mutual auth. Prefers
# X25519MLKEM768. Declared streams only; undeclared names fail closed.
# Private keys are host files, never git, never /nix/store.
#
# L2-REG enrolls the package. This module does not edit crates.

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

  il = config.surmount.interlink;
  hostPaths = import ./lib/host-paths.nix { inherit lib; };

  declaredStreams = [
    "postgresql"
    "replication"
    "controller"
    "carbonado"
    "health"
  ];

  storePrefix =
    p: lib.hasPrefix "${builtins.storeDir}/" (toString p) || lib.hasPrefix "/nix/store/" (toString p);

  certInStore = storePrefix il.certPath;
  keyInStore = storePrefix il.keyPath;
  peerCertInStore = storePrefix il.peerCertPath;

  interlinkBin = "${il.package}/bin/surmount-interlink";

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
    listen_port = il.listenPort;
    tls = "1.3";
    kem = "X25519MLKEM768";
    mutual_auth = true;
    refuse_undeclared = true;
    streams = declaredStreams;
    sockets = lib.listToAttrs (
      map (name: {
        name = name;
        value = "${il.runtimeDir}/${name}.sock";
      }) declaredStreams
    );
    cert_path = il.certPath;
    peer_cert_path = il.peerCertPath;
    peer_address = il.peerAddress;
    firewall = "peer-only";
    carbonado_sock = "${il.runtimeDir}/carbonado.sock";
    controller_sock = "${il.runtimeDir}/controller.sock";
    postgresql_sock = "${il.runtimeDir}/postgresql.sock";
    replication_sock = "${il.runtimeDir}/replication.sock";
    health_sock = "${il.runtimeDir}/health.sock";
  };

  configFile = pkgs.writeText "surmount-interlink.json" (builtins.toJSON generatedConfig);
in
{
  options.surmount.interlink = {
    enable = mkEnableOption ''
      rustls TLS 1.3 inter-node tunnel. Default off. Independent of
      surmount.enable. Declared streams only
    '';

    package = mkOption {
      type = types.package;
      default = pkgs.writeText "surmount-interlink-unwired" "";
      defaultText = literalExpression "pkgs.surmount-pg-ha";
      description = ''
        Package with bin/surmount-interlink. Same crate as surmount-pg-ha.
        L2-REG enrolls it.
      '';
    };

    listenPort = mkOption {
      type = types.port;
      default = 7443;
      description = "TCP listen port. Firewall and systemd IPAddressAllow restrict to the peer.";
    };

    runtimeDir = mkOption {
      type = types.str;
      default = "/run/surmount-interlink";
      description = "Unix sockets for declared streams.";
    };

    certPath = mkOption {
      type = types.str;
      default = "/var/lib/surmount/secrets/interlink/cert.pem";
      description = "This host's TLS certificate. Quoted host path, never a Nix path literal of a secret file.";
    };

    keyPath = mkOption {
      type = types.str;
      default = "/var/lib/surmount/secrets/interlink/key.pem";
      description = "This host's TLS private key. Host-local, mode 0400, never /nix/store.";
    };

    peerCertPath = mkOption {
      type = types.str;
      default = "/var/lib/surmount/secrets/interlink/peer-cert.pem";
      description = "Peer certificate (public). Mutual auth.";
    };

    peerAddress = mkOption {
      type = types.str;
      default = "";
      description = "Peer IPv4 or IPv6. Required when enable is true. systemd IPAddressAllow.";
    };

    generatedConfig = mkOption {
      type = types.attrs;
      internal = true;
      readOnly = true;
      description = "Public interlink config (no private key bytes).";
    };
  };

  config = mkMerge [
    {
      surmount.interlink.generatedConfig = generatedConfig;

      assertions = [
        {
          assertion = !il.enable || il.listenPort == 7443;
          message = "surmount.interlink.listenPort must be 7443.";
        }
        {
          assertion = !il.enable || il.peerAddress != "";
          message = "surmount.interlink.peerAddress is required when enable is true.";
        }
        {
          assertion = !il.enable || !certInStore;
          message = "surmount.interlink.certPath must not be under /nix/store.";
        }
        {
          assertion = !il.enable || !keyInStore;
          message = "surmount.interlink.keyPath must not be under /nix/store. Host private keys never move.";
        }
        {
          assertion = !il.enable || !peerCertInStore;
          message = "surmount.interlink.peerCertPath must not be under /nix/store.";
        }
        {
          assertion = !il.enable || hostPaths.strictHostPath il.certPath;
          message = "surmount.interlink.certPath must be a strict absolute host path.";
        }
        {
          assertion = !il.enable || hostPaths.strictHostPath il.keyPath;
          message = "surmount.interlink.keyPath must be a strict absolute host path.";
        }
        {
          assertion = !il.enable || hostPaths.strictHostPath il.peerCertPath;
          message = "surmount.interlink.peerCertPath must be a strict absolute host path.";
        }
        {
          assertion = !il.enable || generatedConfig.refuse_undeclared;
          message = "surmount.interlink refuses undeclared streams.";
        }
      ];
    }

    (mkIf il.enable {
      users.groups.surmount-interlink = { };

      users.users.surmount-interlink = {
        isSystemUser = true;
        group = "surmount-interlink";
        description = "Surmount inter-node TLS 1.3 tunnel";
      };

      environment.systemPackages = [ il.package ];

      environment.etc."surmount/interlink.json".source = configFile;

      surmount.secrets.requiredHostPaths = [
        {
          path = il.certPath;
          kind = "file";
        }
        {
          path = il.keyPath;
          kind = "file";
        }
        {
          path = il.peerCertPath;
          kind = "file";
        }
      ];

      systemd.tmpfiles.rules = [
        "d /var/lib/surmount 0755 root root - -"
        "d /var/lib/surmount/secrets 0700 root root - -"
        "d /var/lib/surmount/secrets/interlink 0700 root root - -"
      ];

      systemd.services.surmount-interlink = {
        description = "Surmount TLS 1.3 inter-node tunnel";
        wantedBy = [ "multi-user.target" ];
        after = [ "network-online.target" ];
        wants = [ "network-online.target" ];
        serviceConfig = hardening // {
          Type = "simple";
          User = "root";
          Group = "surmount-interlink";
          ExecStart = "${interlinkBin} --cert ${il.certPath} --key ${il.keyPath} --listen-port ${toString il.listenPort} --peer-cert ${il.peerCertPath}";
          LoadCredential = [ "interlink-key:${il.keyPath}" ];
          Restart = "on-failure";
          RestartSec = "2s";
          RuntimeDirectory = "surmount-interlink";
          RuntimeDirectoryMode = "0750";
          ConfigurationDirectory = "surmount";
          IPAddressAllow = [ il.peerAddress ];
          IPAddressDeny = "any";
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
