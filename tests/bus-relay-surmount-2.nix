# Git flake eval of nixosConfigurations.surmount-2: the
# surmount.busRelay.enable option exists, defaults to false, and stays
# false unless host-local-surmount-2 enables it (e.g., when
# dest-eval-contracts runs from a staged path: flake with
# host-local-surmount-2). Quotes webhook-key as the default HMAC
# credential name, PostgreSQL live store tables (bus.seen, bus.events,
# bus.dead, bus.dynamic_routes), and per-host Ed25519 path. No systemd
# oneshot writes HMAC or Ed25519. When enable is false, the relay unit
# must be absent; when host-local-surmount-2 legitimately enables it,
# the relay unit must exist. Does not instantiate the surmount-2
# toplevel.
#
#   nix --option builders '' --option max-jobs 0 eval --raw --file tests/bus-relay-surmount-2.nix
#
# Loaded by tests/dest-eval-contracts.nix. Success token quotes webhook-key.
#
# Throws until nixosConfigurations.surmount-2 imports modules/bus-relay.nix.
let
  flake = builtins.getFlake "git+file://${toString ./..}";
  inherit (flake.inputs.nixpkgs) lib;
  host = flake.nixosConfigurations.surmount-2;
  opts = host.options;
  cfg = host.config;
  gc = cfg.surmount.busRelay.generatedConfig;
  defaultKey = "/var/lib/surmount/secrets/surmount-bus-relay.webhook.sec";
  defaultEd25519 = "/var/lib/surmount/secrets/surmount-bus-relay.ed25519";
  expectedTables = {
    seen = "bus.seen";
    events = "bus.events";
    dead = "bus.dead";
    dynamic_routes = "bus.dynamic_routes";
  };
  keyDesc = toString (opts.surmount.busRelay.keyFile.description or "");
  hostLocalPath = ./.. + "/host-local-surmount-2";
  hasHostLocal = builtins.pathExists hostLocalPath;
  flakeRoot = builtins.unsafeDiscardStringContext (toString (flake.outPath or ./..));
  hostLocalPrefixes = [
    (builtins.unsafeDiscardStringContext (toString hostLocalPath))
    "${flakeRoot}/host-local-surmount-2"
  ];
  isHostLocalFile =
    file:
    let
      s = builtins.unsafeDiscardStringContext (toString file);
    in
    builtins.any (
      prefix:
      s == prefix
      || lib.hasPrefix (prefix + "/") s
      || lib.hasPrefix (prefix + ":") s
      || lib.hasPrefix (prefix + "#") s
    ) hostLocalPrefixes;
  enableDefs = opts.surmount.busRelay.enable.definitionsWithLocations or [ ];
  defValue =
    d:
    let
      v = d.value or null;
    in
    if builtins.isAttrs v && (v._type or null) == "override" then v.content else v;
  nonHostLocalDefs = builtins.filter (d: !(isHostLocalFile (d.file or ""))) enableDefs;
  nonHostLocalTrueDefs = builtins.filter (d: defValue d == true) nonHostLocalDefs;
  allEnableDefsFromHostLocal = nonHostLocalDefs == [ ];
  hostLocalEnabled =
    cfg.surmount.busRelay.enable == true
    && hasHostLocal
    && enableDefs != [ ]
    && allEnableDefsFromHostLocal;
in
if !(opts.surmount ? busRelay) then
  throw "nixosConfigurations.surmount-2 git flake eval: options.surmount.busRelay is missing (import bus-relay into the surmount-2 module list)"
else if !(opts.surmount.busRelay ? enable) then
  throw "nixosConfigurations.surmount-2 git flake eval: options.surmount.busRelay.enable is missing"
else if (opts.surmount.busRelay.enable.default or null) != false then
  throw "nixosConfigurations.surmount-2 git flake eval: options.surmount.busRelay.enable.default must be false"
else if nonHostLocalTrueDefs != [ ] then
  throw "nixosConfigurations.surmount-2 git flake eval: config.surmount.busRelay.enable must not be set true outside host-local-surmount-2"
else if cfg.surmount.busRelay.enable != false && !hostLocalEnabled then
  throw "nixosConfigurations.surmount-2 git flake eval: config.surmount.busRelay.enable must be false without host-local"
else if !(opts.surmount.busRelay ? keyFile) then
  throw "nixosConfigurations.surmount-2 git flake eval: options.surmount.busRelay.keyFile is missing"
else if cfg.surmount.busRelay.keyFile != defaultKey then
  throw "nixosConfigurations.surmount-2 git flake eval: default keyFile must be ${defaultKey}"
else if !(lib.hasInfix "webhook-key" keyDesc) then
  throw "nixosConfigurations.surmount-2 git flake eval: keyFile description must name LoadCredential webhook-key as the default HMAC credential"
else if gc.key_credential != "webhook-key" then
  throw "nixosConfigurations.surmount-2 git flake eval: generatedConfig.key_credential must be webhook-key (default HMAC)"
else if gc.ed25519_credential != "ed25519-key" then
  throw "nixosConfigurations.surmount-2 git flake eval: generatedConfig.ed25519_credential must be ed25519-key"
else if cfg.surmount.busRelay.ed25519KeyFile != defaultEd25519 then
  throw "nixosConfigurations.surmount-2 git flake eval: default ed25519KeyFile must be ${defaultEd25519}"
else if gc.datastore != "postgresql" then
  throw "nixosConfigurations.surmount-2 git flake eval: generatedConfig.datastore must be postgresql"
else if (gc.postgres.tables or { }) != expectedTables then
  throw "nixosConfigurations.surmount-2 git flake eval: postgres.tables must be bus.seen, bus.events, bus.dead, bus.dynamic_routes"
else if (gc.postgres.database or null) != "surmount" then
  throw "nixosConfigurations.surmount-2 git flake eval: postgres.database must be surmount"
else if (gc.postgres.schema or null) != "bus" then
  throw "nixosConfigurations.surmount-2 git flake eval: postgres.schema must be bus"
else if cfg.systemd.services ? surmount-bus-relay-init-key then
  throw "nixosConfigurations.surmount-2 git flake eval: no systemd oneshot may write HMAC on enable"
else if cfg.systemd.services ? surmount-bus-relay-init-ed25519 then
  throw "nixosConfigurations.surmount-2 git flake eval: no systemd oneshot may write Ed25519 on enable"
else if !cfg.surmount.busRelay.enable && (cfg.systemd.services ? surmount-bus-relay) then
  throw "nixosConfigurations.surmount-2 git flake eval: relay unit must be absent when enable is false"
else if hostLocalEnabled && !(cfg.systemd.services ? surmount-bus-relay) then
  throw "nixosConfigurations.surmount-2 host-local eval: relay unit must exist when host-local-surmount-2 enables busRelay"
else
  "bus-relay-surmount-2-ok webhook-key default HMAC"
