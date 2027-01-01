# Surmount Heartwood seed (default off).
#
# radicle-node binds 127.0.0.1:8776. Onion .onion:8776 is T12 isolated
# Arti (heartwood-peer), not this module. Control socket stays
# $RAD_HOME/node/control.sock mode 0600 and is never an onion target.
# SOCKS is 127.0.0.1:9150 (Arti client). Onion AddressConfig is Proxy
# with that address. Direct outbound fallback is off. systemd IP
# restrictions keep traffic on loopback plus local sockets.
#
# Radicle key is /var/lib/surmount-heartwood/keys/radicle mode 0600,
# placed with `surmount-heartwood-ops init-key`. No systemd oneshot
# writes it. Do not copy per-host keys between horizon, surmount-1,
# and surmount-2. Never put them in git or /nix/store.
#
# Package pins: nix/packages/heartwood.nix (L2-REG enrolls
# pkgs.surmount-heartwood). Docs: docs/HEARTWOOD.md. T4 storage is not
# done. Constructor: radicle::surmount_store::open_from_profile().
#
# Handshake is TLS ALPN SURMOUNT-RAD/2 (SECURE_PROTOCOL_VERSION = 2).
# Gossip frame PROTOCOL_VERSION stays 1 (rad plus 0x01). Those are
# different fields. Named test handshake_alpn_is_v2_gossip_frame_stays_1.
#
# L2-REG leftover (do not edit flake.nix from T3): flake.nix does not
# overlay pkgs.surmount-heartwood, pkgs.surmount-heartwood-ops, or
# pkgs.surmount-git. Until those attrs exist, dest-eval uses writeText
# stand-ins. When overlay enrolls them, the option defaults pick the
# real packages (nodeBin is still ${package}/bin/radicle-node).
# allowPrivateRepos stays default false. Do not callPackage the
# crane derivation from this module (needs craneLib).

