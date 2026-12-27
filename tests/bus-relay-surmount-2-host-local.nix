# Eval-only: a synthetic overlay matching host-local-surmount-2 yields
# busRelay.enable == true, the default Server route, ingest socket 0660,
# ingest user nixbuilder, nixbuilder.pub keyFiles, and LoadCredential
# webhook-key (default HMAC) first, then ed25519-key. PostgreSQL live
# store tables bus.seen, bus.events, bus.dead, bus.dynamic_routes. No
# systemd oneshot writes HMAC or Ed25519. Does not import the gitignored
# host-local file. Not a path: flake of this checkout. A second eval
# enables the relay with surmount.enable = false (module independence;
# the mail stack is not required).
#
#   nix --option builders '' --option max-jobs 0 eval --raw --file tests/bus-relay-surmount-2-host-local.nix
#
# Returns bus-relay-surmount-2-host-local-ok or throws. No build: the
# package is a writeText stand-in. Does not instantiate
# nixosConfigurations.surmount-2.config.system.build.toplevel.
let
  lock = builtins.fromJSON (builtins.readFile ../flake.lock);
  fetchLocked =
    inputName:
    let
      n = lock.nodes.${lock.nodes.root.inputs.${inputName}}.locked;
    in
    builtins.fetchTree {
      type = n.type;
      owner = n.owner;
      repo = n.repo;
      rev = n.rev;
      narHash = n.narHash;
    };
  nixpkgsSrc = fetchLocked "nixpkgs";
  sopsSrc = fetchLocked "sops-nix";
  system = "x86_64-linux";
  pkgs = import nixpkgsSrc {
    inherit system;
    config = { };
    overlays = [ ];
  };
  inherit (pkgs) lib;
  evalConfig = import (nixpkgsSrc + "/nixos/lib/eval-config.nix");

  fakeRelay = pkgs.writeText "surmount-bus-relay-fake" "";
  nixbuilderPub = pkgs.writeText "nixbuilder.pub" "# synthetic-nixbuilder-pub-placeholder\n";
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
  expectedLoadCredential = [
    "webhook-key:${defaultKey}"
    "ed25519-key:${defaultEd25519}"
  ];
  expectedTables = {
    seen = "bus.seen";
    events = "bus.events";
    dead = "bus.dead";
    dynamic_routes = "bus.dynamic_routes";
  };

  # Matches host-local-surmount-2: enable the relay; keep nixbuilder.pub
  # keyFiles. Grok OSS is a sessionTitle-only comment until Surmount
  # supplies the URL (do not invent one).
  syntheticHostLocal = {
    surmount.busRelay.enable = true;
    # When Surmount supplies the Grok OSS webhook URL, append:
    # { sessionTitle = "Grok OSS"; url = "https://..."; }
    users.users.nixbuilder.openssh.authorizedKeys.keyFiles = [ nixbuilderPub ];
  };

  evalNixos =
    {
      surmountEnable,
      extra ? { },
    }:
    evalConfig {
      inherit system pkgs;
      modules = [
        (sopsSrc + "/modules/sops")
        ../modules/options.nix
        ../modules/secrets.nix
        ../modules/bus-relay.nix
        {
          system.stateVersion = "26.05";
          networking.hostName = "bus-relay-surmount-2-host-local-eval";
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
          surmount.enable = surmountEnable;
          surmount.busRelay.package = fakeRelay;
        }
        extra
      ];
    };

  failedMessages = e: map (a: a.message) (builtins.filter (a: !a.assertion) e.config.assertions);

  hostLocal = evalNixos {
    surmountEnable = true;
    extra = syntheticHostLocal;
  };
  independence = evalNixos {
    surmountEnable = false;
    extra = {
      surmount.busRelay.enable = true;
    };
  };

  hl = hostLocal.config;
  hlSvc = hl.systemd.services.surmount-bus-relay or { };
  hlSc = hlSvc.serviceConfig or { };
  hlSock = hl.systemd.sockets.surmount-bus-relay or { };
  hlAdminSock = hl.systemd.sockets.surmount-bus-relay-admin or { };
  hlKeyFiles = hl.users.users.nixbuilder.openssh.authorizedKeys.keyFiles;
  hlRoute = builtins.head hl.surmount.busRelay.routes;
  hlGenerated = hl.surmount.busRelay.generatedConfig;
  cursorPrefix = "https://api2.cursor.sh/automations/webhook/";
  ind = independence.config;
  indSc = ind.systemd.services.surmount-bus-relay.serviceConfig or { };
  hlLoad = asList (hlSc.LoadCredential or null);
  indLoad = asList (indSc.LoadCredential or null);
  hlTmpfiles = hl.systemd.tmpfiles.rules or [ ];
  hasTmp = needle: builtins.any (r: lib.hasInfix needle r) hlTmpfiles;
  execStartOf =
    u:
    let
      v = u.serviceConfig.ExecStart or null;
    in
    asList v;
  execStartPreOf =
    u:
    let
      v = u.serviceConfig.ExecStartPre or null;
    in
    asList v;
  oneshots = lib.filterAttrs (_: u: (u.serviceConfig.Type or "") == "oneshot") hl.systemd.services;
  oneshotTexts = lib.concatLists (
    lib.mapAttrsToList (_: u: (execStartOf u) ++ (execStartPreOf u)) oneshots
  );
