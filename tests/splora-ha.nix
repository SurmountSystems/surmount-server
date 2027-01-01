# Eval-only contracts for modules/splora-indexer.nix (Heartwood spec 7.5 / T9).
# Named dest dest-eval tokens:
#   splora_dual_indexers_per_host
#   splora_hosts_independent
#   splora_rpc_never_published
#
# Dual indexers per enabled network on each host. Independent chain sources
# (loopback on that host, or a remote that is not the peer). Never expose
# chain JSON-RPC through a public onion.
#
# Call from dest-eval-contracts (functor):
#   (import ./tests/splora-ha.nix) { inherit pkgs lib; }
# Returns { ok = [ "splora_..." ... ]; } or throws on a failed assert.
#
# Standalone from a checkout that has a flake at ../. :
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/splora-ha.nix
#
# Dest t9 (functor; pkgs from dest-parallel flake):
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --impure --expr '
#     let
#       flake = builtins.getFlake "git+file:///home/nixbuilder/surmount-server-dest-parallel";
#       pkgs = flake.inputs.nixpkgs.legacyPackages.x86_64-linux;
#       inherit (flake.inputs.nixpkgs) lib;
#     in builtins.concatStringsSep "\n"
#       ((import /home/nixbuilder/surmount-server-dest-parallel/t9/tests/splora-ha.nix)
#         { inherit pkgs lib; }).ok
#   '
#
# Instantiate only. No cargo. No Python. Horizon never cargo. Do not just deploy.
# Dest copy /home/nixbuilder/surmount-server-dest-parallel/t9/.
# CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t9 never /dev/shm.
# Dest file lock /tmp/grok-oss-builder.lock.

