# Dest-eval: Heartwood 7.3 T7 management UI PostgreSQL 18 datastore.
# Named dest dest-eval token: management-ui-pg-ok
# Crate tests (real PostgreSQL 18, dest cargo, never horizon cargo):
#   ui_accounts_and_bans_migrate
#   ui_session_cross_host_verify
#   ui_replay_rejected_across_hosts
#   ui_rate_limit_global
#   ui_nwc_encrypted_at_rest
# live in crates/management-ui/tests/heartwood_t7.rs.
# Dest copy /home/nixbuilder/surmount-server-dest-parallel/t7/.
# CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t7 never /dev/shm.
# Dest file lock /tmp/grok-oss-builder.lock. Horizon never runs cargo.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/management-ui-pg.nix
#
# Loaded by tests/dest-eval-contracts.nix as a required toToken load.
# Dest-eval of T7 crate tests is instantiate-only string presence in
# crates/management-ui/tests/heartwood_t7.rs. Dest cargo owns green.
# Keep start_onion_discovery and start_ha_status in main.rs.
# Instantiate only. Do not nix build. Do not just deploy.
# Package is a writeText stand-in (eval strings only). No Python.
{
  flake ? builtins.getFlake (toString ./..),
  pkgs ? flake.inputs.nixpkgs.legacyPackages.x86_64-linux,
  lib ? flake.inputs.nixpkgs.lib,
  ...
}:
let
  # dest-eval-contracts passes flake.nix nixpkgs.lib (mail-vps nixosSystem).
  # Do not re-bind lib from flake.inputs.nixpkgs.lib (unextended tree lib
  # has no nixosSystem). Keep pkgs from the argument.
  fakeUi = pkgs.writeText "surmount-management-ui-fake" "";
  moduleText = builtins.readFile ../modules/management-ui.nix;
  schemaText = builtins.readFile ../crates/management-ui/migrations/ui/0001_init.sql;
  pgSrc = builtins.readFile ../crates/management-ui/src/pg.rs;
  crateTests = builtins.readFile ../crates/management-ui/tests/heartwood_t7.rs;
  mainSrc = builtins.readFile ../crates/management-ui/src/main.rs;
  defaultSocket = "/run/postgresql";
  defaultDb = "surmount";
  defaultSchema = "ui";
  expectedUrl = "postgresql:///${defaultDb}?host=${defaultSocket}";

  evalUi =
    extra:
    lib.nixosSystem {
      system = "x86_64-linux";
      specialArgs = {
        specialArgs = { };
      };
      modules = [
        ../modules/options.nix
        ../modules/management-ui.nix
        {
          nixpkgs.overlays = [
            (_final: prev: {
              surmount-management-ui = fakeUi;
            })
          ];
          system.stateVersion = "26.05";
          networking.hostName = "management-ui-pg-dest-eval";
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
          services.postgresql.enable = true;
          surmount.enable = true;
          surmount.managementUi.package = fakeUi;
        }
        # Nested extra.managementUi.storage.* must merge; shallow // drops it.
        { surmount = extra; }
      ];
    };

  on = evalUi { };
  cfg = on.config;
  ui = cfg.surmount.managementUi;
  svc = cfg.systemd.services.surmount-management-ui or { };
  sc = svc.serviceConfig or { };
  env =
    let
      raw = sc.Environment or [ ];
    in
    if builtins.isList raw then lib.concatStringsSep "\n" raw else toString raw;
  after = svc.after or [ ];
  wants = svc.wants or [ ];

  sqliteTry = builtins.tryEval (
    (evalUi {
      managementUi.storage.backend = "sqlite";
    }).config.surmount.managementUi.storage.backend
  );

  storeSocketTry = builtins.tryEval (
    (evalUi {
      managementUi.storage.databaseSocket = "/nix/store/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-pg";
    }).config.surmount.managementUi.storage.databaseSocket
  );

  failedAssertions = builtins.filter (a: !a.assertion) (cfg.assertions or [ ]);
  failedMessages = map (a: a.message) failedAssertions;
in
if !(cfg.systemd.services ? surmount-management-ui) then
  throw "management-ui-pg-dest-eval: surmount-management-ui.service must exist"
else if ui.storage.backend != "postgresql" then
  throw "management-ui-pg-dest-eval: storage.backend must be postgresql"
else if ui.storage.databaseSocket != defaultSocket then
  throw "management-ui-pg-dest-eval: storage.databaseSocket default must be /run/postgresql"
else if ui.storage.database != defaultDb then
  throw "management-ui-pg-dest-eval: storage.database default must be surmount"
else if ui.storage.schema != defaultSchema then
  throw "management-ui-pg-dest-eval: storage.schema default must be ui"
else if !(lib.hasInfix "SURMOUNT_STORAGE_BACKEND=postgresql" env) then
  throw "management-ui-pg-dest-eval: Environment must emit SURMOUNT_STORAGE_BACKEND=postgresql"
else if !(lib.hasInfix "SURMOUNT_DATABASE_SOCKET=${defaultSocket}" env) then
  throw "management-ui-pg-dest-eval: Environment must emit SURMOUNT_DATABASE_SOCKET"
