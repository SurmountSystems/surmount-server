# HA WireGuard overlay plus mTLS path options (spec 5.2).
# Interface smha0, UDP 51871, overlay /32 addresses. Private keys stay on
# this host (generatePrivateKeyFile, never git, never /nix/store).
# Does not declare surmount.ha.enable or ingress routing options.

{
  config,
  lib,
  ...
}:
let
  inherit (lib)
    concatStringsSep
    mkEnableOption
    mkIf
    mkMerge
    mkOption
    types
    ;

  hostPaths = import ./lib/host-paths.nix { inherit lib; };
  ha = config.surmount.ha;
  link = ha.link;

  storePrefix =
    p: lib.hasPrefix "${builtins.storeDir}/" (toString p) || lib.hasPrefix "/nix/store/" (toString p);

  peerType = types.submodule {
    options = {
      node = mkOption {
        type = types.enum [
          "surmount-1"
          "surmount-2"
          "surmount-witness"
        ];
        description = "Peer node id.";
      };
      overlayAddress = mkOption {
        type = types.str;
        description = "Peer overlay CIDR, /32 (host-local).";
      };
      wireguardPublic = mkOption {
        type = types.str;
        default = "";
        description = "Peer WireGuard public key. Public only.";
      };
      endpoint = mkOption {
        type = types.nullOr types.str;
        default = null;
        description = "host:51871 underlay endpoint. Host-local. Null means no endpoint.";
      };
      persistentKeepalive = mkOption {
        type = types.nullOr types.ints.unsigned;
        default = 25;
        description = "PersistentKeepalive seconds, or null to omit.";
      };
    };
  };

  wgPeers = lib.mapAttrsToList (_n: p: {
    publicKey = p.wireguardPublic;
    allowedIPs = [ p.overlayAddress ];
    endpoint = p.endpoint;
    persistentKeepalive = p.persistentKeepalive;
  }) (filterAttrs (_n: p: p.wireguardPublic != "") link.peers);

  filterAttrs = lib.filterAttrs;

  wgEnabled = link.enable;
in
{
  options.surmount.ha.link = {
    enable = mkEnableOption ''
      WireGuard overlay smha0 for HA replication, control, and probes.
      Default off. Host-local sets overlay addresses and peer endpoints.
    '';

    interface = mkOption {
      type = types.str;
      default = "smha0";
      description = "WireGuard interface name.";
    };

    listenPort = mkOption {
      type = types.port;
      default = 51871;
      description = "UDP listen port. Firewall accepts this only from pinned peer addresses.";
    };

    overlayAddress = mkOption {
      type = types.str;
      default = "";
      description = ''
        This host overlay CIDR. Host-local: 10.77.0.1/32, 10.77.0.2/32, or
        10.77.0.3/32. Empty refuses to start the interface.
      '';
    };

    privateKeyFile = mkOption {
      type = types.str;
      default = "/var/lib/surmount/secrets/ha/wireguard.key";
      description = "Host-local WireGuard private key path. Never a Nix path literal.";
    };

    mtlsKeyFile = mkOption {
      type = types.str;
      default = "/var/lib/surmount/secrets/ha/mtls-ed25519.key";
      description = "Host-local Ed25519 mTLS seed path. Never a Nix path literal.";
    };

    generatePrivateKeyFile = mkOption {
      type = types.bool;
      default = true;
      description = "Mint the WireGuard private key on this host if the file is missing.";
    };

    peers = mkOption {
      type = types.attrsOf peerType;
      default = { };
      description = "Named overlay peers. allowedIPs stay /32. Public keys only.";
    };

    allowedPeerAddresses = mkOption {
      type = types.listOf types.str;
      default = [ ];
      description = ''
        Underlay IPv4 addresses allowed to send UDP 51871. Host-local.
        Empty means the port stays closed.
      '';
    };
  };

  config = mkMerge [
    {
      assertions = [
        {
          assertion = (!wgEnabled) || link.interface == "smha0";
          message = "surmount.ha.link.interface must be smha0.";
        }
        {
          assertion = (!wgEnabled) || link.listenPort == 51871;
          message = "surmount.ha.link.listenPort must be 51871.";
        }
        {
          assertion = (!wgEnabled) || link.overlayAddress != "";
          message = "surmount.ha.link.overlayAddress must be set on the host (10.77.0.1/32, 10.77.0.2/32, or 10.77.0.3/32).";
        }
        {
          assertion = (!wgEnabled) || hostPaths.strictHostPath link.privateKeyFile;
          message = "surmount.ha.link.privateKeyFile must be a strict absolute host path.";
        }
        {
          assertion = (!wgEnabled) || hostPaths.strictHostPath link.mtlsKeyFile;
          message = "surmount.ha.link.mtlsKeyFile must be a strict absolute host path.";
        }
        {
          assertion = (!wgEnabled) || !(storePrefix link.privateKeyFile);
          message = "surmount.ha.link.privateKeyFile must not be under /nix/store.";
        }
        {
          assertion = (!wgEnabled) || !(storePrefix link.mtlsKeyFile);
          message = "surmount.ha.link.mtlsKeyFile must not be under /nix/store.";
        }
      ];
    }

    (mkIf wgEnabled {
      systemd.tmpfiles.rules = [
        "d /var/lib/surmount 0755 root root -"
        "d /var/lib/surmount/secrets 0700 root root -"
        "d /var/lib/surmount/secrets/ha 0700 root root -"
      ];

      networking.wireguard.enable = true;
      networking.wireguard.interfaces.${link.interface} = {
        ips = [ link.overlayAddress ];
        listenPort = link.listenPort;
        privateKeyFile = link.privateKeyFile;
        generatePrivateKeyFile = link.generatePrivateKeyFile;
        peers = wgPeers;
      };

      networking.firewall.extraInputRules = concatStringsSep "\n" (
        map (ip: "ip saddr ${ip} udp dport ${toString link.listenPort} accept") link.allowedPeerAddresses
      );
    })
  ];
}