let
  call =
    {
      pkgs,
      lib,
    }:
    let
      inherit (lib) mkOption types;

      liveNames = [
        "testnet3"
        "testnet4"
        "mutinynet"
        "liquid"
      ];

      cookie = name: "/var/lib/surmount/secrets/splora/${name}.cookie";

      loopbackRpc = {
        testnet3 = "127.0.0.1:18332";
        testnet4 = "127.0.0.1:48332";
        mutinynet = "127.0.0.1:38332";
        liquid = "127.0.0.1:7041";
      };

      liveInstances = {
        mainnet = {
          enable = false;
          network = "mainnet";
          startLocalDaemon = false;
        };
        testnet3 = {
          enable = true;
          network = "testnet3";
          startLocalDaemon = false;
          daemonDir = null;
          jsonrpcImport = true;
          cookieFile = cookie "testnet3";
          daemonRpcAddr = loopbackRpc.testnet3;
        };
        testnet4 = {
          enable = true;
          network = "testnet4";
          startLocalDaemon = false;
          daemonDir = null;
          jsonrpcImport = true;
          cookieFile = cookie "testnet4";
          daemonRpcAddr = loopbackRpc.testnet4;
        };
        mutinynet = {
          enable = true;
          network = "mutinynet";
          startLocalDaemon = false;
          daemonDir = null;
          jsonrpcImport = true;
          cookieFile = cookie "mutinynet";
          daemonRpcAddr = loopbackRpc.mutinynet;
        };
        liquid = {
          enable = true;
          network = "liquid";
          startLocalDaemon = false;
          daemonDir = null;
          jsonrpcImport = true;
          cookieFile = cookie "liquid";
          daemonRpcAddr = loopbackRpc.liquid;
        };
      };

      # Cheap services.splora options so dest-eval does not import the
      # flake-input NixOS module (no crane, no rocksdb, no cargo).
      sploraStub = {
        options.services.splora = {
          enable = mkOption {
            type = types.bool;
            default = false;
          };
          queueEnable = mkOption {
            type = types.bool;
            default = false;
          };
          instances = mkOption {
            type = types.attrsOf (
              types.submodule {
                options = {
                  enable = mkOption {
                    type = types.bool;
                    default = false;
                  };
                  network = mkOption {
                    type = types.str;
                    default = "mainnet";
                  };
                  startLocalDaemon = mkOption {
                    type = types.bool;
                    default = false;
                  };
                  daemonDir = mkOption {
                    type = types.nullOr types.str;
                    default = null;
                  };
                  jsonrpcImport = mkOption {
                    type = types.bool;
                    default = true;
                  };
                  cookieFile = mkOption {
                    type = types.str;
                    default = "";
                  };
                  daemonRpcAddr = mkOption {
                    type = types.str;
                    default = "";
                  };
                  publicHealth = mkOption {
                    type = types.bool;
                    default = false;
                  };
                  dbBlockCacheMb = mkOption {
                    type = types.ints.positive;
                    default = 24;
                  };
                  extraArgs = mkOption {
                    type = types.listOf types.str;
                    default = [ ];
                  };
                };
              }
            );
            default = { };
          };
        };
      };

      evalSplora =
        {
          hostname ? "splora-ha-eval",
          instances ? liveInstances,
          peerChainRpcHosts ? [ ],
          onionMappings ? [ ],
          wrap ? { },
        }:
        lib.nixosSystem {
          system = pkgs.stdenv.hostPlatform.system;
          modules = [
            ../modules/options.nix
            ../modules/splora-indexer.nix
            sploraStub
            {
              system.stateVersion = "26.05";
              networking.hostName = hostname;
              fileSystems."/" = {
                device = "nodev";
                fsType = "ext4";
              };
              boot.loader.grub.enable = false;
              users.groups.nixbuilder = { };
              users.users.nixbuilder = {
                isNormalUser = true;
                group = "nixbuilder";
              };
              surmount.enable = true;
              surmount.sploraIndexer = {
                inherit peerChainRpcHosts onionMappings;
              }
              // wrap;
              services.splora.enable = true;
              services.splora.queueEnable = false;
              services.splora.instances = instances;
            }
          ];
        };

      failedMessages =
        e: map (a: a.message) (builtins.filter (a: !(a.assertion)) e.config.assertions);

      refusedWith =
        e: needle: builtins.any (m: lib.hasInfix needle m) (failedMessages e);

      genOf = e: e.config.surmount.sploraIndexer.generatedConfig;

      forceGen =
        e:
        let
          g = genOf e;
        in
        builtins.deepSeq g.rpcOnion g;

      hostA = evalSplora {
        hostname = "surmount-1-eval";
        peerChainRpcHosts = [ "10.99.1.11" ];
      };
      hostB = evalSplora {
        hostname = "surmount-2-eval";
        peerChainRpcHosts = [ "10.99.1.10" ];
      };
      genA = forceGen hostA;
      genB = forceGen hostB;

      peerShared = evalSplora {
        hostname = "surmount-1-peer-rpc";
        peerChainRpcHosts = [ "10.99.1.11" ];
        instances = liveInstances // {
          testnet3 = liveInstances.testnet3 // {
            daemonRpcAddr = "10.99.1.11:18332";
          };
        };
      };

      httpOnion = evalSplora {
        hostname = "splora-http-onion";
        onionMappings = [
          {
            nickname = "splora-http";
            virtualPort = 80;
            target = "unix:/run/splora/testnet3.http.sock";
          }
        ];
      };

      tryRpcOnion =
        target:
        builtins.tryEval (
          forceGen (
            evalSplora {
              hostname = "splora-rpc-onion";
              onionMappings = [
                {
                  nickname = "splora-rpc";
                  virtualPort = 80;
                  inherit target;
                }
              ];
            }
          )
        );

      onionNeverNeedles = [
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

      splora_dual_indexers_per_host =
        if genA.enabledNames != liveNames then
          throw "splora_dual_indexers_per_host: host A enabledNames must be testnet3 testnet4 mutinynet liquid"
        else if genB.enabledNames != liveNames then
          throw "splora_dual_indexers_per_host: host B enabledNames must be testnet3 testnet4 mutinynet liquid"
        else if !(hostA.config.systemd.services ? "splora-testnet3") then
          throw "splora_dual_indexers_per_host: host A must start splora-testnet3"
        else if !(hostA.config.systemd.services ? "splora-testnet4") then
          throw "splora_dual_indexers_per_host: host A must start splora-testnet4"
        else if !(hostA.config.systemd.services ? "splora-mutinynet") then
          throw "splora_dual_indexers_per_host: host A must start splora-mutinynet"
        else if !(hostA.config.systemd.services ? "splora-liquid") then
          throw "splora_dual_indexers_per_host: host A must start splora-liquid"
        else if hostA.config.systemd.services ? "splora-mainnet" then
          throw "splora_dual_indexers_per_host: mainnet indexer must stay off"
        else if !(hostB.config.systemd.services ? "splora-testnet3") then
          throw "splora_dual_indexers_per_host: host B must start splora-testnet3"
        else if !(hostB.config.systemd.services ? "splora-liquid") then
          throw "splora_dual_indexers_per_host: host B must start splora-liquid"
        else if genA.healthSockets.testnet3 == genA.healthSockets.liquid then
          throw "splora_dual_indexers_per_host: health sockets must be per instance"
        else if genA.dbPaths.testnet3 == genA.dbPaths.liquid then
          throw "splora_dual_indexers_per_host: db paths must be per instance"
        else if genA.healthSockets.testnet3 != "/run/splora/testnet3.health.sock" then
          throw "splora_dual_indexers_per_host: testnet3 health socket path"
        else if genA.dbPaths.liquid != "/var/lib/splora/liquid/db" then
          throw "splora_dual_indexers_per_host: liquid db path"
        else if genA.queueEnable != false then
          throw "splora_dual_indexers_per_host: queueEnable must stay false"
        else
          "splora_dual_indexers_per_host";

      splora_hosts_independent =
        if genA.independentChainSources != true then
          throw "splora_hosts_independent: generatedConfig.independentChainSources must be true"
        else if genB.independentChainSources != true then
          throw "splora_hosts_independent: host B independentChainSources must be true"
        else if genA.chainSources.testnet3 != loopbackRpc.testnet3 then
          throw "splora_hosts_independent: host A testnet3 must be loopback 18332"
        else if genA.chainSources.testnet4 != loopbackRpc.testnet4 then
          throw "splora_hosts_independent: host A testnet4 must be loopback 48332"
        else if genA.chainSources.mutinynet != loopbackRpc.mutinynet then
          throw "splora_hosts_independent: host A mutinynet must be loopback 38332"
        else if genA.chainSources.liquid != loopbackRpc.liquid then
          throw "splora_hosts_independent: host A liquid must be loopback 7041"
        else if genB.chainSources.testnet3 != loopbackRpc.testnet3 then
          throw "splora_hosts_independent: host B loopback is an independent chain source"
        else if refusedWith hostA "splora_hosts_independent" then
          throw "splora_hosts_independent: loopback RPC must not be treated as the peer"
        else if refusedWith hostB "splora_hosts_independent" then
          throw "splora_hosts_independent: host B loopback RPC must pass"
        else if !(refusedWith peerShared "splora_hosts_independent") then
          throw "splora_hosts_independent: daemonRpcAddr on the peer host must fail closed"
        else
          "splora_hosts_independent";

      rpcHits = [
        "127.0.0.1:18332"
        "127.0.0.1:8332"
        "127.0.0.1:48332"
        "127.0.0.1:38332"
        "127.0.0.1:7041"
        "unix:/run/splora/queue.sock"
        (cookie "testnet3")
      ];

      rpcMiss =
        builtins.filter (t: (tryRpcOnion t).success) rpcHits;

      httpOk = forceGen httpOnion;

      splora_rpc_never_published =
        if genA.rpcOnion != false then
          throw "splora_rpc_never_published: generatedConfig.rpcOnion must be false"
        else if genB.rpcOnion != false then
          throw "splora_rpc_never_published: host B rpcOnion must be false"
        else if
          builtins.any (n: !(builtins.elem n genA.onionNever)) onionNeverNeedles
        then
          throw "splora_rpc_never_published: onionNever must list RPC names and ports"
        else if rpcMiss != [ ] then
          throw "splora_rpc_never_published: onion mapping still accepted RPC target ${lib.head rpcMiss}"
        else if httpOk.rpcOnion != false then
          throw "splora_rpc_never_published: HTTP onion mapping must keep rpcOnion false"
        else if httpOk.onionMappings == [ ] then
          throw "splora_rpc_never_published: public HTTP onion mapping must be kept"
        else
          "splora_rpc_never_published";

      results = [
        splora_dual_indexers_per_host
        splora_hosts_independent
        splora_rpc_never_published
      ];
    in
    {
      inherit results;
      ok = results;
    };
in
{
  __functor = _: call;
  __toString =
    _:
    let
      flake = builtins.getFlake "git+file://${toString ./..}";
      system = "x86_64-linux";
      pkgs = flake.inputs.nixpkgs.legacyPackages.${system};
      inherit (flake.inputs.nixpkgs) lib;
    in
    builtins.concatStringsSep "\n" (call { inherit pkgs lib; }).ok;
}
