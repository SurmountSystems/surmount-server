# Wrap imported services.splora for remote JSON-RPC indexers.
# Host-local knobs. Sample host stays off. Cookie bytes never belong here.
# Heartwood spec 7.5 (T9): independent indexers per enabled network on each
# host; independent chain sources (loopback on that host, or a remote that
# is not the peer); never expose chain RPC through a public onion.
# Imported instance options (be3603d) already have cookieFile, daemonRpcAddr,
# jsonrpcImport, publicHealth, daemonDir = null, db cache 24, and
# httpSocketFile /run/splora/${name}.http.sock. The one-instance wrap still
# maps surmount.sploraIndexer when that knob is on. Host-local may enable
# several services.splora.instances instead. Instance and unit names are
# static (mkIf per allowed name) so eval does not interpolate config into
# attr keys.
# Toolchain pin is nix/splora-toolchain.nix (consume; do not rewrite).

{
  config,
  lib,
  options,
  ...
}:
let
  inherit (lib)
    mkIf
    mkMerge
    mkOption
    optionals
    types
    ;
  hostPaths = import ./lib/host-paths.nix { inherit lib; };
  cfg = config.surmount;
  idx = cfg.sploraIndexer;
  hasSplora = options.services ? splora;
  allowedNames = [
    "mainnet"
    "testnet3"
    "testnet4"
    "mutinynet"
    "liquid"
  ];
  liveDefaultNames = [
    "testnet3"
    "testnet4"
    "mutinynet"
    "liquid"
  ];

  onionNever = [
    "daemonRpcAddr"
    "cookieFile"
    "json-rpc"
    "18332"
    "48332"
    "38332"
    "7041"
    "8332"
    "/run/splora/queue.sock"
  ];

  isLoopbackHost =
    host:
    host == "127.0.0.1"
    || host == "::1"
    || host == "localhost"
    || lib.hasPrefix "127." host;

  rpcHostOf =
    addr:
    let
      parts = lib.splitString ":" addr;
    in
    if parts == [ ] then
      ""
    else
      lib.head parts;

  rpcPortOf =
    addr:
    let
      parts = lib.splitString ":" addr;
    in
    if builtins.length parts < 2 then
      ""
    else
      lib.last parts;

  sploraSvc =
    if hasSplora then
      config.services.splora
    else
      {
        enable = false;
        queueEnable = false;
        metadataBackend = "postgresql";
        instances = { };
      };

  wrapOn = idx.enable or false;

  instanceEnabled =
    name:
    let
      inst = sploraSvc.instances.${name} or { };
    in
    (inst.enable or false)
    || (wrapOn && idx.instanceName == name);

  enabledNames = builtins.filter instanceEnabled allowedNames;

  rpcAddrOf =
    name:
    let
      inst = sploraSvc.instances.${name} or { };
    in
    if wrapOn && idx.instanceName == name && idx.daemonRpcAddr != "" then
      idx.daemonRpcAddr
    else
      inst.daemonRpcAddr or "";

  cookieOf =
    name:
    let
      inst = sploraSvc.instances.${name} or { };
    in
    if wrapOn && idx.instanceName == name && idx.cookieFile != "" then
      idx.cookieFile
    else
      inst.cookieFile or "";

  enabledRpcAddrs = builtins.filter (a: a != "") (map rpcAddrOf enabledNames);

  peerHosts = idx.peerChainRpcHosts or [ ];

  sharedPeerRpc =
    builtins.filter (
      addr:
      let
        host = rpcHostOf addr;
      in
      host != "" && !(isLoopbackHost host) && builtins.elem host peerHosts
    ) enabledRpcAddrs;

  stripUnix = t: lib.removePrefix "unix:" (lib.removePrefix "UNIX:" t);

  targetHitsRpc =
    raw:
    let
      t = lib.toLower (stripUnix raw);
    in
    builtins.any (p: lib.hasInfix (lib.toLower p) t) onionNever
    || builtins.any (addr: addr != "" && lib.hasInfix (lib.toLower addr) t) enabledRpcAddrs
    || builtins.any (
      name:
      let
        port = rpcPortOf (rpcAddrOf name);
        c = cookieOf name;
      in
      (port != "" && lib.hasInfix port t) || (c != "" && lib.hasInfix (lib.toLower c) t)
    ) enabledNames;

  forbiddenOnionMappings = builtins.filter (m: targetHitsRpc (m.target or "")) (
    idx.onionMappings or [ ]
  );

  hasForbiddenOnionMapping = forbiddenOnionMappings != [ ];

  forbiddenOnionMessage = "splora_rpc_never_published: onion mapping must not expose chain JSON-RPC";

  healthSocketOf = name: "/run/splora/${name}.health.sock";
  dbPathOf = name: "/var/lib/splora/${name}/db";

  healthSockets = lib.listToAttrs (
    map (name: {
      name = name;
      value = healthSocketOf name;
    }) allowedNames
  );

  dbPaths = lib.listToAttrs (
    map (name: {
      name = name;
      value = dbPathOf name;
    }) allowedNames
  );

  chainSources = lib.listToAttrs (
    map (name: {
      name = name;
      value = rpcAddrOf name;
    }) enabledNames
  );

  metadataBackend = sploraSvc.metadataBackend or "postgresql";
  postgresUrlDefault = "host=/run/postgresql user=splora_meta dbname=surmount";
  postgresUrl = sploraSvc.postgresUrl or postgresUrlDefault;

  generatedConfig = {
    rpcOnion = false;
    onionNever = onionNever;
    onionMappings = idx.onionMappings or [ ];
    healthSockets = healthSockets;
    dbPaths = dbPaths;
    chainSources = chainSources;
    enabledNames = enabledNames;
    queueEnable = sploraSvc.queueEnable or false;
    metadataBackend = metadataBackend;
    livingFileStore = metadataBackend != "postgresql";
    tipGate = {
      bitcoinMaxLagBlocks = 2;
      liquidMaxLagBlocks = 2;
      initialSyncUnhealthy = true;
      reorgUnhealthy = true;
    };
    independentChainSources = true;
    toolchain = "nix/splora-toolchain.nix";
  }
  // lib.optionalAttrs (metadataBackend == "postgresql") {
    postgresUrl = postgresUrl;
  };

  livingFileStoreWhenPg =
    metadataBackend == "postgresql"
    && (
      (generatedConfig.livingFileStore or true)
      || generatedConfig ? allowNpubsFile
      || generatedConfig ? queueFile
    );

  livingFileStoreMessage = ''
    when metadataBackend is postgresql, generatedConfig must not treat
    /var/lib/splora/allow-npubs or /var/lib/splora/queue/import-queue as
    living store.
  '';

  checkedConfig =
    if hasForbiddenOnionMapping then
      throw forbiddenOnionMessage
    else if livingFileStoreWhenPg then
      throw livingFileStoreMessage
    else if metadataBackend == "postgresql" && lib.hasInfix "password=" (lib.toLower postgresUrl)
    then
      throw "splora postgresUrl must not contain password="
    else
      generatedConfig;

  instancesOn = hasSplora && (sploraSvc.enable or false);
