# Eval-only contracts for modules/heartwood.nix.
# Named dest dest-eval token from spec 5.6 that belongs to the Nix module:
#   heartwood_control_socket_local_only
# Also asserts allowPrivateRepos default false, listenAddress 127.0.0.1,
# peerPort 8776, socksProxy 127.0.0.1:9150.
# Crate tests transport_rejects_impersonated_node_id, transport_is_encrypted,
# transport_rejects_legacy_downgrade, private_repo_requires_authenticated_allowlist,
# heartwood_socks_no_direct_fallback belong to the Heartwood fork / ops crate,
# not this file. T4 tokens heartwood_metadata_pg_roundtrip,
# heartwood_no_sqlite_runtime, heartwood_ref_gate_blocks_bad_digest,
# heartwood_search_hides_private_rows, heartwood_carbonado_restore are T4.
#
# Call from flake (T13):
#   import ./tests/heartwood-module.nix { inherit pkgs lib; }
# Returns { ok = [ "heartwood_..." ... ]; } or throws on a failed assert.
#
# Standalone from a checkout that has a flake at ../. :
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/heartwood-module.nix
#
# Dest t3 (functor; pkgs from dest-parallel flake):
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --impure --expr '
#     let
#       flake = builtins.getFlake "git+file:///home/nixbuilder/surmount-server-dest-parallel";
#       pkgs = flake.inputs.nixpkgs.legacyPackages.x86_64-linux;
#       inherit (flake.inputs.nixpkgs) lib;
#     in builtins.concatStringsSep "\n"
#       ((import /home/nixbuilder/surmount-server-dest-parallel/t3/tests/heartwood-module.nix)
#         { inherit pkgs lib; }).ok
#   '
#
# No cargo. No Python. Package is a writeText stand-in (eval strings only).
# Dest cargo target is /home/nixbuilder/cargo-target/t3, never /dev/shm.
# Horizon NEVER cargo. Do not just deploy.