in
if failedMessages hostLocal != [ ] then
  throw "synthetic host-local overlay eval failed assertions: ${builtins.toJSON (failedMessages hostLocal)}"
else if hl.surmount.busRelay.enable != true then
  throw "synthetic overlay matching host-local-surmount-2 must yield busRelay.enable == true"
else if !(hl.systemd.sockets ? surmount-bus-relay) then
  throw "synthetic overlay matching host-local-surmount-2 must create the ingest socket"
else if !(hl.systemd.services ? surmount-bus-relay) then
  throw "synthetic overlay matching host-local-surmount-2 must create the relay unit"
else if hlSock.socketConfig.SocketMode != "0660" then
  throw "ingest socket SocketMode must be 0660"
else if hlSock.socketConfig.ListenStream != "/run/surmount-bus-relay/ingest.sock" then
  throw "ingest socket ListenStream must be /run/surmount-bus-relay/ingest.sock"
else if hlSock.socketConfig.SocketUser != "root" then
  throw "ingest socket SocketUser must be root"
else if hlSock.socketConfig.SocketGroup != "surmount-bus-ingest" then
  throw "ingest socket SocketGroup must be surmount-bus-ingest"
else if hl.users.groups.surmount-bus-ingest.members != [ "nixbuilder" ] then
  throw "surmount-bus-ingest members must be exactly nixbuilder"
else if hl.surmount.busRelay.ingestUser != "nixbuilder" then
  throw "ingestUser must be nixbuilder"
else if hl.surmount.busRelay.keyFile != defaultKey then
  throw "default keyFile must be the host HMAC path"
else if hl.surmount.busRelay.ed25519KeyFile != defaultEd25519 then
  throw "default ed25519KeyFile must be /var/lib/surmount/secrets/surmount-bus-relay.ed25519 (generated on-host, never copied)"
else if hlLoad != expectedLoadCredential then
  throw "relay unit must LoadCredential webhook-key (default HMAC) first, then ed25519-key"
else if builtins.head hlLoad != "webhook-key:${defaultKey}" then
  throw "default HMAC LoadCredential must be webhook-key"
else if hlSc ? EnvironmentFile then
  throw "relay unit must not set EnvironmentFile"
else if hlSc ? Environment then
  throw "relay unit must not set Environment"
else if lib.hasInfix defaultKey (toString hlSc.ExecStart) then
  throw "relay ExecStart must not carry the HMAC key path"
else if lib.hasInfix defaultEd25519 (toString hlSc.ExecStart) then
  throw "relay ExecStart must not carry the Ed25519 key path"
else if hlRoute.sessionTitle != "Server" then
  throw "default first route sessionTitle must be Server"
else if hlRoute.url != serverUrl then
  throw "default first route must keep the Server webhook URL"
else if hlRoute.sessionId != null then
  throw "default first route must not set sessionId"
else if
  hlGenerated.routes != [
    {
      session_id = null;
      session_title = "Server";
      url = serverUrl;
    }
  ]
then
  throw "generatedConfig first route must be the Server webhook"
else if builtins.length hlKeyFiles != 1 then
  throw "synthetic overlay must set nixbuilder.pub keyFiles (one entry)"
else if !(lib.hasSuffix "nixbuilder.pub" (toString (builtins.head hlKeyFiles))) then
  throw "nixbuilder authorizedKeys.keyFiles must name nixbuilder.pub"
else if ind.surmount.enable != false then
  throw "module-independence eval must keep surmount.enable == false"
else if ind.surmount.busRelay.enable != true then
  throw "module-independence eval must yield busRelay.enable == true with surmount.enable == false"
else if !(ind.systemd.sockets ? surmount-bus-relay) then
  throw "enabling the relay with surmount.enable = false must still create the ingest socket (module independence)"
else if !(ind.systemd.services ? surmount-bus-relay) then
  throw "enabling the relay with surmount.enable = false must still create the relay unit (module independence)"
else if ind.systemd.sockets.surmount-bus-relay.socketConfig.SocketMode != "0660" then
  throw "module-independence ingest socket SocketMode must be 0660"
else if indLoad != expectedLoadCredential then
  throw "module-independence relay unit must LoadCredential webhook-key (default HMAC) first, then ed25519-key"
else if builtins.head indLoad != "webhook-key:${defaultKey}" then
  throw "module-independence default HMAC LoadCredential must be webhook-key"
else if !(hl.systemd.sockets ? surmount-bus-relay-admin) then
  throw "synthetic overlay matching host-local-surmount-2 must create the admin socket"