{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.surmount;
  hw = cfg.heartwood;
  inherit (lib)
    mkEnableOption
    mkIf
    mkMerge
    mkOption
    types
    literalExpression
    hasInfix
    hasPrefix
    hasSuffix
    removePrefix
    ;

  hostPaths = import ./lib/host-paths.nix { inherit lib; };

  user = "surmount-heartwood";
  group = "surmount-heartwood";

  controlSocket = "${hw.home}/node/control.sock";
  keyPath = "${hw.home}/keys/radicle";
  listen = "${hw.listenAddress}:${toString hw.peerPort}";

  stripUnix = t: removePrefix "unix:" (removePrefix "UNIX:" t);

  targetHitsForbidden =
    raw:
    let
      t = stripUnix raw;
    in
    t == controlSocket
    || hasInfix "control.sock" t
    || t == hw.home
    || hasPrefix (hw.home + "/") t;

  forbiddenOnionMappings = lib.filter (m: targetHitsForbidden (m.target or "")) hw.onionMappings;

  hasForbiddenOnionMapping = forbiddenOnionMappings != [ ];

  forbiddenOnionMessage = "heartwood_control_socket_local_only: onion mapping to control.sock or Heartwood home is rejected";

  looksLikeSecretMaterial =
    v:
    let
      beginPrivNeedle = "BEGIN " + "PRIVATE";
      beginOpenNeedle = "BEGIN " + "OPENSSH";
      privKeyNeedle = "PRIVATE" + " KEY";
    in
    hasInfix beginPrivNeedle v
    || hasInfix beginOpenNeedle v
    || hasInfix privKeyNeedle v;

  peerLooksSecret = lib.any (
    p: looksLikeSecretMaterial (p.nodeId or "") || looksLikeSecretMaterial (p.address or "")
  ) hw.peers;

  keyPathInStore = hasPrefix "/nix/store/" keyPath || hasPrefix "${builtins.storeDir}/" keyPath;

  isLoopback =
    addr:
    addr == "127.0.0.1"
    || addr == "::1"
    || addr == "localhost"
    || hasPrefix "127." addr;

  socksIsLoopback =
    let
      host = builtins.head (lib.splitString ":" hw.socksProxy);
    in
    isLoopback host;

  connect = map (p: "${p.nodeId}@${p.address}") hw.peers;

  onionConfig = {
    mode = "proxy";
    address = hw.socksProxy;
  };

  nodeConfig = {
    alias = hw.alias;
    listen = [ listen ];
    proxy = hw.socksProxy;
    onion = onionConfig;
    seedingPolicy = {
      default = hw.defaultSeedingPolicy;
    };
    peers = {
      type = "static";
    };
    connect = connect;
    network = "main";
    allowPrivateRepos = hw.allowPrivateRepos;
    directOutboundFallback = false;
  };

  generatedConfig = {
    alias = hw.alias;
    listen = [ listen ];
    listenAddress = hw.listenAddress;
    peerPort = hw.peerPort;
    socksProxy = hw.socksProxy;
    proxy = hw.socksProxy;
    onion = onionConfig;
    defaultSeedingPolicy = hw.defaultSeedingPolicy;
    allowPrivateRepos = hw.allowPrivateRepos;
    peers = hw.peers;
    connect = connect;
    home = hw.home;
    radHome = hw.home;
    controlSocket = controlSocket;
    controlSocketMode = "0600";
    keyPath = keyPath;
    keyMode = "0600";
    onionMappings = hw.onionMappings;
    directOutboundFallback = false;
    transport = {
      tls = "1.3";
      alpn = "SURMOUNT-RAD/2";
      handshakeVersion = 2;
      gossipFrameVersion = 1;
      mutualClientAuth = true;
      rejectLegacyVersion1 = true;
      rejectPlaintext = true;
      rejectDowngrade = true;
    };
    node = nodeConfig;
  };

  checkedConfig =
    if hasForbiddenOnionMapping then throw forbiddenOnionMessage else generatedConfig;

  configFile = pkgs.writeText "surmount-heartwood-config.json" (builtins.toJSON nodeConfig);

  nodeBin = "${hw.package}/bin/radicle-node";
  opsBin = "${hw.opsPackage}/bin/surmount-heartwood-ops";

  hardening = {
    ProtectSystem = "strict";
    PrivateTmp = true;
    NoNewPrivileges = true;
    RestrictAddressFamilies = [
      "AF_UNIX"
      "AF_INET"
      "AF_INET6"
    ];
    IPAddressAllow = [
      "127.0.0.0/8"
      "::1"
    ];
    IPAddressDeny = [ "any" ];
    ProtectHome = true;
    ProtectKernelTunables = true;
    ProtectControlGroups = true;
    MemoryDenyWriteExecute = true;
    RestrictSUIDSGID = true;
    LockPersonality = true;
    UMask = "0077";
  };
in
{
  options.surmount.heartwood = {
    enable = mkEnableOption ''
      Heartwood (Radicle) seed. Default off. Independent of surmount.enable.
      Listen is loopback 127.0.0.1:8776. Control socket is local 0600
    '';

    package = mkOption {
      type = types.package;
      # callPackage needs craneLib (flake overlay). Until L2-REG enrolls
      # pkgs.surmount-heartwood, dest-eval uses the writeText stand-in.
      # When the overlay attr exists, this default is the real package.
      # nodeBin is still ${hw.package}/bin/radicle-node.
      default = pkgs.surmount-heartwood or (pkgs.writeText "surmount-heartwood-unwired" "");
      defaultText = literalExpression "pkgs.surmount-heartwood";
      description = ''
        Package with bin/radicle-node (and rad, git-remote-rad). L2-REG
        enrolls pkgs.surmount-heartwood from nix/packages/heartwood.nix.
      '';
    };

    opsPackage = mkOption {
      type = types.package;
      # Same overlay gate as package. opsBin is still
      # ${hw.opsPackage}/bin/surmount-heartwood-ops (check-key-file).
      default = pkgs.surmount-heartwood-ops or (pkgs.writeText "surmount-heartwood-ops-unwired" "");
      defaultText = literalExpression "pkgs.surmount-heartwood-ops";
      description = ''
        Package with bin/surmount-heartwood-ops (init-key, check-key-file).
        Place /var/lib/surmount-heartwood/keys/radicle with init-key. No
        systemd oneshot writes that file. L2-REG enrolls the crate bin.
      '';
    };

    git = mkOption {
      type = types.package;
      default = pkgs.surmount-git or (pkgs.writeText "surmount-git-unwired" "");
      defaultText = literalExpression "pkgs.surmount-git";
      description = ''
        Git on PATH for radicle-node. T5 / L2-REG enrolls pkgs.surmount-git
        (2.54+). Heartwood, radicle-httpd, Git Bolt, and backup checks use
        the same Git package.
      '';
    };

    home = mkOption {
      type = types.str;
      default = "/var/lib/surmount-heartwood";
      description = "RAD_HOME. Mode 0700. Keys and control.sock live under this tree.";
    };

    listenAddress = mkOption {
      type = types.str;
      default = "127.0.0.1";
      description = "Peer bind address. Product default is loopback. T12 maps onion 8776 here.";
    };

    peerPort = mkOption {
      type = types.port;
      default = 8776;
      description = "Peer TCP port. Isolated onion heartwood-peer publishes 8776 to this port.";
    };

    socksProxy = mkOption {
      type = types.str;
      default = "127.0.0.1:9150";
      description = "Arti SOCKS5 proxy. Config.proxy and onion AddressConfig::Proxy both use this.";
    };

    defaultSeedingPolicy = mkOption {
      type = types.enum [
        "block"
        "allow"
      ];
      default = "block";
      description = "Radicle default seeding policy. Product default is block.";
    };

    allowPrivateRepos = mkOption {
      type = types.bool;
      default = false;
      description = ''
        Allow private repositories on this seed. Default false (required).
        Fail closed when false.
      '';
    };

    peers = mkOption {
      type = types.listOf (
        types.submodule {
          options = {
            nodeId = mkOption {
              type = types.str;
              description = "Peer Node ID (public DID-style id). Not a private key.";
            };
            address = mkOption {
              type = types.str;
              description = "Peer onion address (public). Example: abc.onion:8776.";
            };
          };
        }
      );
      default = [ ];
      description = "Peers to keep connected. Node ID plus onion address. Public data only.";
    };

    alias = mkOption {
      type = types.str;
      default = "surmount";
      description = "Radicle node alias in config.json.";
    };

    onionMappings = mkOption {
      type = types.listOf (
        types.submodule {
          options = {
            nickname = mkOption {
              type = types.str;
              description = "Isolated onion nickname (T12 catalog).";
            };
            virtualPort = mkOption {
              type = types.port;
              default = 8776;
              description = "Onion virtual port. Peer onion is 8776. Not a Unix socket.";
            };
            target = mkOption {
              type = types.str;
              description = ''
                Backend target. Must be 127.0.0.1:8776 (or another loopback
                TCP target). Evaluation rejects control.sock and any path
                under Heartwood home.
              '';
            };
          };
        }
      );
      default = [ ];
      description = ''
        Declared onion backends for this seed. T12 publishes 8776 to
        127.0.0.1:8776. Evaluation throws if any target is control.sock
        or the Heartwood home tree.
      '';
    };

    generatedConfig = mkOption {
      type = types.attrs;
      internal = true;
      readOnly = true;
      description = "Rendered Heartwood config as a Nix value (tests/heartwood-module.nix).";
    };
  };

  config = mkMerge [
    { surmount.heartwood.generatedConfig = checkedConfig; }

    {
      assertions = [
        {
          assertion = !hasForbiddenOnionMapping;
          message = forbiddenOnionMessage;
        }
      ];
    }

    (mkIf hw.enable {
      assertions = [
        {
          assertion = hostPaths.strictHostPath hw.home;
          message = ''
            surmount.heartwood.home must be a strict absolute host path
            (charset /[A-Za-z0-9._/-]+, no ".." or "//").
          '';
        }
        {
          assertion = hostPaths.strictHostPath keyPath;
          message = "surmount.heartwood key path must be a strict absolute host path.";
        }
        {
          assertion = hostPaths.strictHostPath controlSocket;
          message = "surmount.heartwood control socket must be a strict absolute host path.";
        }
        {
          assertion = !keyPathInStore;
          message = "surmount.heartwood key path must not be under /nix/store. Per-host keys are never copied into the store.";
        }
        {
          assertion = !peerLooksSecret;
          message = "surmount.heartwood.peers must be public Node IDs and onion addresses only. No private key material.";
        }
        {
          assertion = isLoopback hw.listenAddress;
          message = "surmount.heartwood.listenAddress must be loopback (127.0.0.1). T12 maps the peer onion to that bind.";
        }
        {
          assertion = socksIsLoopback;
          message = "surmount.heartwood.socksProxy must be a loopback SOCKS address (default 127.0.0.1:9150).";
        }
        {
          assertion = hw.peerPort == 8776;
          message = "surmount.heartwood.peerPort must be 8776 (isolated onion heartwood-peer).";
        }
        {
          assertion = !hasSuffix "control.sock" hw.socksProxy;
          message = "surmount.heartwood.socksProxy must not be control.sock.";
        }
        {
          assertion = hw.home == "/var/lib/surmount-heartwood" || hostPaths.strictHostPath hw.home;
          message = "surmount.heartwood.home must stay a host path, never a store path.";
        }
      ];

      surmount.secrets.requiredHostPaths = [
        {
          path = keyPath;
          kind = "file";
        }
      ];

      users.groups.${group} = { };

      users.users.${user} = {
        isSystemUser = true;
        group = group;
        description = "Surmount Heartwood seed";
        home = hw.home;
        createHome = false;
        shell = "/run/current-system/sw/bin/nologin";
      };

      environment.systemPackages = [
        hw.package
        hw.opsPackage
        hw.git
      ];

      environment.etc."surmount-heartwood/config.json".source = configFile;

      systemd.tmpfiles.rules = [
        "d ${hw.home} 0700 ${user} ${group} - -"
        "d ${hw.home}/keys 0700 ${user} ${group} - -"
        "d ${hw.home}/node 0700 ${user} ${group} - -"
        "d ${hw.home}/storage 0700 ${user} ${group} - -"
      ];

      systemd.sockets.surmount-heartwood-control = {
        description = "Surmount Heartwood control socket (local 0600, never an onion)";
        wantedBy = [ "sockets.target" ];
        socketConfig = {
          ListenStream = controlSocket;
          SocketUser = user;
          SocketGroup = group;
          SocketMode = "0600";
          DirectoryMode = "0700";
          RemoveOnStop = false;
        };
      };

      systemd.services.surmount-heartwood = {
        description = "Surmount Heartwood seed (radicle-node)";
        wantedBy = [ "multi-user.target" ];
        requires = [ "surmount-heartwood-control.socket" ];
        after = [
          "surmount-heartwood-control.socket"
          "network-online.target"
        ];
        wants = [ "network-online.target" ];
        environment = {
          RAD_HOME = hw.home;
          RADICLE_ALLOW_PRIVATE_REPOS = if hw.allowPrivateRepos then "1" else "0";
          RADICLE_DIRECT_OUTBOUND = "0";
          PATH = "${hw.git}/bin:/run/current-system/sw/bin";
        };
        serviceConfig = hardening
        // {
          Type = "simple";
          User = user;
          Group = group;
          WorkingDirectory = hw.home;
          ExecStartPre = [
            "+${opsBin} check-key-file --path ${lib.escapeShellArg keyPath}"
          ];
          ExecStart = "${nodeBin} --config /etc/surmount-heartwood/config.json --listen ${listen} --force";
          Restart = "always";
          RestartSec = 3;
          ReadWritePaths = [ hw.home ];
          ConfigurationDirectory = "surmount-heartwood";
        }
        // lib.optionalAttrs (hw.home == "/var/lib/surmount-heartwood") {
          StateDirectory = "surmount-heartwood";
          StateDirectoryMode = "0700";
        };
      };
    })
  ];
}