else if !(lib.hasInfix "SURMOUNT_DATABASE_SCHEMA=${defaultSchema}" env) then
  throw "management-ui-pg-dest-eval: Environment must emit SURMOUNT_DATABASE_SCHEMA=ui"
else if !(lib.hasInfix "DATABASE_URL=${expectedUrl}" env) then
  throw "management-ui-pg-dest-eval: DATABASE_URL must be passwordless peer-auth postgresql:///surmount?host=/run/postgresql"
else if lib.hasInfix "password=" (lib.toLower env) then
  throw "management-ui-pg-dest-eval: DATABASE_URL / Environment must not contain a password"
else if lib.hasInfix "sqlite" (lib.toLower env) then
  throw "management-ui-pg-dest-eval: Environment must not mention sqlite"
else if sqliteTry.success then
  throw "management-ui-pg-dest-eval: storage.backend sqlite must fail evaluation"
else if storeSocketTry.success then
  throw "management-ui-pg-dest-eval: a /nix/store databaseSocket must fail evaluation"
else if !(lib.elem "postgresql.service" after) then
  throw "management-ui-pg-dest-eval: unit after= must include postgresql.service"
else if !(lib.elem "postgresql.service" wants) then
  throw "management-ui-pg-dest-eval: unit wants= must include postgresql.service (wants, not requires)"
else if lib.hasInfix "ensureUsers" moduleText then
  throw "management-ui-pg-dest-eval: module must not call ensureUsers (Python SQL checker)"
else if !(lib.hasInfix "types.enum [ \"postgresql\" ]" moduleText) then
  throw "management-ui-pg-dest-eval: storage.backend enum must be postgresql only"
else if !(lib.hasInfix "PostgreSQL 18" moduleText) then
  throw "management-ui-pg-dest-eval: module must name PostgreSQL 18"
else if !(lib.hasInfix "Heartwood 7.3" moduleText) then
  throw "management-ui-pg-dest-eval: module must name Heartwood 7.3"
else if !(lib.hasInfix "CREATE SCHEMA IF NOT EXISTS ui" schemaText) then
  throw "management-ui-pg-dest-eval: ui/0001_init.sql must create schema ui"
else if !(lib.hasInfix "ui.accounts" schemaText) then
  throw "management-ui-pg-dest-eval: schema must declare ui.accounts"
else if !(lib.hasInfix "ui.bans" schemaText) then
  throw "management-ui-pg-dest-eval: schema must declare ui.bans"
else if !(lib.hasInfix "ui.whitelist_last_used" schemaText) then
  throw "management-ui-pg-dest-eval: schema must declare ui.whitelist_last_used"
else if !(lib.hasInfix "ui.sessions" schemaText) then
  throw "management-ui-pg-dest-eval: schema must declare ui.sessions"
else if !(lib.hasInfix "ui.auth_replays" schemaText) then
  throw "management-ui-pg-dest-eval: schema must declare ui.auth_replays"
else if !(lib.hasInfix "ui.rate_limits" schemaText) then
  throw "management-ui-pg-dest-eval: schema must declare ui.rate_limits"
else if !(lib.hasInfix "ui.nwc_connections" schemaText) then
  throw "management-ui-pg-dest-eval: schema must declare ui.nwc_connections"
else if !(lib.hasInfix "envelope bytea" schemaText) then
  throw "management-ui-pg-dest-eval: ui.nwc_connections.envelope must be BYTEA"
else if !(lib.hasInfix "SQLite is not a product store" pgSrc) then
  throw "management-ui-pg-dest-eval: pg.rs must refuse SQLite as a product store"
else if !(lib.hasInfix "180000" pgSrc) then
  throw "management-ui-pg-dest-eval: pg.rs must require PostgreSQL 18 (server_version_num 180000)"
else if !(lib.hasInfix "fn ui_accounts_and_bans_migrate" crateTests) then
  throw "management-ui-pg-dest-eval: heartwood_t7.rs must name ui_accounts_and_bans_migrate"
else if !(lib.hasInfix "fn ui_nwc_encrypted_at_rest" crateTests) then
  throw "management-ui-pg-dest-eval: heartwood_t7.rs must name ui_nwc_encrypted_at_rest"
else if !(lib.hasInfix "fn ui_session_cross_host_verify" crateTests) then
  throw "management-ui-pg-dest-eval: heartwood_t7.rs must name ui_session_cross_host_verify"
else if !(lib.hasInfix "fn ui_replay_rejected_across_hosts" crateTests) then
  throw "management-ui-pg-dest-eval: heartwood_t7.rs must name ui_replay_rejected_across_hosts"
else if !(lib.hasInfix "fn ui_rate_limit_global" crateTests) then
  throw "management-ui-pg-dest-eval: heartwood_t7.rs must name ui_rate_limit_global"
else if !(lib.hasInfix "start_ha_status" mainSrc) then
  throw "management-ui-pg-dest-eval: main.rs must keep start_ha_status"
else if !(lib.hasInfix "start_onion_discovery" mainSrc) then
  throw "management-ui-pg-dest-eval: main.rs must keep start_onion_discovery"
else if failedAssertions != [ ] then
  throw (
    "management-ui-pg-dest-eval: enable-true eval has failed assertions: "
    + lib.concatStringsSep " | " failedMessages
  )
else
  "management-ui-pg-ok"
