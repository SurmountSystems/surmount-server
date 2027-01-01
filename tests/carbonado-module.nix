# Eval-only contracts for modules/carbonado.nix.
# Named dest dest-eval tokens from spec 3.6 that belong to the Nix module:
#   carbonado_put_requires_peer_ack
#   carbonado_namespace_acl
#   carbonado_no_key_export
#   carbonado_gc_respects_pins
# Crate tests carbonado_roundtrip_existing_v2, carbonado_two_recipients,
# carbonado_tamper_rejected, carbonado_rs_repairs_corruption belong to
# L3-crate, not this file.
#
# Call from flake (T13):
#   import ./tests/carbonado-module.nix { inherit pkgs lib; }
# Returns { ok = [ "carbonado_..." ... ]; } or throws on a failed assert.
#
# Standalone from a checkout that has a flake at ../. :
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/carbonado-module.nix
#
# Dest t1 (functor; pkgs from dest-parallel flake):
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --impure --expr '
#     let
#       flake = builtins.getFlake "git+file:///home/nixbuilder/surmount-server-dest-parallel";
#       pkgs = flake.inputs.nixpkgs.legacyPackages.x86_64-linux;
#       inherit (flake.inputs.nixpkgs) lib;
#     in builtins.concatStringsSep "\n"
#       ((import /home/nixbuilder/surmount-server-dest-parallel/t1/tests/carbonado-module.nix)
#         { inherit pkgs lib; }).ok
#   '
#
# No cargo. No Python. Package is a writeText stand-in (eval strings only).

