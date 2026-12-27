# Public HA ingress (spec 5.1). Owns 80, 443, and mail public ports when
# surmount.ha.enable. Slot adapters stay on 127.31/127.32. Does not declare
# enable, activeSlot, or services (ha-service-backends.nix). Does not declare
# link (ha-link.nix). Default quorum.mode is manual-fenced.

{
  config,
  lib,
  pkgs,
  ...
}:
let
  inherit (lib)
    literalExpression
    mapAttrs
    mkIf
    mkMerge
    mkOption
    types
    ;

  hostPaths = import ./lib/host-paths.nix { inherit lib; };
  ha = config.surmount.ha;

  storePrefix =
    p: lib.hasPrefix "${builtins.storeDir}/" (toString p) || lib.hasPrefix "/nix/store/" (toString p);

  quorumPeerType = types.submodule {
    options = {
      node = mkOption {
        type = types.enum [
          "surmount-1"
          "surmount-2"
          "surmount-witness"
        ];
        description = "Peer node id. Wire strings match spec section 3.";
      };
      overlayAddress = mkOption {
        type = types.str;
        description = "WireGuard overlay address for this peer (host-local).";
      };
      ed25519Public = mkOption {
        type = types.str;
        default = "";
        description = "Ed25519 verifying key hex. Public only.";
      };
      mtlsCert = mkOption {
        type = types.str;
        default = "";
        description = "Peer rustls certificate DER hex. Public only. Never a private key.";
      };
      wireguardPublic = mkOption {
        type = types.nullOr types.str;
        default = null;
        description = "WireGuard public key hex or null. Public only.";
      };
    };
  };

  generatedQuorumPeers = mapAttrs (_n: p: {
    node = p.node;
    overlay_address = p.overlayAddress;
    ed25519_public = p.ed25519Public;
    wireguard_public = p.wireguardPublic;
    mtls_cert = p.mtlsCert;
  }) ha.quorum.peers;

  generatedServices = mapAttrs (_n: s: {
    enable = s.enable;
    index = s.index;
    kind = s.kind;
    commit = s.commit;
    listeners = map (l: {
      port = l.port;
      protocol = l.protocol;
    }) s.listeners;
    health_path = s.healthPath;
  }) ha.services;

  generatedLinkPeers = mapAttrs (_n: p: {
    node = p.node;
    overlay_address = p.overlayAddress;
    wireguard_public = p.wireguardPublic;
    endpoint = p.endpoint;
    persistent_keepalive = p.persistentKeepalive;
  }) ha.link.peers;

  generatedConfig = {
    enable = ha.enable;
    node = ha.node;
    primary_node = ha.primaryNode;
    secondary_node = ha.secondaryNode;
    drain_seconds = ha.drainSeconds;
    quorum = {
      mode = ha.quorum.mode;
      peers = generatedQuorumPeers;
      operator_public_key = ha.quorum.operatorPublicKey;
    };
    services = generatedServices;
    link = {
      enable = ha.link.enable;
      interface = ha.link.interface;
      listen_port = ha.link.listenPort;
      overlay_address = ha.link.overlayAddress;
      private_key_file = ha.link.privateKeyFile;
      mtls_key_file = ha.link.mtlsKeyFile;
      peers = generatedLinkPeers;
    };
    control_sock = ha.controlSock;
    active_slot = ha.activeSlot;
    epoch = ha.epoch;
  };

  configFile = pkgs.writeText "surmount-ingress-router.json" (builtins.toJSON generatedConfig);

  pkgSet = ha.package != null;
  ingressBin = if pkgSet then lib.getExe ha.package else "";

  hasWitnessPeer = builtins.any (p: p.node == "surmount-witness") (
    lib.attrValues ha.quorum.peers
  );

  secretsDir = "/var/lib/surmount/secrets/ha";
