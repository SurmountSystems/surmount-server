# Dest-eval: independent chain sources per host plus PostgreSQL metadata
# ownership with no secrets (Heartwood spec 7.5 / T9 fork-metadata).
# Named dest dest-eval tokens:
#   splora_hosts_independent_chain_sources
#   splora_pg_metadata_ownership_no_secrets
#
# Does not redo tests/splora-ha.nix (those dest tests are GREEN).
# Cookie bytes never belong in Nix. DATABASE_URL passwords never belong
# in generatedConfig. Schema owner is PostgreSQL schema `splora` in
# database `surmount`; DATASTORES names the least-privilege role
# `splora_meta`. Local indexes stay RocksDB under /var/lib/splora.
#
# Call from dest-eval-contracts (optionalToken / functor):
#   (import ./tests/splora-pg-metadata-dest-eval.nix) { inherit pkgs lib; }
# Returns { ok = [ "splora_..." ... ]; } or throws on a failed assert.
#
# Dest t9 (functor; pkgs from dest-parallel flake):
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --impure --expr '
#     let
#       flake = builtins.getFlake "git+file:///home/nixbuilder/surmount-server-dest-parallel";
#       pkgs = flake.inputs.nixpkgs.legacyPackages.x86_64-linux;
#       inherit (flake.inputs.nixpkgs) lib;
#     in builtins.concatStringsSep "\n"
#       ((import /home/nixbuilder/surmount-server-dest-parallel/t9/tests/splora-pg-metadata-dest-eval.nix)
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
      flake ? null,
    }:
    let
      inherit (lib) mkOption types;
      nixosEval =
        let
          npLib = if flake == null then { } else flake.inputs.nixpkgs.lib or { };
        in
        npLib.nixosSystem or lib.nixosSystem;
      fakeController = pkgs.writeText "surmount-pg-ha-fake" "";
      pgText = builtins.readFile ../modules/pg-ha.nix;
      indexerText = builtins.readFile ../modules/splora-indexer.nix;
      datastoresText = builtins.readFile ../docs/DATASTORES.md;
      hostPaths = import ../modules/lib/host-paths.nix { inherit lib; };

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
          metadataBackend = mkOption {
            type = types.str;
            default = "postgresql";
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
          hostname ? "splora-pg-meta-eval",
          instances ? liveInstances,
          peerChainRpcHosts ? [ ],
        }:
        nixosEval {
          system = "x86_64-linux";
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
                inherit peerChainRpcHosts;
              };
              services.splora.enable = true;
              services.splora.queueEnable = false;
              services.splora.metadataBackend = "postgresql";
              services.splora.instances = instances;
            }
          ];
        };

      evalPg =
        nodeName:
        nixosEval {
          system = "x86_64-linux";
          modules = [
            ../modules/options.nix
            ../modules/pg-ha.nix
            {
              system.stateVersion = "26.05";
              networking.hostName = nodeName;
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
              surmount.pgHa = {
                enable = true;
                inherit nodeName;
                controllerPackage = fakeController;
                package = pkgs.postgresql_18;
              };
            }
          ];
        };

      failedMessages =
        e: map (a: a.message) (builtins.filter (a: !(a.assertion)) e.config.assertions);

      refusedWith = e: needle: builtins.any (m: lib.hasInfix needle m) (failedMessages e);

      genOf = e: e.config.surmount.sploraIndexer.generatedConfig;

      forceGen =
        e:
        let
          g = genOf e;
        in
        builtins.deepSeq g.independentChainSources g;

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

      cookieBytes = evalSplora {
        hostname = "splora-cookie-bytes";
        instances = liveInstances // {
          testnet3 = liveInstances.testnet3 // {
            cookieFile = "deadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeefdeadbeef";
          };
        };
      };

      pg1 = evalPg "surmount-1";
      pg2 = evalPg "surmount-2";
      pgGen1 = pg1.config.surmount.pgHa.generatedConfig;
      pgGen2 = pg2.config.surmount.pgHa.generatedConfig;
      pgJson = builtins.toJSON pgGen1;
      sploraJson = builtins.toJSON genA;

      cookieOf = e: name: e.config.services.splora.instances.${name}.cookieFile;

      cookiesOk =
        e:
        builtins.all (
          name:
          let
            c = cookieOf e name;
          in
          c == cookie name && hostPaths.strictHostPath c && !(lib.hasPrefix "/nix/store/" c)
        ) liveNames;

      secretNeedles = [
        "password="
        "password:"
        "pgpassword"
        "database_url"
      ];

      jsonHasSecret =
        j: builtins.any (n: lib.hasInfix n (lib.toLower j)) secretNeedles;

      splora_hosts_independent_chain_sources =
        if genA.independentChainSources != true then
          throw "splora_hosts_independent_chain_sources: host A independentChainSources must be true"
        else if genB.independentChainSources != true then
          throw "splora_hosts_independent_chain_sources: host B independentChainSources must be true"
        else if genA.chainSources.testnet3 != loopbackRpc.testnet3 then
          throw "splora_hosts_independent_chain_sources: host A testnet3 must be loopback 18332"
        else if genA.chainSources.testnet4 != loopbackRpc.testnet4 then
          throw "splora_hosts_independent_chain_sources: host A testnet4 must be loopback 48332"
        else if genA.chainSources.mutinynet != loopbackRpc.mutinynet then
          throw "splora_hosts_independent_chain_sources: host A mutinynet must be loopback 38332"
        else if genA.chainSources.liquid != loopbackRpc.liquid then
          throw "splora_hosts_independent_chain_sources: host A liquid must be loopback 7041"
        else if genB.chainSources.testnet3 != loopbackRpc.testnet3 then
          throw "splora_hosts_independent_chain_sources: host B loopback is an independent chain source"
        else if genB.chainSources.liquid != loopbackRpc.liquid then
          throw "splora_hosts_independent_chain_sources: host B liquid must be loopback 7041"
        else if refusedWith hostA "splora_hosts_independent" then
          throw "splora_hosts_independent_chain_sources: host A loopback RPC must not be treated as the peer"
        else if refusedWith hostB "splora_hosts_independent" then
          throw "splora_hosts_independent_chain_sources: host B loopback RPC must pass"
        else if !(refusedWith peerShared "splora_hosts_independent") then
          throw "splora_hosts_independent_chain_sources: daemonRpcAddr on the peer host must fail closed"
        else if genA.rpcOnion != false then
          throw "splora_hosts_independent_chain_sources: generatedConfig.rpcOnion must stay false"
        else if genB.rpcOnion != false then
          throw "splora_hosts_independent_chain_sources: host B rpcOnion must stay false"
        else
          "splora_hosts_independent_chain_sources";

      splora_pg_metadata_ownership_no_secrets =
        if !(builtins.elem "splora" pgGen1.schemas.surmount) then
          throw "splora_pg_metadata_ownership_no_secrets: surmount schema list must include splora"
        else if !(builtins.elem "splora" pgGen2.schemas.surmount) then
          throw "splora_pg_metadata_ownership_no_secrets: host B surmount schema list must include splora"
        else if !(builtins.elem "surmount" pgGen1.databases) then
          throw "splora_pg_metadata_ownership_no_secrets: databases must include surmount"
        else if pgGen1.no_superuser_service_roles != true then
          throw "splora_pg_metadata_ownership_no_secrets: no_superuser_service_roles must be true"
        else if pgGen2.no_superuser_service_roles != true then
          throw "splora_pg_metadata_ownership_no_secrets: host B no_superuser_service_roles must be true"
        else if pgGen1.forward.primary_sock != "/run/surmount-pg/primary.sock" then
          throw "splora_pg_metadata_ownership_no_secrets: primary_sock must be the local Unix forward"
        else if pgGen1.socket_dir != "/run/postgresql" then
          throw "splora_pg_metadata_ownership_no_secrets: socket_dir must be /run/postgresql (peer auth)"
        else if lib.hasPrefix "/nix/store/" pgGen1.data_dir then
          throw "splora_pg_metadata_ownership_no_secrets: data_dir must not be a store path"
        else if lib.hasPrefix "/nix/store/" pgGen1.state_path then
          throw "splora_pg_metadata_ownership_no_secrets: state_path must not be a store path"
        else if jsonHasSecret pgJson then
          throw "splora_pg_metadata_ownership_no_secrets: pg generatedConfig JSON must not carry passwords"
        else if jsonHasSecret sploraJson then
          throw "splora_pg_metadata_ownership_no_secrets: splora generatedConfig JSON must not carry passwords"
        else if genA ? cookieFile then
          throw "splora_pg_metadata_ownership_no_secrets: generatedConfig must not have a cookieFile attr"
        else if lib.hasInfix "/var/lib/surmount/secrets/splora" sploraJson then
          throw "splora_pg_metadata_ownership_no_secrets: generatedConfig must not embed cookie host paths"
        else if !(cookiesOk hostA) then
          throw "splora_pg_metadata_ownership_no_secrets: host A cookieFile must be host paths, never store"
        else if !(cookiesOk hostB) then
          throw "splora_pg_metadata_ownership_no_secrets: host B cookieFile must be host paths, never store"
        else if !(refusedWith cookieBytes "never cookie bytes") then
          throw "splora_pg_metadata_ownership_no_secrets: cookie bytes (not a host path) must fail closed"
        else if !(lib.hasInfix "`splora_meta`" datastoresText) then
          throw "splora_pg_metadata_ownership_no_secrets: DATASTORES.md must name splora_meta"
        else if !(lib.hasInfix "\"splora\"" pgText) then
          throw "splora_pg_metadata_ownership_no_secrets: pg-ha.nix must name schema splora"
        else if !(lib.hasInfix "never cookie bytes" indexerText) then
          throw "splora_pg_metadata_ownership_no_secrets: indexer module must forbid cookie bytes"
        else if genA.dbPaths.testnet3 != "/var/lib/splora/testnet3/db" then
          throw "splora_pg_metadata_ownership_no_secrets: local RocksDB stays per-host under /var/lib/splora"
        else if !(genA ? metadataBackend) then
          throw "splora_pg_metadata_ownership_no_secrets: metadataBackend missing"
        else if genA.metadataBackend != "postgresql" then
          throw "splora_pg_metadata_ownership_no_secrets: metadataBackend must be postgresql"
        else if !(genB ? metadataBackend) then
          throw "splora_pg_metadata_ownership_no_secrets: host B metadataBackend missing"
        else if genB.metadataBackend != "postgresql" then
          throw "splora_pg_metadata_ownership_no_secrets: host B metadataBackend must be postgresql"
        else if genA.livingFileStore or false then
          throw "splora_pg_metadata_ownership_no_secrets: living file store must be off when postgresql"
        else if genA ? allowNpubsFile then
          throw "splora_pg_metadata_ownership_no_secrets: generatedConfig must not treat /var/lib/splora/allow-npubs as living store"
        else if genA ? queueFile then
          throw "splora_pg_metadata_ownership_no_secrets: generatedConfig must not treat /var/lib/splora/queue/import-queue as living store"
        else if lib.hasInfix "/var/lib/splora/allow-npubs" sploraJson then
          throw "splora_pg_metadata_ownership_no_secrets: generatedConfig JSON must not carry living allow-npubs path"
        else if lib.hasInfix "/var/lib/splora/queue/import-queue" sploraJson then
          throw "splora_pg_metadata_ownership_no_secrets: generatedConfig JSON must not carry living queue file path"
        else if !(genA ? postgresUrl) then
          throw "splora_pg_metadata_ownership_no_secrets: generatedConfig must carry postgresUrl"
        else if genA.postgresUrl != "host=/run/postgresql user=splora_meta dbname=surmount" then
          throw "splora_pg_metadata_ownership_no_secrets: postgresUrl must be passwordless peer-auth conninfo"
        else if !(genB ? postgresUrl) then
          throw "splora_pg_metadata_ownership_no_secrets: host B generatedConfig must carry postgresUrl"
        else if genB.postgresUrl != "host=/run/postgresql user=splora_meta dbname=surmount" then
          throw "splora_pg_metadata_ownership_no_secrets: host B postgresUrl must be passwordless peer-auth conninfo"
        else if lib.hasInfix "password=" (lib.toLower genA.postgresUrl) then
          throw "splora_pg_metadata_ownership_no_secrets: postgresUrl must not contain password="
        else
          "splora_pg_metadata_ownership_no_secrets";

      results = [
        splora_hosts_independent_chain_sources
        splora_pg_metadata_ownership_no_secrets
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
    builtins.concatStringsSep "\n" (call { inherit pkgs lib flake; }).ok;
}