let
  call =
    {
      pkgs,
      lib,
    }:
    let
      fakePkg = pkgs.writeText "surmount-carbonado-fake" "";
      defaultKeyDir = "/var/lib/surmount/secrets/carbonado";
      defaultDataDir = "/var/lib/surmount-carbonado";
      defaultSocket = "/run/surmount-carbonado/api.sock";
      replicationSocket = "/run/surmount-interlink/carbonado.sock";
      backupDataDir = "/var/lib/surmount-carbonado/backup";
      storeKeyDir = "/nix/store/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-carbonado-keys";
      moduleText = builtins.readFile ../modules/carbonado.nix;
      packageText = builtins.readFile ../nix/packages/carbonado.nix;
      docsText = builtins.readFile ../docs/CARBONADO.md;

      publicKeys = {
        surmount-1 = "surmount-1-mlkem-768-public-placeholder";
        surmount-2 = "surmount-2-mlkem-768-public-placeholder";
      };
      recoveryPublicKey = "recovery-mlkem-768-public-placeholder";

      evalCarbonadoAt =
        {
          surmountEnable ? true,
          carbonado ? { },
        }:
        lib.nixosSystem {
          system = pkgs.stdenv.hostPlatform.system;
          modules = [
            ../modules/options.nix
            ../modules/carbonado.nix
            {
              system.stateVersion = "26.05";
              networking.hostName = "carbonado-eval";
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
                carbonado = {
                  package = fakePkg;
                  peerPublicKeys = publicKeys;
                  recoveryPublicKey = recoveryPublicKey;
                }
                // carbonado;
              };
            }
          ];
        };

      evalCarbonado = carbonado: evalCarbonadoAt { inherit carbonado; };

      failedMessages = e: map (a: a.message) (builtins.filter (a: !a.assertion) e.config.assertions);
      refusedWith = e: needle: builtins.any (m: lib.hasInfix needle m) (failedMessages e);

      unitPresent = e: e.config.systemd.services ? surmount-carbonadod;
      backupPresent = e: e.config.systemd.services ? surmount-carbonado-backup;
      socketPresent = e: e.config.systemd.sockets ? surmount-carbonadod;
      timerPresent = e: e.config.systemd.timers ? surmount-carbonado-scrub;

      off = evalCarbonado { };
      on = evalCarbonado { enable = true; };
      independent = evalCarbonadoAt {
        surmountEnable = false;
        carbonado = {
          enable = true;
        };
      };

      svc = on.config.systemd.services.surmount-carbonadod;
      sc = svc.serviceConfig;
      backup = on.config.systemd.services.surmount-carbonado-backup;
      bsc = backup.serviceConfig;
      sock = on.config.systemd.sockets.surmount-carbonadod;
      liveUser = on.config.users.users.surmount-carbonado;
      backupUser = on.config.users.users.surmount-carbonado-backup;
      cfg = on.config.surmount.carbonado;
      gen = cfg.generatedConfig;

      execStartOf =
        u:
        let
          v = u.serviceConfig.ExecStart or null;
        in
        if v == null then
          [ ]
        else if builtins.isList v then
          v
        else
          [ v ];

      execStartPreOf =
        u:
        let
          v = u.serviceConfig.ExecStartPre or null;
        in
        if v == null then
          [ ]
        else if builtins.isList v then
          v
        else
          [ v ];

      envOf =
        u:
        let
          v = u.serviceConfig.Environment or [ ];
        in
        if builtins.isList v then v else [ v ];

      unitTexts =
        e:
        let
          units = e.config.systemd.services;
        in
        lib.concatStringsSep "\n" (
          lib.mapAttrsToList (
            n: u:
            n
            + " "
            + (lib.concatStringsSep " " ((execStartOf u) ++ (execStartPreOf u) ++ (envOf u)))
          ) units
        );

      hasInfixCI =
        needle: haystack:
        lib.hasInfix (lib.toLower needle) (lib.toLower haystack);

      noPrivateKeyMaterial =
        s:
        !(
          hasInfixCI "BEGIN PRIVATE" s
          || hasInfixCI "BEGIN OPENSSH" s
          || hasInfixCI "PRIVATE KEY" s
          || hasInfixCI "--master" s
        );

      loadCredentialOf =
        u:
        let
          v = u.serviceConfig.LoadCredential or [ ];
        in
        if builtins.isList v then v else [ v ];

      carbonado_module_default_off =
        assert !(unitPresent off);
        assert !(backupPresent off);
        assert !(socketPresent off);
        assert !(timerPresent off);
        assert !(off.config.users.users ? surmount-carbonado);
        assert off.config.surmount.carbonado.enable == false;
        assert off.config.surmount.carbonado.dataDir == defaultDataDir;
        assert off.config.surmount.carbonado.socket == defaultSocket;
        assert off.config.surmount.carbonado.keyDir == defaultKeyDir;
        assert off.config.surmount.carbonado.replication == "both-hosts";
        "carbonado_module_default_off";

      carbonado_put_requires_peer_ack =
        let
          # Force the typed option. tryEval of the nixosSystem attrset alone
          # stays lazy and would miss a type error.
          bad = builtins.tryEval (
            (evalCarbonado {
              enable = true;
              replication = "local-only";
            }).config.surmount.carbonado.replication
          );
          asyncBad = builtins.tryEval (
            (evalCarbonado {
              enable = true;
              replication = "async";
            }).config.surmount.carbonado.replication
          );
        in
        assert cfg.replication == "both-hosts";
        assert gen.replication == "both-hosts";
        assert gen.put_ack == "both-hosts-fsync";
        assert gen.replication_socket == replicationSocket;
        assert lib.hasInfix "both-hosts" moduleText;
        assert lib.hasInfix "fsync" (lib.toLower moduleText);
        assert !(bad.success);
        assert !(asyncBad.success);
        "carbonado_put_requires_peer_ack";

      carbonado_namespace_acl =
        let
          ns = gen.namespaces;
          sploraReaders = ns.splora.readers;
          mailReaders = ns.mail.readers;
          vwReaders = ns.vaultwarden.readers;
          hasUser = u: list: builtins.elem u list;
        in
        assert ns ? heartwood;
        assert ns ? gitbolt;
        assert ns ? mail;
        assert ns ? splora;
        assert ns ? vaultwarden;
        assert ns ? backup;
        assert ns.heartwood.prefix == "heartwood";
        assert ns.gitbolt.prefix == "gitbolt";
        assert ns.mail.prefix == "mail";
        assert ns.splora.prefix == "splora";
        assert ns.vaultwarden.prefix == "vaultwarden";
        assert ns.backup.prefix == "backup";
        assert !(hasUser "splora" mailReaders);
        assert !(hasUser "splora" vwReaders);
        assert !(hasUser "surmount-splora" mailReaders);
        assert !(hasUser "surmount-splora" vwReaders);
        assert hasUser "splora" sploraReaders;
        "carbonado_namespace_acl";

      carbonado_no_key_export =
        let
          storeKey = evalCarbonado {
            enable = true;
            keyDir = storeKeyDir;
          };
          privatePeer = evalCarbonado {
            enable = true;
            peerPublicKeys = {
              surmount-1 = "-----BEGIN " + "PRIVATE KEY-----";
              surmount-2 = publicKeys.surmount-2;
            };
          };
          emptyRecovery = evalCarbonado {
            enable = true;
            recoveryPublicKey = "";
          };
          creds = loadCredentialOf svc;
          credsBackup = loadCredentialOf backup;
          texts = unitTexts on;
          envLive = lib.concatStringsSep " " (envOf svc);
          envBackup = lib.concatStringsSep " " (envOf backup);
          argvLive = lib.concatStringsSep " " (execStartOf svc);
        in
        assert refusedWith storeKey "must not be a /nix/store path";
        assert refusedWith privatePeer "public";
        assert refusedWith emptyRecovery "recoveryPublicKey";
        assert builtins.any (c: lib.hasInfix "host-mlkem:" c) creds;
        assert builtins.any (c: lib.hasInfix "${defaultKeyDir}/mlkem-768.priv" c) creds;
        assert builtins.any (c: lib.hasInfix "host-mlkem:" c) credsBackup;
        assert !(lib.hasInfix defaultKeyDir argvLive);
        assert noPrivateKeyMaterial texts;
        assert noPrivateKeyMaterial envLive;
        assert noPrivateKeyMaterial envBackup;
        assert noPrivateKeyMaterial argvLive;
        assert noPrivateKeyMaterial moduleText;
        assert noPrivateKeyMaterial (builtins.toJSON gen);
        assert !(lib.hasInfix "python" (lib.toLower envLive));
        "carbonado_no_key_export";

      carbonado_gc_respects_pins =
        let
          rwLive = sc.ReadWritePaths or [ ];
          rwBackup = bsc.ReadWritePaths or [ ];
          liveRw = if builtins.isList rwLive then rwLive else [ rwLive ];
          backupRw = if builtins.isList rwBackup then rwBackup else [ rwBackup ];
          liveHasBackup = builtins.any (p: p == backupDataDir || lib.hasPrefix (backupDataDir + "/") (toString p)) liveRw;
        in
        assert gen.gc.respect_pins == true;
        assert gen.gc.respect_backup_retained == true;
        assert gen.gc.live_never_deletes_backup == true;
        assert gen.live_dir == "${defaultDataDir}/live";
        assert gen.backup_dir == backupDataDir;
        assert backupPresent on;
        assert bsc.User == "surmount-carbonado-backup";
        assert sc.User == "surmount-carbonado";
        assert sc.User != bsc.User;
        assert !(liveHasBackup);
        assert builtins.any (p: lib.hasInfix "/live" (toString p)) liveRw;
        assert builtins.any (p: lib.hasInfix "/backup" (toString p)) backupRw;
        "carbonado_gc_respects_pins";

      carbonado_module_units_and_paths =
        let
          ac = sock.socketConfig;
          rules = on.config.systemd.tmpfiles.rules;
          hasRule = needle: builtins.any (r: lib.hasInfix needle r) rules;
          offRules = off.config.systemd.tmpfiles.rules;
          required = on.config.surmount.secrets.requiredHostPaths;
          requiredPaths = map (e: e.path) required;
          pkgsList = on.config.environment.systemPackages;
          argv = lib.concatStringsSep " " (execStartOf svc);
        in
        assert unitPresent on;
        assert backupPresent on;
        assert socketPresent on;
        assert timerPresent on;
        assert unitPresent independent;
        assert ac.ListenStream == defaultSocket;
        assert ac.SocketUser == "surmount-carbonado";
        assert ac.SocketGroup == "surmount-carbonado-clients";
        assert ac.SocketMode == "0660";
        assert liveUser.isSystemUser;
        assert liveUser.group == "surmount-carbonado";
        assert backupUser.isSystemUser;
        assert backupUser.group == "surmount-carbonado-backup";
        assert sc.Type == "simple";
        assert sc.ProtectSystem == "strict";
        assert sc.PrivateTmp == true;
        assert sc.NoNewPrivileges == true;
        assert sc.RestrictAddressFamilies == [ "AF_UNIX" ];
        assert lib.hasInfix "surmount-carbonadod" argv;
        assert lib.hasInfix "start" argv;
        assert lib.hasInfix "--config" argv;
        assert hasRule "d ${defaultDataDir} ";
        assert hasRule "d ${defaultDataDir}/live/heartwood ";
        assert hasRule "d ${defaultDataDir}/live/gitbolt ";
        assert hasRule "d ${defaultDataDir}/live/mail ";
        assert hasRule "d ${defaultDataDir}/live/splora ";
        assert hasRule "d ${defaultDataDir}/live/vaultwarden ";
        assert hasRule "d ${defaultDataDir}/live/backup ";
        assert hasRule "d ${backupDataDir} ";
        assert !(builtins.any (r: lib.hasInfix "d ${defaultDataDir} " r) offRules);
        assert builtins.elem defaultKeyDir requiredPaths;
        assert builtins.any (p: p == fakePkg) pkgsList;
        assert gen.socket == defaultSocket;
        assert gen.format_decode_existing == "CARBONADO20";
        assert gen.envelope == "SURMOUNT-COBJ1";
        assert gen.compression.live == 3;
        assert gen.compression.backup == 20;
        "carbonado_module_units_and_paths";

      carbonado_package_and_docs_pins =
        assert lib.hasInfix "0.7.2" packageText;
        assert lib.hasInfix "0.1.0" packageText;
        assert lib.hasInfix "1.101.0" packageText;
        assert lib.hasInfix "L2-REG" packageText;
        assert lib.hasInfix "SurmountSystems/carbonado" packageText;
        assert lib.hasInfix "SurmountSystems/carbonado-node" packageText;
        assert lib.hasInfix "9f3746ca5f37451fbaff52aadff90863d143530b" packageText;
        assert !(lib.hasInfix "python3" (lib.toLower packageText));
        assert !(lib.hasInfix "python3" (lib.toLower moduleText));
        assert lib.hasInfix "0.7.2" docsText;
        assert lib.hasInfix "0.1.0" docsText;
        assert lib.hasInfix "horizon" docsText;
        assert lib.hasInfix "surmount-1" docsText;
        assert lib.hasInfix "surmount-2" docsText;
        assert lib.hasInfix "L2-REG" docsText;
        assert !(lib.hasInfix "—" docsText);
        assert !(lib.hasInfix "…" docsText);
        "carbonado_package_and_docs_pins";

      results = [
        carbonado_module_default_off
        carbonado_put_requires_peer_ack
        carbonado_namespace_acl
        carbonado_no_key_export
        carbonado_gc_respects_pins
        carbonado_module_units_and_paths
        carbonado_package_and_docs_pins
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