in
{
  imports = [
    ./ha-service-backends.nix
    ./ha-link.nix
  ];

  options.surmount.ha = {
    node = mkOption {
      type = types.enum [
        "surmount-1"
        "surmount-2"
        "surmount-witness"
      ];
      default = "surmount-1";
      description = "This host. Host-local should set the real node id.";
    };

    primaryNode = mkOption {
      type = types.str;
      default = "surmount-1";
      description = "Must stay surmount-1. Ingress prefers this node when both are healthy.";
    };

    secondaryNode = mkOption {
      type = types.str;
      default = "surmount-2";
      description = "Must stay surmount-2.";
    };

    drainSeconds = mkOption {
      type = types.ints.unsigned;
      default = 60;
      description = "Drain window after switch. Must be exactly 60.";
    };

    epoch = mkOption {
      type = types.ints.unsigned;
      default = 0;
      description = "Starting route epoch. Replacements with a lower epoch are fenced.";
    };

    controlSock = mkOption {
      type = types.str;
      default = "/run/surmount-ingress/control.sock";
      description = "Unix control socket (mode 0660, group surmount-ha-control).";
    };

    package = mkOption {
      type = types.nullOr types.package;
      default = pkgs.surmount-ingress-router or null;
      defaultText = literalExpression "pkgs.surmount-ingress-router or null";
      description = ''
        surmount-ingress-router package. L2-REG overlays
        pkgs.surmount-ingress-router. Null refuses to start the unit.
      '';
    };

    quorum = {
      mode = mkOption {
        type = types.enum [
          "manual-fenced"
          "witness"
        ];
        default = "manual-fenced";
        description = ''
          Default manual-fenced. Witness-capable types stay. Promote requires
          surmount-ingress-router promote --fence-proof in this mode.
        '';
      };

      peers = mkOption {
        type = types.attrsOf quorumPeerType;
        default = { };
        description = "Named quorum peers. Witness mode needs a surmount-witness peer.";
      };

      operatorPublicKey = mkOption {
        type = types.nullOr types.str;
        default = null;
        description = "Operator verifying key hex. Never a private key.";
      };
    };
  };

  config = mkMerge [
    {
      assertions = [
        {
          assertion = (!ha.enable) || ha.primaryNode == "surmount-1";
          message = "surmount.ha.primaryNode must be surmount-1.";
        }
        {
          assertion = (!ha.enable) || ha.secondaryNode == "surmount-2";
          message = "surmount.ha.secondaryNode must be surmount-2.";
        }
        {
          assertion = (!ha.enable) || ha.drainSeconds == 60;
          message = "surmount.ha.drainSeconds must be 60.";
        }
        {
          assertion = (!ha.enable) || pkgSet;
          message = ''
            surmount.ha.enable is true but surmount.ha.package is null.
            L2-REG must overlay pkgs.surmount-ingress-router.
          '';
        }
        {
          assertion = (!ha.enable) || ha.quorum.mode != "witness" || hasWitnessPeer;
          message = "quorum.mode=witness requires a named surmount-witness peer.";
        }
        {
          assertion = (!ha.enable) || hostPaths.strictHostPath ha.controlSock;
          message = "surmount.ha.controlSock must be a strict absolute host path.";
        }
        {
          assertion = (!ha.enable) || !(storePrefix ha.controlSock);
          message = "surmount.ha.controlSock must not be under /nix/store.";
        }
      ];
    }

    (mkIf ha.enable {
      users.groups.surmount-ha-control = { };
      users.users.surmount-ingress = {
        isSystemUser = true;
        group = "surmount-ha-control";
        description = "Public HA ingress router";
      };

      systemd.tmpfiles.rules = [
        "d /run/surmount-ingress 0750 surmount-ingress surmount-ha-control -"
        "d /var/lib/surmount 0755 root root -"
        "d /var/lib/surmount/ingress 0750 surmount-ingress surmount-ha-control -"
        "d /var/lib/surmount/ingress/mtls 0750 surmount-ingress surmount-ha-control -"
        "d /var/lib/surmount/secrets 0700 root root -"
        "d ${secretsDir} 0700 root root -"
      ];

      environment.etc."surmount/ingress-router.json".source = configFile;

      systemd.services.surmount-ingress-keys = mkIf pkgSet {
        description = "Generate this host HA mTLS and WireGuard seeds (never copy)";
        wantedBy = [ "multi-user.target" ];
        before = [ "surmount-ingress-router.service" ];
        after = [
          "local-fs.target"
          "systemd-tmpfiles-setup.service"
        ];
        serviceConfig = {
          Type = "oneshot";
          RemainAfterExit = true;
          ExecStart = "${ingressBin} keys init --node ${lib.escapeShellArg ha.node} --secrets-dir ${lib.escapeShellArg secretsDir}";
          User = "root";
          NoNewPrivileges = true;
          PrivateTmp = true;
          ProtectSystem = "strict";
          ReadWritePaths = [ secretsDir ];
          ProtectKernelTunables = true;
          ProtectKernelModules = true;
          ProtectControlGroups = true;
          RestrictNamespaces = true;
          LockPersonality = true;
          MemoryDenyWriteExecute = true;
        };
      };

      systemd.services.surmount-ingress-router = mkIf pkgSet {
        description = "Surmount public ingress router (blue/green HA)";
        wantedBy = [ "multi-user.target" ];
        after = [
          "network-online.target"
          "surmount-ingress-keys.service"
        ];
        wants = [ "network-online.target" ];
        requires = [ "surmount-ingress-keys.service" ];
        serviceConfig = {
          Type = "simple";
          ExecStart = "${ingressBin} run --config /etc/surmount/ingress-router.json --mtls-identity-dir /var/lib/surmount/ingress/mtls";
          User = "surmount-ingress";
          Group = "surmount-ha-control";
          RuntimeDirectory = "surmount-ingress";
          RuntimeDirectoryMode = "0750";
          StateDirectory = "surmount/ingress";
          StateDirectoryMode = "0750";
          AmbientCapabilities = "CAP_NET_BIND_SERVICE";
          CapabilityBoundingSet = "CAP_NET_BIND_SERVICE";
          NoNewPrivileges = true;
          PrivateTmp = true;
          ProtectSystem = "strict";
          ProtectHome = true;
          ReadWritePaths = [
            "/run/surmount-ingress"
            "/var/lib/surmount/ingress"
            secretsDir
          ];
          ProtectKernelTunables = true;
          ProtectKernelModules = true;
          ProtectControlGroups = true;
          RestrictNamespaces = true;
          LockPersonality = true;
          MemoryDenyWriteExecute = true;
          RestrictRealtime = true;
          SystemCallArchitectures = "native";
          UMask = "0077";
        };
      };

      networking.nftables.tables.surmount-ha-slots = {
        family = "inet";
        content = ''
          chain output {
            type filter hook output priority 0; policy accept;
            ip daddr { 127.31.0.0/16, 127.32.0.0/16 } skuid != 0 skuid != surmount-ingress drop
          }
        '';
      };
    })
  ];
}
