# Cutover stays off by default. With cutover off the module leaves the live
# Stalwart 0.16 service alone: same data directory, same store path, same
# ExecStart. Cutover without an explicit accept throws at eval. Cutover with
# accept runs the 1.x package on the migrated v1 store path, never on the live
# 0.16 store, and refuses a 1.x package older than the one stalwart-migrate
# writes stores for.
#
#   nice -n 19 nix-instantiate --eval --strict tests/stalwart-store-migrate.nix
#
# Does not embed host addresses, guest sizes, secrets, or blob hashes.
let
  flake = builtins.getFlake (toString ./..);
  system = builtins.currentSystem;
  inherit (flake.inputs.nixpkgs) lib;
  pkgs = flake.inputs.nixpkgs.legacyPackages.${system};
  fakeBin = name: pkgs.writeShellScriptBin name "exit 0";
  # Distinct script so the 1.x fake has a different store path (and so a
  # different ExecStart) than the live 0.16 fake.
  fakeV1 = version: (pkgs.writeShellScriptBin "stalwart" "exit 3") // { inherit version; };

  evalMail =
    extraModules: extraSurmount:
    lib.nixosSystem {
      inherit system;
      modules = [
        ../modules/options.nix
        ../modules/stalwart-service.nix
        ../modules/mail.nix
        {
          nixpkgs.overlays = [
            (_final: _prev: {
              stalwart-mail = fakeBin "stalwart";
              stalwart-mail-v1 = fakeV1 "1.3.2";
              stalwart-migrate = fakeBin "stalwart-migrate";
              stalwart-cli = fakeBin "stalwart-cli";
              vandelay = fakeBin "vandelay";
              surmount-mail-import = fakeBin "surmount-mail-import";
              surmount-deploy-host = fakeBin "surmount-deploy-host";
            })
          ];
          system.stateVersion = "26.05";
          networking.hostName = "stalwart-store-migrate-eval";
          fileSystems."/" = {
            device = "nodev";
            fsType = "ext4";
          };
          boot.loader.grub.enable = false;
          surmount = {
            enable = true;
            managementUi.enable = false;
          }
          // extraSurmount;
        }
      ]
      ++ extraModules;
    };

  migrateModule = ../modules/stalwart-store-migrate.nix;
  failedAssertions = e: builtins.filter (a: !a.assertion) e.config.assertions;
  dataDirOf = e: e.config.services.stalwart.dataDir;
  mailDataDirOf = e: e.config.surmount.mailDataDir;
  storePathOf = e: e.config.services.stalwart.storePath;
  execOf = e: e.config.systemd.services.stalwart-mail.serviceConfig.ExecStart;
  envOf = e: e.config.systemd.services.stalwart-mail.environment;
  packagesOf = e: map (p: p.name) e.config.environment.systemPackages;

  # Same store settings mail.nix already applies. No migrate module.
  baseline = evalMail [ ] { };

  # Module present, cutover left off (also the option default).
  off = evalMail [ migrateModule ] { };

  # Same discharge as nixos system.build.toplevel (lib.asserts.checkAssertWarn).
  # Cutover without accept throws inside the assertion thunk.
  discharge =
    e:
    lib.asserts.checkAssertWarn e.config.assertions e.config.warnings (
      builtins.deepSeq (toString (dataDirOf e)) (builtins.deepSeq (toString (execOf e)) true)
    );

  refused = builtins.tryEval (
    discharge (
      evalMail [ migrateModule ] {
        stalwartStoreMigrate.cutover = true;
        stalwartStoreMigrate.acceptSkippedObjects = false;
      }
    )
  );

  accepted = evalMail [ migrateModule ] {
    stalwartStoreMigrate.cutover = true;
    stalwartStoreMigrate.acceptSkippedObjects = true;
  };

  withRolePermissions = evalMail [ migrateModule ] {
    stalwartStoreMigrate.cutover = true;
    stalwartStoreMigrate.acceptSkippedObjects = true;
    stalwartStoreMigrate.updateRolePermissions = true;
  };

  # A 1.x package older than the stores stalwart-migrate writes.
  tooOld = builtins.tryEval (
    discharge (
      evalMail
        [
          migrateModule
          { surmount.stalwartStoreMigrate.v1Package = fakeV1 "1.0.2"; }
        ]
        {
          stalwartStoreMigrate.cutover = true;
          stalwartStoreMigrate.acceptSkippedObjects = true;
        }
    )
  );

  # Pointing the 1.x engine at the live 0.16 store must fail.
  liveStore = builtins.tryEval (
    discharge (
      evalMail [ migrateModule ] {
        stalwartStoreMigrate.cutover = true;
        stalwartStoreMigrate.acceptSkippedObjects = true;
        stalwartStoreMigrate.v1StorePath = "${mailDataDirOf off}/db";
      }
    )
  );

  # The one-restart role permission switch is meaningless without cutover.
  rolesWithoutCutover = evalMail [ migrateModule ] {
    stalwartStoreMigrate.updateRolePermissions = true;
  };

  # Cutover off: nothing about the live service changes.
  sameStore =
    e:
    toString (dataDirOf e) == toString (dataDirOf baseline)
    && toString (mailDataDirOf e) == toString (mailDataDirOf baseline)
    && toString (storePathOf e) == toString (storePathOf baseline)
    && toString (execOf e) == toString (execOf baseline);

  v1Path = "${mailDataDirOf accepted}/db-v1";