else if (hlAdminSock.socketConfig.ListenStream or null) != "/run/surmount-bus-relay/admin.sock" then
  throw "admin socket ListenStream must be /run/surmount-bus-relay/admin.sock"
else if (hlAdminSock.socketConfig.SocketUser or null) != "root" then
  throw "admin socket SocketUser must be root"
else if (hlAdminSock.socketConfig.SocketGroup or null) != "surmount-bus-ingest" then
  throw "admin socket SocketGroup must be surmount-bus-ingest"
else if (hlAdminSock.socketConfig.SocketMode or null) != "0660" then
  throw "admin socket SocketMode must be 0660"
else if (hlAdminSock.socketConfig.FileDescriptorName or null) != "admin" then
  throw "admin socket FileDescriptorName must be admin"
else if (hlSock.socketConfig.FileDescriptorName or null) != "ingest" then
  throw "ingest socket FileDescriptorName must be ingest"
else if (hlAdminSock.socketConfig.RuntimeDirectory or null) != "surmount-bus-relay" then
  throw "admin socket RuntimeDirectory must be surmount-bus-relay"
else if (hlAdminSock.socketConfig.DirectoryMode or null) != "0755" then
  throw "admin socket DirectoryMode must be 0755"
else if !(builtins.elem "surmount-bus-relay.socket" (hlSvc.requires or [ ])) then
  throw "relay unit must require surmount-bus-relay.socket"
else if !(builtins.elem "surmount-bus-relay-admin.socket" (hlSvc.requires or [ ])) then
  throw "relay unit must require surmount-bus-relay-admin.socket"
else if (hlGenerated.dynamic_url_prefixes or null) != [ cursorPrefix ] then
  throw "generatedConfig dynamic_url_prefixes default must be the Cursor prefix"
else if (hlGenerated.key_credential or null) != "webhook-key" then
  throw "generatedConfig.key_credential must be webhook-key (default HMAC)"
else if (hlGenerated.ed25519_credential or null) != "ed25519-key" then
  throw "generatedConfig.ed25519_credential must be ed25519-key"
else if (hlGenerated.datastore or null) != "postgresql" then
  throw "generatedConfig.datastore must be postgresql (live store)"
else if (hlGenerated.postgres.tables or { }) != expectedTables then
  throw "generatedConfig.postgres.tables must be bus.seen, bus.events, bus.dead, bus.dynamic_routes"
else if (hlGenerated.postgres.database or null) != "surmount" then
  throw "generatedConfig.postgres.database must be surmount"
else if (hlGenerated.postgres.schema or null) != "bus" then
  throw "generatedConfig.postgres.schema must be bus"
else if !(builtins.elem "postgresql.service" (hlSvc.after or [ ])) then
  throw "relay unit must start after postgresql.service"
else if !(builtins.elem "postgresql.service" (hlSvc.wants or [ ])) then
  throw "relay unit must want postgresql.service"
else if !(hasTmp "d /var/lib/surmount 0755 root root") then
  throw "enable must create tmpfiles parent /var/lib/surmount 0755"
else if !(hasTmp "d /var/lib/surmount/secrets 0700 root root") then
  throw "enable must create tmpfiles parent /var/lib/surmount/secrets 0700"
else if hl.systemd.services ? surmount-bus-relay-init-key then
  throw "no systemd oneshot may write HMAC on enable"
else if hl.systemd.services ? surmount-bus-relay-init-ed25519 then
  throw "no systemd oneshot may write Ed25519 on enable"
else if (hlSc.Type or null) != "simple" then
  throw "relay unit Type must be simple (not oneshot)"
else if lib.hasInfix "init-key" (toString (hlSc.ExecStartPre or "")) then
  throw "ExecStartPre must not run init-key"
else if lib.hasInfix "init-ed25519" (toString (hlSc.ExecStartPre or "")) then
  throw "ExecStartPre must not run init-ed25519"
else if builtins.any (s: lib.hasInfix "init-key" (toString s)) oneshotTexts then
  throw "no systemd oneshot ExecStart/ExecStartPre may run init-key"
else if builtins.any (s: lib.hasInfix "init-ed25519" (toString s)) oneshotTexts then
  throw "no systemd oneshot ExecStart/ExecStartPre may run init-ed25519"
else if
  !(builtins.any (p: p.path == defaultKey && p.kind == "file") hl.surmount.secrets.requiredHostPaths)
then
  throw "requiredHostPaths must list the HMAC key file"
else if
  !(
    builtins.any (p: p.path == defaultEd25519 && p.kind == "file") hl.surmount.secrets.requiredHostPaths
  )
then
  throw "requiredHostPaths must list the per-host Ed25519 key file"
else if !(hl.system.activationScripts ? surmountBusRelayKey) then
  throw "activation must run check-key-file on the HMAC path"
else if !(hl.system.activationScripts ? surmountBusRelayEd25519) then
  throw "activation must run check-key-file on the Ed25519 path"
else
  "bus-relay-surmount-2-host-local-ok webhook-key default HMAC"