let
  call =
    {
      pkgs,
      lib,
    }:
    let
      fakePkg = pkgs.writeText "surmount-heartwood-fake" "";
      fakeOps = pkgs.writeText "surmount-heartwood-ops-fake" "";
      fakeGit = pkgs.writeText "surmount-git-fake" "";
      defaultHome = "/var/lib/surmount-heartwood";
      defaultControl = "${defaultHome}/node/control.sock";
      defaultKey = "${defaultHome}/keys/radicle";
      defaultListen = "127.0.0.1";
      defaultPort = 8776;
      defaultSocks = "127.0.0.1:9150";
      moduleText = builtins.readFile ../modules/heartwood.nix;
      packageText = builtins.readFile ../nix/packages/heartwood.nix;
      docsText = builtins.readFile ../docs/HEARTWOOD.md;

      evalHeartwoodAt =
        {
          surmountEnable ? true,
          heartwood ? { },
        }:
        lib.nixosSystem {
          system = pkgs.stdenv.hostPlatform.system;
          modules = [
            ../modules/options.nix
            ../modules/heartwood.nix
            {
              system.stateVersion = "26.05";
              networking.hostName = "heartwood-eval";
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
              surmount = {
                enable = surmountEnable;
                heartwood = {
                  package = fakePkg;
                  opsPackage = fakeOps;
                  git = fakeGit;
                }
                // heartwood;
              };
            }
          ];
        };

      evalHeartwood = heartwood: evalHeartwoodAt { inherit heartwood; };

      failedMessages = e: map (a: a.message) (builtins.filter (a: !a.assertion) e.config.assertions);
      refusedWith = e: needle: builtins.any (m: lib.hasInfix needle m) (failedMessages e);

      unitPresent = e: e.config.systemd.services ? surmount-heartwood;
      socketPresent = e: e.config.systemd.sockets ? surmount-heartwood-control;

      off = evalHeartwood { };
      on = evalHeartwood { enable = true; };
      independent = evalHeartwoodAt {
        surmountEnable = false;
        heartwood = {
          enable = true;
        };
      };

      peerOnion = evalHeartwood {
        enable = true;
        onionMappings = [
          {
            nickname = "heartwood-peer";
            virtualPort = 8776;
            target = "127.0.0.1:8776";
          }
        ];
      };

      svc = on.config.systemd.services.surmount-heartwood;
      sc = svc.serviceConfig;
      sock = on.config.systemd.sockets.surmount-heartwood-control;
      liveUser = on.config.users.users.surmount-heartwood;
      cfg = on.config.surmount.heartwood;
      gen = cfg.generatedConfig;

      asList =
        v:
        if v == null then
          [ ]
        else if builtins.isList v then
          v
        else
          [ v ];

      envOf =
        u:
        let
          v = u.environment or { };
        in
        if builtins.isAttrs v then v else { };

      startText =
        u:
        lib.concatStringsSep " " (asList (u.serviceConfig.ExecStart or null));

      heartwood_module_defaults =
        assert off.config.surmount.heartwood.enable == false;
        assert off.config.surmount.heartwood.allowPrivateRepos == false;
        assert off.config.surmount.heartwood.listenAddress == defaultListen;
        assert off.config.surmount.heartwood.peerPort == defaultPort;
        assert off.config.surmount.heartwood.socksProxy == defaultSocks;
        assert off.config.surmount.heartwood.home == defaultHome;
        assert off.config.surmount.heartwood.defaultSeedingPolicy == "block";
        assert off.config.surmount.heartwood.peers == [ ];
        assert off.config.surmount.heartwood.onionMappings == [ ];
        assert !(unitPresent off);
        assert !(socketPresent off);
        assert !(off.config.users.users ? surmount-heartwood);
        assert on.config.surmount.heartwood.allowPrivateRepos == false;
        assert on.config.surmount.heartwood.listenAddress == defaultListen;
        assert on.config.surmount.heartwood.peerPort == defaultPort;
        assert on.config.surmount.heartwood.socksProxy == defaultSocks;
        assert gen.allowPrivateRepos == false;
        assert gen.listenAddress == defaultListen;
        assert gen.peerPort == defaultPort;
        assert gen.socksProxy == defaultSocks;
        assert gen.proxy == defaultSocks;
        assert gen.onion.mode == "proxy";
        assert gen.onion.address == defaultSocks;
        assert gen.directOutboundFallback == false;
        assert gen.controlSocket == defaultControl;
        assert gen.controlSocketMode == "0600";
        assert gen.keyPath == defaultKey;
        assert gen.keyMode == "0600";
        assert gen.radHome == defaultHome;
        assert gen.transport.tls == "1.3";
        assert gen.transport.alpn == "SURMOUNT-RAD/2";
        assert gen.node.listen == [ "${defaultListen}:${toString defaultPort}" ];
        assert gen.node.allowPrivateRepos == false;
        "heartwood_module_defaults";

      heartwood_allow_private_repos_default_false =
        assert off.config.surmount.heartwood.allowPrivateRepos == false;
        assert on.config.surmount.heartwood.allowPrivateRepos == false;
        assert gen.allowPrivateRepos == false;
        assert gen.node.allowPrivateRepos == false;
        assert lib.hasInfix "allowPrivateRepos" moduleText;
        assert lib.hasInfix "default = false" moduleText;
        "heartwood_allow_private_repos_default_false";

      heartwood_control_socket_local_only =
        let
          badControl = builtins.tryEval (
            (evalHeartwood {
              enable = true;
              onionMappings = [
                {
                  nickname = "leak";
                  virtualPort = 80;
                  target = defaultControl;
                }
              ];
            }).config.surmount.heartwood.generatedConfig
          );
          badUnix = builtins.tryEval (
            (evalHeartwood {
              enable = true;
              onionMappings = [
                {
                  nickname = "leak-unix";
                  virtualPort = 80;
                  target = "unix:${defaultControl}";
                }
              ];
            }).config.surmount.heartwood.generatedConfig
          );
          badHome = builtins.tryEval (
            (evalHeartwood {
              enable = true;
              onionMappings = [
                {
                  nickname = "leak-home";
                  virtualPort = 80;
                  target = defaultHome;
                }
              ];
            }).config.surmount.heartwood.generatedConfig
          );
          badKeys = builtins.tryEval (
            (evalHeartwood {
              enable = true;
              onionMappings = [
                {
                  nickname = "leak-keys";
                  virtualPort = 80;
                  target = defaultKey;
                }
              ];
            }).config.surmount.heartwood.generatedConfig
          );
        in
        assert sock.socketConfig.ListenStream == defaultControl;
        assert sock.socketConfig.SocketMode == "0600";
        assert sock.socketConfig.SocketUser == "surmount-heartwood";
        assert sock.socketConfig.SocketGroup == "surmount-heartwood";
        assert gen.controlSocket == defaultControl;
        assert gen.controlSocketMode == "0600";
        assert gen.onion.mode == "proxy";
        assert gen.onion.address == defaultSocks;
        assert !(lib.hasInfix "control.sock" gen.onion.address);
        assert gen.onionMappings == [ ];
        assert failedMessages peerOnion == [ ];
        assert peerOnion.config.surmount.heartwood.generatedConfig.onionMappings != [ ];
        assert
          (builtins.head peerOnion.config.surmount.heartwood.generatedConfig.onionMappings).target
          == "127.0.0.1:8776";
        assert !(badControl.success);
        assert !(badUnix.success);
        assert !(badHome.success);
        assert !(badKeys.success);
        assert lib.hasInfix "control.sock" moduleText;
        assert lib.hasInfix "0600" moduleText;
        assert lib.hasInfix "heartwood_control_socket_local_only" moduleText;
        "heartwood_control_socket_local_only";

      heartwood_module_units_and_key =
        let
          env = envOf svc;
          pre = asList sc.ExecStartPre;
          start = startText svc;
          tmp = on.config.systemd.tmpfiles.rules;
          hasRule = needle: builtins.any (r: lib.hasInfix needle r) tmp;
          stateDir = sc.StateDirectory or null;
          deny = sc.IPAddressDeny or [ ];
        in
        assert unitPresent on;
        assert socketPresent on;
        assert unitPresent independent;
        assert socketPresent independent;
        assert liveUser.isSystemUser;
        assert liveUser.group == "surmount-heartwood";
        assert liveUser.home == defaultHome;
        assert sc.User == "surmount-heartwood";
        assert sc.Group == "surmount-heartwood";
        assert stateDir == "surmount-heartwood" || stateDir == [ "surmount-heartwood" ];
        assert sc.StateDirectoryMode == "0700";
        assert sc.UMask == "0077";
        assert deny == [ "any" ] || deny == "any";
        assert env.RAD_HOME == defaultHome;
        assert env.RADICLE_ALLOW_PRIVATE_REPOS == "0";
        assert env.RADICLE_DIRECT_OUTBOUND == "0";
        assert lib.hasInfix "--config /etc/surmount-heartwood/config.json" start;
        assert lib.hasInfix "--listen 127.0.0.1:8776" start;
        assert builtins.any (p: lib.hasInfix "check-key-file" (toString p)) pre;
        assert builtins.any (p: lib.hasInfix defaultKey (toString p)) pre;
        assert !(on.config.systemd.services ? surmount-heartwood-init-key);
        assert !(lib.hasInfix "init-key" start);
        assert hasRule "d ${defaultHome} 0700";
        assert hasRule "d ${defaultHome}/keys 0700";
        assert hasRule "d ${defaultHome}/node 0700";
        assert lib.hasInfix "surmount-heartwood-ops init-key" moduleText;
        assert lib.hasInfix "never copied" (lib.toLower moduleText);
        "heartwood_module_units_and_key";

      heartwood_package_and_docs_pins =
        assert lib.hasInfix "SurmountSystems/heartwood" packageText;
        assert lib.hasInfix "41f44db0fa45ca9971a649fa7c99ed15a4794e51" packageText;
        assert lib.hasInfix "1.101.0" packageText;
        assert lib.hasInfix "tor" packageText;
        assert lib.hasInfix "SURMOUNT-RAD/2" packageText;
        assert lib.hasInfix "open_from_profile" packageText;
        assert lib.hasInfix "T4" packageText;
        assert lib.hasInfix "done = false" packageText;
        assert !(lib.hasInfix "python3" (lib.toLower packageText));
        assert !(lib.hasInfix "python3" (lib.toLower moduleText));
        assert lib.hasInfix "allowPrivateRepos" docsText;
        assert lib.hasInfix "false" docsText;
        assert lib.hasInfix "127.0.0.1" docsText;
        assert lib.hasInfix "8776" docsText;
        assert lib.hasInfix "9150" docsText;
        assert lib.hasInfix "control.sock" docsText;
        assert lib.hasInfix "SURMOUNT-RAD/2" docsText;
        assert lib.hasInfix "modules/default.nix" docsText;
        assert lib.hasInfix "flake.nix" docsText;
        assert lib.hasInfix "T4" docsText;
        assert lib.hasInfix "open_from_profile" docsText;
        assert lib.hasInfix "horizon" docsText;
        assert lib.hasInfix "surmount-1" docsText;
        assert lib.hasInfix "surmount-2" docsText;
        assert !(lib.hasInfix "—" docsText);
        assert !(lib.hasInfix "…" docsText);
        assert lib.hasInfix "file lock" docsText;
        assert lib.hasInfix "CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t3" docsText;
        assert lib.hasInfix "/home/nixbuilder/surmount-server-dest-parallel/t3/" docsText;
        assert lib.hasInfix "T4 storage is not done" docsText;
        "heartwood_package_and_docs_pins";

      results = [
        heartwood_module_defaults
        heartwood_allow_private_repos_default_false
        heartwood_control_socket_local_only
        heartwood_module_units_and_key
        heartwood_package_and_docs_pins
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