in
assert refused.success == false;
assert tooOld.success == false;
assert liveStore.success == false;
assert discharge off;
assert discharge accepted;
assert discharge withRolePermissions;
assert failedAssertions off == [ ];
assert failedAssertions accepted == [ ];
assert (builtins.length (failedAssertions rolesWithoutCutover)) == 1;
assert off.config.surmount.stalwartStoreMigrate.cutover == false;
assert off.config.surmount.stalwartStoreMigrate.acceptSkippedObjects == false;
assert toString (dataDirOf off) == toString (mailDataDirOf off);
assert sameStore off;
assert !(envOf off ? STALWART_UPDATE_ROLE_PERMISSIONS);
assert builtins.elem "stalwart-migrate" (packagesOf off);
assert accepted.config.surmount.stalwartStoreMigrate.cutover == true;
assert accepted.config.surmount.stalwartStoreMigrate.acceptSkippedObjects == true;
# Cutover moves the service to the 1.x engine and the migrated store only.
assert toString (storePathOf accepted) == v1Path;
assert toString (storePathOf accepted) != toString (storePathOf baseline);
assert toString (execOf accepted) != toString (execOf baseline);
assert toString (dataDirOf accepted) == toString (dataDirOf baseline);
assert toString (mailDataDirOf accepted) == toString (mailDataDirOf baseline);
assert !(envOf accepted ? STALWART_UPDATE_ROLE_PERMISSIONS);
assert (envOf withRolePermissions).STALWART_UPDATE_ROLE_PERMISSIONS == "true";
{
  ok = "stalwart-store-migrate-ok";
  mailDataDirOption = "surmount.mailDataDir";
  stalwartDataDirOption = "services.stalwart.dataDir";
  dataDir = toString (dataDirOf off);
  storePath = toString (storePathOf off);
  v1StorePath = toString (storePathOf accepted);
  dataDirMatchesMailDataDir = toString (dataDirOf off) == toString (mailDataDirOf off);
  cutoverDefault = off.config.surmount.stalwartStoreMigrate.cutover;
  acceptSkippedObjectsDefault = off.config.surmount.stalwartStoreMigrate.acceptSkippedObjects;
  refusedThrew = !refused.success;
  tooOldThrew = !tooOld.success;
  liveStoreThrew = !liveStore.success;
  offMatchesBaseline = sameStore off;
  cutoverRetargetsStore = toString (storePathOf accepted) == v1Path;
}
