# Eval-only contracts for modules/bus-relay.nix: every unit hardening
# setting, the socket and group, the requiredHostPaths entries, the
# owner/group/mode gate on activation and ExecStartPre, LoadCredential as
# the only key path into the unit (webhook-key default HMAC first, then
# ed25519-key), PostgreSQL as the live datastore, eval-time refusal of
# store-path keys, tmpfiles parent dirs when enable, and no oneshot that
# writes HMAC or Ed25519.
# systemd.services.surmount-bus-relay is present iff
# config.surmount.busRelay.enable (relay.enable), including when
# surmount.enable is false. No build: the package is a writeText stand-in.
#
# Call from flake:
#   import ./tests/bus-relay-module.nix { inherit pkgs lib sops-nix; }
# Returns { ok = [ "tbr..." ... ]; } or throws on a failed assert.
#
# Standalone:
#   nix --option builders '' --option max-jobs 0 eval --raw --file tests/bus-relay-module.nix

let
  call =
    {
      pkgs,
      lib,
      sops-nix,
    }:
    let
      fakeRelay = pkgs.writeText "surmount-bus-relay-fake" "";
      defaultKey = "/var/lib/surmount/secrets/surmount-bus-relay.webhook.sec";
      defaultEd25519 = "/var/lib/surmount/secrets/surmount-bus-relay.ed25519";
      serverUrl = "https://api2.cursor.sh/automations/webhook/e9753a0d-5379-53f3-a042-7c8c74757959";
      asList =
        v:
        if v == null then
          [ ]
        else if builtins.isList v then
          v
        else
          [ v ];

      evalRelayAt =
        {
          surmountEnable ? true,
          busRelay ? { },
        }:
        lib.nixosSystem {
          system = pkgs.stdenv.hostPlatform.system;
          modules = [
            sops-nix.nixosModules.sops
            ../modules/options.nix
            ../modules/secrets.nix
            ../modules/bus-relay.nix
            {
              system.stateVersion = "26.05";
              networking.hostName = "bus-relay-eval";
              fileSystems."/" = {
                device = "nodev";
                fsType = "ext4";
              };
              boot.loader.grub.enable = false;
              # Stand-in for modules/remote-builder.nix's ssh user.
              users.groups.nixbuilder = { };
              users.users.nixbuilder = {
                isNormalUser = true;
                group = "nixbuilder";
              };
              surmount = {
                enable = surmountEnable;
                busRelay = {
                  package = fakeRelay;
                }
                // busRelay;
              };
            }
          ];
        };

      evalRelay = busRelay: evalRelayAt { inherit busRelay; };

      failedMessages = e: map (a: a.message) (builtins.filter (a: !a.assertion) e.config.assertions);
      refusedWith = e: needle: builtins.any (m: lib.hasInfix needle m) (failedMessages e);
      unitPresent = e: e.config.systemd.services ? surmount-bus-relay;
      socketPresent = e: e.config.systemd.sockets ? surmount-bus-relay;

      on = evalRelay { enable = true; };
      svc = on.config.systemd.services.surmount-bus-relay;
      sc = svc.serviceConfig;
      sock = on.config.systemd.sockets.surmount-bus-relay;
      relayUser = on.config.users.users.surmount-bus-relay;
      keyCheck = "${fakeRelay}/bin/surmount-bus-relay check-key-file --path ${defaultKey}";
      ed25519Check = "${fakeRelay}/bin/surmount-bus-relay check-key-file --path ${defaultEd25519}";

      tbr1-off-by-default =
        let
          e = evalRelay { };
        in
        assert failedMessages e == [ ];
        assert e.config.surmount.busRelay.enable == false;
        assert (unitPresent e) == e.config.surmount.busRelay.enable;
        assert (socketPresent e) == e.config.surmount.busRelay.enable;
        assert !(e.config.systemd.services ? surmount-bus-relay);
        assert !(e.config.systemd.sockets ? surmount-bus-relay);
        assert !(e.config.system.activationScripts ? surmountBusRelayKey);
        assert !(e.config.system.activationScripts ? surmountBusRelayEd25519);
        assert !(e.config.users.users ? surmount-bus-relay);
        assert !(builtins.any (p: p.path == defaultKey) e.config.surmount.secrets.requiredHostPaths);
        assert !(builtins.any (p: p.path == defaultEd25519) e.config.surmount.secrets.requiredHostPaths);
        "tbr1-off-by-default-ok";

      tbr2-unit-hardening =
        assert failedMessages on == [ ];
        assert on.config.surmount.busRelay.enable == true;
        assert (unitPresent on) == on.config.surmount.busRelay.enable;
        assert svc.enable == on.config.surmount.busRelay.enable;
        assert sc.User == "surmount-bus-relay";
        assert sc.Group == "surmount-bus-relay";
        assert sc.StateDirectory == "surmount-bus-relay";
        assert sc.StateDirectoryMode == "0700";
        assert sc.ProtectSystem == "strict";
        assert sc.ProtectHome == true;
        assert sc.PrivateTmp == true;
        assert sc.PrivateDevices == true;
        assert sc.NoNewPrivileges == true;
        assert sc.CapabilityBoundingSet == [ "" ];
        assert sc.AmbientCapabilities == [ "" ];
        assert sc.MemoryDenyWriteExecute == true;
        assert sc.SystemCallFilter == [ "@system-service" ];
        assert
          sc.RestrictAddressFamilies == [
            "AF_UNIX"
            "AF_INET"
            "AF_INET6"
          ];
        assert sc.UMask == "0077";
        assert sc.RestrictSUIDSGID == true;
        assert sc.SystemCallArchitectures == "native";
        "tbr2-unit-hardening-ok";

      # The key reaches the unit only through LoadCredential: no Environment,
      # EnvironmentFile, or argv carries it.
      tbr3-key-only-via-load-credential =
        assert
          asList sc.LoadCredential == [
            "webhook-key:${defaultKey}"
            "ed25519-key:${defaultEd25519}"
          ];
        assert builtins.head (asList sc.LoadCredential) == "webhook-key:${defaultKey}";
        assert !(sc ? EnvironmentFile);
        assert !(sc ? Environment);
        assert !(lib.hasInfix defaultKey sc.ExecStart);
        assert !(lib.hasInfix defaultEd25519 sc.ExecStart);
        assert lib.hasPrefix "${fakeRelay}/bin/surmount-bus-relay serve --config /nix/store/" sc.ExecStart;
        assert !(lib.hasInfix "webhook" (builtins.toJSON svc.environment));
        "tbr3-key-only-via-load-credential-ok";

      # Fail closed: activation and ExecStartPre (as root) run the
      # owner/group/mode gate; requiredHostPaths lists the key file.
      tbr4-secret-gates =
        assert builtins.any (
          p: p.path == defaultKey && p.kind == "file"
        ) on.config.surmount.secrets.requiredHostPaths;
        assert builtins.any (
          p: p.path == defaultEd25519 && p.kind == "file"
        ) on.config.surmount.secrets.requiredHostPaths;
        assert on.config.system.activationScripts.surmountBusRelayKey.text == keyCheck;
        assert on.config.system.activationScripts.surmountBusRelayEd25519.text == ed25519Check;
        assert
          asList sc.ExecStartPre == [
            "+${keyCheck}"
            "+${ed25519Check}"
          ];
        "tbr4-secret-gates-ok";

      tbr5-socket-and-groups =
        assert sock.socketConfig.ListenStream == "/run/surmount-bus-relay/ingest.sock";
        assert sock.socketConfig.SocketUser == "root";
        assert sock.socketConfig.SocketGroup == "surmount-bus-ingest";
        assert sock.socketConfig.SocketMode == "0660";
        assert builtins.elem "sockets.target" sock.wantedBy;
        assert on.config.users.groups.surmount-bus-ingest.members == [ "nixbuilder" ];
        assert builtins.elem "surmount-bus-relay.socket" svc.requires;
        assert builtins.elem "surmount-bus-relay-admin.socket" svc.requires;
        assert builtins.elem "surmount-bus-relay.socket" svc.after;
        assert builtins.elem "surmount-bus-relay-admin.socket" svc.after;
        assert builtins.elem "postgresql.service" svc.after;
        assert builtins.elem "postgresql.service" svc.wants;
        "tbr5-socket-and-groups-ok";

      # Static system user: no shell, no home, not in the ingest group.
      tbr6-system-user =
        assert relayUser.isSystemUser;
        assert relayUser.group == "surmount-bus-relay";
        assert relayUser.home == "/var/empty";
        assert !relayUser.createHome;
        assert relayUser.shell == "/run/current-system/sw/bin/nologin";
        assert !(builtins.elem "surmount-bus-ingest" relayUser.extraGroups);
        assert builtins.elem fakeRelay on.config.environment.systemPackages;
        "tbr6-system-user-ok";

      tbr7-store-path-key-refused =
        let
          e = evalRelay {
            enable = true;
            keyFile = "/nix/store/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-surmount-bus-relay.webhook.sec";
          };
        in
        assert refusedWith e "must not be a /nix/store path";
        "tbr7-store-path-key-refused-ok";

      tbr8-key-path-charset =
        let
          e = evalRelay {
            enable = true;
            keyFile = "/var/lib/surmount/secrets/bus relay.sec";
          };
          r = evalRelay {
            enable = true;
            keyFile = "relative/surmount-bus-relay.webhook.sec";
          };
        in
        assert refusedWith e "strict absolute host path";
        assert refusedWith r "strict absolute host path";
        "tbr8-key-path-charset-ok";

      tbr9-bad-routes-refused =
        let
          both = evalRelay {
            enable = true;
            routes = [
              {
                sessionId = "sess-1";
                sessionTitle = "Server";
                url = serverUrl;
              }
            ];
          };
          plain = evalRelay {
            enable = true;
            routes = [
              {
                sessionTitle = "Server";
                url = "http://api2.cursor.sh/automations/webhook/x";
              }
            ];
          };
          fallback = evalRelay {
            enable = true;
            fallbackUrl = "http://chief-of-staff.invalid/hook";
          };
        in
        assert refusedWith both "exactly one of sessionId";
        assert refusedWith plain "exactly one of sessionId";
        assert refusedWith fallback "fallbackUrl must be null or an https";
        "tbr9-bad-routes-refused-ok";

      tbr10-first-route-and-config =
        let
          c = on.config.surmount.busRelay.generatedConfig;
        in
        assert
          c.routes == [
            {
              session_id = null;
              session_title = "Server";
              url = serverUrl;
            }
          ];
        assert c.fallback_url == null;
        assert c.state_dir == "/var/lib/surmount-bus-relay";
        assert c.key_credential == "webhook-key";
        assert c.ed25519_credential == "ed25519-key";
        assert c.datastore == "postgresql";
        assert c.postgres.socket == "/run/postgresql";
        assert c.postgres.database == "surmount";
        assert c.postgres.schema == "bus";
        assert
          c.postgres.tables == {
            seen = "bus.seen";
            events = "bus.events";
            dead = "bus.dead";
            dynamic_routes = "bus.dynamic_routes";
          };
        assert c.max_retry_ms == 86400000;
        assert c.retry_base_ms == 5000;
        assert c.retry_cap_ms == 3600000;
        assert c.max_parallel_deliveries == 8;
        assert c.dynamic_url_prefixes == [ "https://api2.cursor.sh/automations/webhook/" ];
        assert !(lib.hasInfix defaultKey (builtins.toJSON c));
        assert !(lib.hasInfix defaultEd25519 (builtins.toJSON c));
        "tbr10-first-route-and-config-ok";

      tbr11-ingest-user-must-exist =
        let
          e = evalRelay {
            enable = true;
            ingestUser = "nobody-declared";
          };
        in
        assert refusedWith e "must be a declared";
        "tbr11-ingest-user-must-exist-ok";

      # Remaining serviceConfig keys not named in tbr2-tbr4. Dropping any
      # one from the unit must fail this eval. Nice stays unset.
      tbr12-service-config-keys =
        assert sc ? Type;
        assert sc.Type == "simple";
        assert sc ? Restart;
        assert sc.Restart == "on-failure";
        assert sc ? RestartSec;
        assert sc.RestartSec == "5s";
        assert sc ? LimitNOFILE;
        assert (toString sc.LimitNOFILE) == "1024";
        assert sc ? DevicePolicy;
        assert sc.DevicePolicy == "closed";
        assert sc ? ProtectKernelTunables;
        assert sc.ProtectKernelTunables == true;
        assert sc ? ProtectKernelModules;
        assert sc.ProtectKernelModules == true;
        assert sc ? ProtectKernelLogs;
        assert sc.ProtectKernelLogs == true;
        assert sc ? ProtectControlGroups;
        assert sc.ProtectControlGroups == true;
        assert sc ? ProtectClock;
        assert sc.ProtectClock == true;
        assert sc ? ProtectHostname;
        assert sc.ProtectHostname == true;
        assert sc ? ProtectProc;
        assert sc.ProtectProc == "invisible";
        assert sc ? ProcSubset;
        assert sc.ProcSubset == "pid";
        assert sc ? RestrictNamespaces;
        assert sc.RestrictNamespaces == true;
        assert sc ? RestrictRealtime;
        assert sc.RestrictRealtime == true;
        assert sc ? LockPersonality;
        assert sc.LockPersonality == true;
        assert sc ? SystemCallErrorNumber;
        assert sc.SystemCallErrorNumber == "EPERM";
        assert sc ? SyslogIdentifier;
        assert sc.SyslogIdentifier == "surmount-bus-relay";
        assert sc ? StandardOutput;
        assert sc.StandardOutput == "journal";
        assert sc ? StandardError;
        assert sc.StandardError == "journal";
        assert sc ? LogRateLimitIntervalSec;
        assert sc.LogRateLimitIntervalSec == "30s";
        assert sc ? LogRateLimitBurst;
        assert (toString sc.LogRateLimitBurst) == "50000";
        assert !(sc ? Nice) || sc.Nice == null;
        "tbr12-service-config-keys-ok";

      # Remaining socketConfig keys not named in tbr5.
      tbr13-socket-config-keys =
        assert sock.socketConfig ? RuntimeDirectory;
        assert sock.socketConfig.RuntimeDirectory == "surmount-bus-relay";
        assert sock.socketConfig ? DirectoryMode;
        assert sock.socketConfig.DirectoryMode == "0755";
        assert sock.socketConfig ? RemoveOnStop;
        assert sock.socketConfig.RemoveOnStop == true;
        "tbr13-socket-config-keys-ok";

      # Module independence: busRelay.enable is sufficient. The ingest
      # socket exists when relay.enable is true even if surmount.enable
      # is false. systemd.services.surmount-bus-relay.enable equals
      # config.surmount.busRelay.enable.
      tbr14-enabled-equals-relay-enable =
        let
          independent = evalRelayAt {
            surmountEnable = false;
            busRelay = {
              enable = true;
            };
          };
        in
        assert independent.config.surmount.enable == false;
        assert independent.config.surmount.busRelay.enable == true;
        assert lib.assertMsg (unitPresent independent)
          "surmount.busRelay.enable true must define systemd.services.surmount-bus-relay even when surmount.enable is false";
        assert lib.assertMsg (socketPresent independent)
          "surmount.busRelay.enable true must define the ingest socket even when surmount.enable is false";
        assert failedMessages independent == [ ];
        assert (unitPresent independent) == independent.config.surmount.busRelay.enable;
        assert (socketPresent independent) == independent.config.surmount.busRelay.enable;
        assert
          independent.config.systemd.services.surmount-bus-relay.enable
          == independent.config.surmount.busRelay.enable;
        "tbr14-enabled-equals-relay-enable-ok";

      # Parent dirs via tmpfiles when enable. The key is placed with
      # `surmount-bus-relay init-key --path`. No systemd oneshot writes it.
      # ExecStartPre stays check-key-file (fail closed).
      tbr15-tmpfiles-init-key-not-oneshot =
        let
          rules = on.config.systemd.tmpfiles.rules;
          hasRule = needle: builtins.any (r: lib.hasInfix needle r) rules;
          independent = evalRelayAt {
            surmountEnable = false;
            busRelay = {
              enable = true;
            };
          };
          independentRules = independent.config.systemd.tmpfiles.rules;
          off = evalRelay { };
          offRules = off.config.systemd.tmpfiles.rules;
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
          oneshots = lib.filterAttrs (
            _: u: (u.serviceConfig.Type or "") == "oneshot"
          ) on.config.systemd.services;
          oneshotTexts = lib.concatLists (
            lib.mapAttrsToList (_: u: (execStartOf u) ++ (execStartPreOf u)) oneshots
          );
          moduleText = builtins.readFile ../modules/bus-relay.nix;
        in
        assert hasRule "d /var/lib/surmount 0755 root root";
        assert hasRule "d /var/lib/surmount/secrets 0700 root root";
        assert builtins.any (r: lib.hasInfix "d /var/lib/surmount 0755 root root" r) independentRules;
        assert builtins.any (
          r: lib.hasInfix "d /var/lib/surmount/secrets 0700 root root" r
        ) independentRules;
        assert !(builtins.any (r: lib.hasInfix "d /var/lib/surmount/secrets 0700" r) offRules);
        assert
          asList sc.ExecStartPre == [
            "+${keyCheck}"
            "+${ed25519Check}"
          ];
        assert lib.hasInfix "check-key-file" (toString sc.ExecStartPre);
        assert !(lib.hasInfix "init-key" (toString sc.ExecStartPre));
        assert !(lib.hasInfix "init-ed25519" (toString sc.ExecStartPre));
        assert !(lib.hasInfix "init-key" sc.ExecStart);
        assert !(lib.hasInfix "init-ed25519" sc.ExecStart);
        assert sc.Type == "simple";
        assert !(on.config.systemd.services ? surmount-bus-relay-init-key);
        assert !(on.config.systemd.services ? surmount-bus-relay-init-ed25519);
        assert !(builtins.any (s: lib.hasInfix "init-key" (toString s)) oneshotTexts);
        assert !(builtins.any (s: lib.hasInfix "init-ed25519" (toString s)) oneshotTexts);
        assert !(builtins.any (s: lib.hasInfix "rotate-key" (toString s)) oneshotTexts);
        assert lib.hasInfix "surmount-bus-relay init-key --path" moduleText;
        assert lib.hasInfix "surmount-bus-relay init-ed25519 --path" moduleText;
        assert lib.hasInfix "init-key" on.options.surmount.busRelay.enable.description;
        assert lib.hasInfix "init-ed25519" on.options.surmount.busRelay.enable.description;
        "tbr15-tmpfiles-init-key-not-oneshot-ok";

      tbr16-admin-socket-and-dynamic-prefixes =
        let
          admin = on.config.systemd.sockets.surmount-bus-relay-admin;
          ac = admin.socketConfig;
          cursorPrefix = "https://api2.cursor.sh/automations/webhook/";
          empty = evalRelay {
            enable = true;
            dynamicRouteUrlPrefixes = [ ];
          };
          httpPrefix = evalRelay {
            enable = true;
            dynamicRouteUrlPrefixes = [ "http://127.0.0.1:" ];
          };
        in
        assert ac.ListenStream == "/run/surmount-bus-relay/admin.sock";
        assert ac.SocketUser == "root";
        assert ac.SocketGroup == "surmount-bus-ingest";
        assert ac.SocketMode == "0660";
        assert ac.FileDescriptorName == "admin";
        assert sock.socketConfig.FileDescriptorName == "ingest";
        assert ac.RuntimeDirectory == "surmount-bus-relay";
        assert ac.DirectoryMode == "0755";
        assert builtins.elem "sockets.target" admin.wantedBy;
        assert ac.Service == "surmount-bus-relay.service";
        assert builtins.elem "surmount-bus-relay.socket" svc.requires;
        assert builtins.elem "surmount-bus-relay-admin.socket" svc.requires;
        assert builtins.elem "surmount-bus-relay.socket" svc.after;
        assert builtins.elem "surmount-bus-relay-admin.socket" svc.after;
        assert on.config.surmount.busRelay.generatedConfig.dynamic_url_prefixes == [ cursorPrefix ];
        assert on.config.surmount.busRelay.dynamicRouteUrlPrefixes == [ cursorPrefix ];
        assert refusedWith empty "Empty or http:// prefix";
        assert refusedWith httpPrefix "Empty or http:// prefix";
        "tbr16-admin-socket-and-dynamic-prefixes-ok";

      tbr17-store-path-ed25519-refused =
        let
          e = evalRelay {
            enable = true;
            ed25519KeyFile = "/nix/store/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-surmount-bus-relay.ed25519";
          };
        in
        assert refusedWith e "must not be a /nix/store path";
        "tbr17-store-path-ed25519-refused-ok";

      tbr18-ed25519-path-charset =
        let
          e = evalRelay {
            enable = true;
            ed25519KeyFile = "/var/lib/surmount/secrets/bus ed25519.key";
          };
          r = evalRelay {
            enable = true;
            ed25519KeyFile = "relative/surmount-bus-relay.ed25519";
          };
        in
        assert refusedWith e "strict absolute host path";
        assert refusedWith r "strict absolute host path";
        "tbr18-ed25519-path-charset-ok";

      tbr19-postgres-identifiers-refused =
        let
          db = evalRelay {
            enable = true;
            postgresDatabase = "surmount;drop";
          };
          schema = evalRelay {
            enable = true;
            postgresSchema = "bus schema";
          };
          sock = evalRelay {
            enable = true;
            postgresSocket = "run/postgresql";
          };
        in
        assert refusedWith db "PostgreSQL identifiers";
        assert refusedWith schema "PostgreSQL identifiers";
        assert refusedWith sock "strict absolute host path";
        "tbr19-postgres-identifiers-refused-ok";

      tbr20-webhook-key-default-hmac =
        let
          off = evalRelay { };
          c = off.config.surmount.busRelay.generatedConfig;
        in
        assert off.config.surmount.busRelay.enable == false;
        assert c.key_credential == "webhook-key";
        assert c.ed25519_credential == "ed25519-key";
        assert c.datastore == "postgresql";
        assert
          c.postgres.tables == {
            seen = "bus.seen";
            events = "bus.events";
            dead = "bus.dead";
            dynamic_routes = "bus.dynamic_routes";
          };
        assert off.config.surmount.busRelay.keyFile == defaultKey;
        assert off.config.surmount.busRelay.ed25519KeyFile == defaultEd25519;
        assert builtins.head (asList sc.LoadCredential) == "webhook-key:${defaultKey}";
        assert
          asList sc.LoadCredential == [
            "webhook-key:${defaultKey}"
            "ed25519-key:${defaultEd25519}"
          ];
        assert !(off.config.systemd.services ? surmount-bus-relay-init-key);
        assert !(off.config.systemd.services ? surmount-bus-relay-init-ed25519);
        "tbr20-webhook-key-default-hmac-ok";

      results = [
        tbr1-off-by-default
        tbr2-unit-hardening
        tbr3-key-only-via-load-credential
        tbr4-secret-gates
        tbr5-socket-and-groups
        tbr6-system-user
        tbr7-store-path-key-refused
        tbr8-key-path-charset
        tbr9-bad-routes-refused
        tbr10-first-route-and-config
        tbr11-ingest-user-must-exist
        tbr12-service-config-keys
        tbr13-socket-config-keys
        tbr14-enabled-equals-relay-enable
        tbr15-tmpfiles-init-key-not-oneshot
        tbr16-admin-socket-and-dynamic-prefixes
        tbr17-store-path-ed25519-refused
        tbr18-ed25519-path-charset
        tbr19-postgres-identifiers-refused
        tbr20-webhook-key-default-hmac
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
      sops-nix = flake.inputs.sops-nix;
    in
    builtins.concatStringsSep "\n" (call { inherit pkgs lib sops-nix; }).ok;
}