in
{
  options.surmount.sploraIndexer = {
    onionMappings = mkOption {
      type = types.listOf (
        types.submodule {
          options = {
            nickname = mkOption {
              type = types.str;
              description = "Arti onion service nickname for this mapping.";
            };
            virtualPort = mkOption {
              type = types.port;
              description = "Onion virtual port. Public query endpoints only.";
            };
            target = mkOption {
              type = types.str;
              description = ''
                Local backend. Must not be chain JSON-RPC (daemonRpcAddr,
                cookie path, or RPC ports 8332, 18332, 48332, 38332, 7041).
              '';
            };
          };
        }
      );
      default = [ ];
      description = ''
        Optional onion mappings for Splora public query endpoints. Heartwood
        spec 7.5: never expose chain RPC through a public onion.
      '';
    };

    peerChainRpcHosts = mkOption {
      type = types.listOf types.str;
      default = [ ];
      example = [ "10.99.1.11" ];
      description = ''
        Other host JSON-RPC hosts this indexer must not share. Loopback
        127.0.0.1 on this machine is an independent chain source. A remote
        source must not be the peer's node.
      '';
    };

    generatedConfig = mkOption {
      type = types.attrs;
      internal = true;
      default = { };
      description = "Eval-only Splora HA contract blob (Heartwood spec 7.5).";
    };
  };

  config = mkMerge (
    [
      {
        surmount.sploraIndexer.generatedConfig = checkedConfig;
      }
      (mkIf (cfg.enable || wrapOn || instancesOn) {
        assertions = [
          {
            assertion = !wrapOn || hasSplora;
            message = ''
              surmount.sploraIndexer.enable requires the imported
              nixosModules.splora (services.splora).
            '';
          }
          {
            assertion = !wrapOn || builtins.elem idx.instanceName allowedNames;
            message = ''
              surmount.sploraIndexer.instanceName must be mainnet, testnet3,
              testnet4, mutinynet, or liquid.
            '';
          }
          {
            assertion = !wrapOn || idx.daemonRpcAddr != "";
            message = ''
              surmount.sploraIndexer.enable requires daemonRpcAddr (JSON-RPC
              host:port passed as --daemon-rpc-addr). Host-local.
            '';
          }
          {
            assertion = !wrapOn || hostPaths.strictHostPath idx.cookieFile;
            message = ''
              surmount.sploraIndexer.cookieFile must be a strict absolute host
              path (cookie file path only; never cookie bytes).
            '';
          }
          {
            assertion = !wrapOn || idx.daemonDir == null || hostPaths.strictHostPath idx.daemonDir;
            message = ''
              surmount.sploraIndexer.daemonDir must be null (remote JSON-RPC)
              or a strict absolute host path.
            '';
          }
          {
            assertion = !hasForbiddenOnionMapping;
            message = forbiddenOnionMessage;
          }
          {
            assertion = sharedPeerRpc == [ ];
            message = ''
              splora_hosts_independent: enabled daemonRpcAddr must be loopback
              on this host, or a remote that is not the peer chain source.
            '';
          }
          {
            assertion = builtins.all (
              name:
              let
                c = cookieOf name;
              in
              c == "" || hostPaths.strictHostPath c
            ) enabledNames;
            message = ''
              Splora instance cookieFile must be a strict absolute host path
              (cookie file path only; never cookie bytes).
            '';
          }
          {
            assertion = !livingFileStoreWhenPg;
            message = livingFileStoreMessage;
          }
        ];
      })
      # Nice on units this module's imported splora stack actually starts.
      # Static instance names. Do not map config.services.splora.instances
      # into systemd attr keys (that recurses). Instance enable defaults
      # true even when services.splora.enable is false, so the service
      # enable is required or those names become Nice-only stubs.
      (mkIf instancesOn {
        systemd.services = mkMerge (
          map (
            name:
            let
              inst = sploraSvc.instances.${name} or { };
              on = inst.enable or false;
              daemonName = if name == "liquid" then "elementsd-liquid" else "bitcoind-${name}";
            in
            mkMerge [
              (mkIf on {
                "splora-${name}" = {
                  environment.SURMOUNT_SPLORA_HEALTH_SOCK = healthSocketOf name;
                  serviceConfig = {
                    Nice = 5;
                    SyslogIdentifier = "splora-${name}";
                    LogRateLimitIntervalSec = "30s";
                    LogRateLimitBurst = 50000;
                  };
                };
              })
              (mkIf (on && (inst.startLocalDaemon or false)) {
                ${daemonName} = {
                  serviceConfig = {
                    Nice = 5;
                    SyslogIdentifier = daemonName;
                    LogRateLimitIntervalSec = "30s";
                    LogRateLimitBurst = 50000;
                  };
                };
              })
            ]
          ) allowedNames
        );
        systemd.tmpfiles.rules = map (
          name: "d /run/splora 0750 root root -"
        ) (if enabledNames == [ ] then [ ] else [ "once" ]);
      })
    ]
    ++ optionals hasSplora ([
      (mkIf (cfg.enable && wrapOn) {
        services.splora.enable = true;
        services.splora.instances = mkMerge (
          map (name: {
            ${name} = mkIf (idx.instanceName == name) {
              enable = true;
              network = idx.network;
              daemonRpcAddr = idx.daemonRpcAddr;
              cookieFile = idx.cookieFile;
              daemonDir = idx.daemonDir;
              jsonrpcImport = idx.jsonrpcImport;
              publicHealth = idx.publicHealth;
              dbBlockCacheMb = idx.dbBlockCacheMb;
              extraArgs = idx.extraArgs;
            };
          }) allowedNames
        );
      })
    ])
  );
}
