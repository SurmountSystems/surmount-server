# Isolated Arti dest-eval contracts (spec 4 / 10 L2-1A).
# Named dest dest-eval tokens:
#   arti_each_service_has_distinct_daemon_user_and_paths
#   arti_catalog_exposes_only_declared_ports
#   arti_private_services_require_restricted_discovery
#   arti_package_enables_restricted_discovery
#   arti_module_contains_no_shell_helpers
#   arti_launch_never_regenerates_missing_identity
#   arti_override_cannot_weaken_restricted_discovery
#   arti_override_cannot_drop_restricted_discovery_toml
#   arti_override_cannot_open_undeclared_or_forbidden_ports
#
# Call from flake (L2-REG checks.x86_64-linux.arti-isolated):
#   import ./tests/arti-isolated.nix { inherit pkgs lib; }
# Returns { ok = [ "arti_..." ... ]; } or throws on a failed assert.
#
# Standalone from a checkout that has a flake at ../. :
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --impure --raw --file tests/arti-isolated.nix
#
# Dest 1a (functor; pkgs from dest-parallel/1a flake):
#   flock /tmp/grok-oss-builder.lock \
#     nix --option builders '' --option max-jobs 0 --option cores 0 eval --impure --raw --file tests/arti-isolated.nix
#
# Dest copy /home/nixbuilder/surmount-server-dest-parallel/1a/.
# CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/1a never /dev/shm.
# Dest file lock /tmp/grok-oss-builder.lock. Horizon never runs cargo.
# Does not import flake.nix or tests/module-eval.nix.

let
  call =
    {
      pkgs,
      lib,
    }:
    let
      inherit (lib)
        attrNames
        concatMapStringsSep
        concatStringsSep
        filter
        flatten
        hasInfix
        hasPrefix
        optional
        optionals
        toLower
        unique
        ;

      modulePath = ../modules/arti-hidden-service.nix;
      catalogPath = ../modules/arti-service-catalog.nix;
      hardeningPath = ../modules/lib/arti-hardening.nix;
      packagePath = ../nix/packages/arti-onion-service.nix;
      patchPath = ../nix/patches/arti-require-existing-identity.patch;
      hostLogsArgsPath = ../crates/surmount-host-logs/src/args.rs;
      e2eHostPath = ../crates/surmount-e2e/src/bin/surmount_e2e_host.rs;
      optionsPath = ../modules/options.nix;

      moduleText = builtins.readFile modulePath;
      packageText = builtins.readFile packagePath;
      patchText = if builtins.pathExists patchPath then builtins.readFile patchPath else "";
      hostLogsText = builtins.readFile hostLogsArgsPath;
      e2eHostText = builtins.readFile e2eHostPath;

      catalog = import catalogPath { inherit lib; };
      hardening = import hardeningPath { inherit lib; };

      expectedFeatures = [
        "onion-service-service"
        "hs-pow-full"
        "restricted-discovery"
        "onion-service-client"
        "hsc"
        "keymgr"
      ];

      catalogNames = catalog.expectedFixedNames;

      countInfix =
        needle: hay:
        let
          parts = lib.splitString needle hay;
        in
        builtins.length parts - 1;

      firstAfter =
        needle: hay:
        let
          parts = lib.splitString needle hay;
        in
        if builtins.length parts < 2 then "" else builtins.elemAt parts 1;

      firstBefore =
        needle: hay:
        let
          parts = lib.splitString needle hay;
        in
        if hay == "" then "" else builtins.head parts;

      featuresBlock = firstBefore "];" (firstAfter "onionServiceFeatures = [" packageText);

      quotedFeatures = filter (s: s != "") (
        map (
          line:
          let
            t = lib.trim line;
          in
          if hasPrefix "\"" t && lib.hasSuffix "\"" t then lib.removeSuffix "\"" (lib.removePrefix "\"" t) else ""
        ) (lib.splitString "\n" featuresBlock)
      );

      missingFeatures = filter (f: !(builtins.elem f quotedFeatures)) expectedFeatures;

      hasRestrictedPassthru = hasInfix "surmountRestrictedDiscovery = true;" packageText;

      patchesBlock = firstBefore "];" (firstAfter "patches =" packageText);

      packageAppliesIdentityPatch =
        patchesBlock != ""
        && hasInfix "arti-require-existing-identity.patch" patchesBlock
        && !(hasInfix "#" (lib.trim patchesBlock) && !(hasInfix ".patch" patchesBlock));

      isolatedDeclared =
        hasInfix "startDaemons" moduleText
        && (
          hasInfix "isolatedPaths" moduleText
          || hasInfix "options.surmount.arti" moduleText
          || hasInfix "surmount.arti.enable" moduleText
          || hasInfix "surmount-arti-\${" moduleText
        );

      moduleHasShellHelpers =
        hasInfix "writeShellScript" moduleText
        || hasInfix "writeShellApplication" moduleText
        || hasInfix "writeShellScriptBin" moduleText;

      moduleHasGenerateIfNeeded =
        hasInfix "--generate if-needed" moduleText || hasInfix "generate if-needed" moduleText;

      asStr =
        v:
        if v == null then
          ""
        else if builtins.isString v then
          v
        else if builtins.isPath v then
          toString v
        else if builtins.isList v then
          concatStringsSep " " (map asStr v)
        else if builtins.isAttrs v then
          concatStringsSep " " (
            map asStr (attrNames v) ++ map (n: asStr (v.${n} or "")) (attrNames v)
          )
        else
          builtins.toJSON v;

      unitBlob =
        u:
        concatStringsSep " " [
          (asStr (u.serviceConfig or { }))
          (asStr (u.environment or { }))
          (asStr (u.script or ""))
          (asStr (u.preStart or ""))
          (asStr (u.execStart or ""))
        ];

      envBlob =
        u:
        let
          sc = u.serviceConfig or { };
        in
        toLower (
          concatStringsSep " " [
            (asStr (sc.Environment or ""))
            (asStr (sc.EnvironmentFile or ""))
            (asStr (u.environment or { }))
          ]
        );

      execBlob =
        u:
        toLower (
          concatStringsSep " " [
            (asStr ((u.serviceConfig or { }).ExecStart or ""))
            (asStr (u.script or ""))
            (asStr (u.preStart or ""))
          ]
        );

      dummyClient = "descriptor:x25519:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

      dummyOnion = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion";

      # Catalog NixOS import mkDefaults public site onions from option defaults
      # (apex surmount.systems). Extra fills expectedOnion only so startDaemons
      # eval can succeed. Extra does not set index; dest green proves catalog
      # filled mail-smtp.index.
      isolatedSiteOnion = lib.mapAttrs (_n: _svc: {
        identity.expectedOnion = dummyOnion;
      }) (
        catalog.sitesFromHosts (
          catalog.catalogSiteHosts {
            primaryDomain = "surmount.systems";
            servicesHostname = "services.surmount.systems";
            mailHostname = "mail.surmount.systems";
            extraMailHostnames = [ ];
            extraStaticHosts = [ ];
            excludeHosts = [ "splora.surmount.systems" ];
          }
        )
      );

      fakeArti =
        pkgs.writeText "arti-isolated-fake" ""
        // {
          pname = "arti-onion-service";
          outPath = "/nix/store/arti-isolated-fake";
          passthru = {
            surmountOnionServiceCapable = true;
            surmountHsPowFull = true;
            surmountRestrictedDiscovery = true;
            onionServiceFeatures = expectedFeatures;
          };
          surmountOnionServiceCapable = true;
          surmountHsPowFull = true;
          surmountRestrictedDiscovery = true;
        };

      fakeOnionKeys =
        pkgs.writeText "surmount-onion-keys-fake" ""
        // {
          outPath = "/nix/store/arti-isolated-onion-keys-fake";
        };

      moduleHasCatalogImport = hasInfix "imports = [ ./arti-service-catalog.nix ]" moduleText;

      evalIsolated =
        extra:
        lib.nixosSystem {
          system = "x86_64-linux";
          modules = [
            optionsPath
            # Of-record dest-eval: load the hidden-service module as a NixOS
            # module so imports = [ ./arti-service-catalog.nix ] is evaluated.
            # Do not removeAttrs ... [ "imports" ]. Dest green must prove that
            # catalog import filled mail-smtp.index (this extra does not set it).
            modulePath
            (
              { ... }:
              {
                nixpkgs.pkgs = pkgs;
                nixpkgs.overlays = [
                  (_final: _prev: {
                    arti = fakeArti;
                    artiOnionService = fakeArti;
                    surmountOnionKeys = fakeOnionKeys;
                  })
                ];
                system.stateVersion = "26.05";
                networking.hostName = "arti-isolated-eval";
                fileSystems."/" = {
                  device = "nodev";
                  fsType = "ext4";
                };
                boot.isContainer = true;
                boot.loader.grub.enable = false;
                users.groups.nixbuilder = { };
                users.users.nixbuilder = {
                  isNormalUser = true;
                  group = "nixbuilder";
                };
                surmount.enable = true;
                surmount.artiHiddenService.enable = true;
                surmount.artiHiddenService.startDaemon = false;
                surmount.artiHiddenService.package = fakeArti;
                surmount.artiHiddenService.packageIsOnionServiceCapable = true;
                surmount.arti.enable = true;
                surmount.arti.startDaemons = true;
                surmount.arti.node = "surmount-1";
                surmount.arti.package = fakeArti;
                surmount.arti.onionKeysPackage = fakeOnionKeys;
                surmount.arti.services = isolatedSiteOnion // {
                  directory = {
                    enable = true;
                    identity.expectedOnion = dummyOnion;
                  };
                  probes = {
                    enable = true;
                    authorizedClients.peer = dummyClient;
                    identity.expectedOnion = dummyOnion;
                  };
                  "management-admin" = {
                    enable = true;
                    authorizedClients.peer = dummyClient;
                    identity.expectedOnion = dummyOnion;
                  };
                  replication = {
                    enable = true;
                    authorizedClients.peer = dummyClient;
                    identity.expectedOnion = dummyOnion;
                  };
                };
              }
            )
            extra
          ];
        };

      evalAttempt =
        if !isolatedDeclared then
          {
            ok = false;
            err = "isolated per-service units missing (shared surmount-arti-hidden-service still present)";
            eval = null;
          }
        else
          let
            r = builtins.tryEval (evalIsolated { });
          in
          if !r.success then
            {
              ok = false;
              err = "nixosSystem eval of isolated Arti module failed (catalog NixOS import via imports = [ ./arti-service-catalog.nix ])";
              eval = null;
            }
          else
            {
              ok = true;
              err = "";
              eval = r.value;
            };

      e = evalAttempt.eval;

      tmpfilesBlob = if e == null then "" else asStr (e.config.systemd.tmpfiles.rules or [ ]);

      failedAssertions =
        if e == null then
          [ ]
        else
          map (a: a.message) (filter (a: !(a.assertion or true)) (e.config.assertions or [ ]));

      unitOf =
        name:
        if e == null then
          null
        else
          e.config.systemd.services.${"surmount-arti-${name}"} or null;

      userOf =
        name:
        if e == null then
          null
        else
          e.config.users.users.${"arti-${name}"} or null;

      probeIsolatedName =
        name:
        let
          u = unitOf name;
          usr = userOf name;
          paths = hardening.isolatedPaths name;
          blob = if u == null then "" else unitBlob u;
          env = if u == null then "" else envBlob u;
          sc = if u == null then { } else (u.serviceConfig or { });
          user = sc.User or (if usr == null then "" else usr.name or "");
          missing = [ ] ++ optional (u == null) "missing unit surmount-arti-${name}.service"
            ++ optional (usr == null) "missing user arti-${name}"
            ++ optional (user != "arti-${name}") "User=${user} want arti-${name}"
            ++ optional (!(hasInfix paths.stateDir blob) && !(hasInfix paths.stateDir env))
              "stateDir ${paths.stateDir} not on unit"
            ++ optional (
              !(hasInfix paths.keystoreDir blob)
              && !(hasInfix paths.keystoreDir env)
              && !(hasInfix paths.keystoreDir tmpfilesBlob)
            ) "keystore ${paths.keystoreDir} not on unit or tmpfiles"
            ++ optional (!(hasInfix paths.cacheDir blob) && !(hasInfix paths.cacheDir env))
              "cache ${paths.cacheDir} not on unit"
            ++ optional (!(hasInfix paths.homeDir blob) && !(hasInfix paths.homeDir env))
              "HOME ${paths.homeDir} not on unit";
        in
        {
          inherit name missing;
          ok = missing == [ ];
        };

      isolatedNames = [
        "directory"
        "probes"
      ];

      isolatedProbes = map probeIsolatedName isolatedNames;

      isolatedMissing = concatMapStringsSep "; " (
        p: "${p.name}: ${concatStringsSep ", " p.missing}"
      ) (filter (p: !p.ok) isolatedProbes);

      dirPaths = hardening.isolatedPaths "directory";
      probePaths = hardening.isolatedPaths "probes";

      helpersDistinct =
        dirPaths.user != probePaths.user
        && dirPaths.stateDir != probePaths.stateDir
        && dirPaths.keystoreDir != probePaths.keystoreDir
        && dirPaths.cacheDir != probePaths.cacheDir
        && dirPaths.homeDir != probePaths.homeDir;

      tomlFor =
        name:
        if e == null then
          ""
        else
          let
            etc = e.config.environment.etc or { };
            key = "surmount/arti/${name}.toml";
          in
          if etc ? ${key} then asStr (etc.${key}.text or etc.${key}.source or "") else "";

      probesToml = tomlFor "probes";
      directoryToml = tomlFor "directory";

      emptyClientsAttempt =
        if !isolatedDeclared then
          {
            ok = false;
            err = "isolated options missing; cannot prove empty authorizedClients fail eval";
          }
        else
          let
            r = builtins.tryEval (
              (evalIsolated {
                surmount.arti.services.probes.authorizedClients = lib.mkForce { };
              }).config.assertions
            );
            failed =
              if !r.success then
                [ "eval-threw" ]
              else
                filter (a: !(a.assertion or true)) r.value;
          in
          if failed == [ ] && r.success then
            {
              ok = false;
              err = "empty authorizedClients on probes must fail evaluation";
            }
          else
            {
              ok = true;
              err = "";
            };

      assertionOverrideFails =
        extra: errMsg:
        if !isolatedDeclared then
          {
            ok = false;
            err = "isolated options missing; cannot prove override fails eval";
          }
        else
          let
            r = builtins.tryEval ((evalIsolated extra).config.assertions);
            failed =
              if !r.success then
                [ "eval-threw" ]
              else
                filter (a: !(a.assertion or true)) r.value;
          in
          if failed == [ ] && r.success then
            {
              ok = false;
              err = errMsg;
            }
          else
            {
              ok = true;
              err = "";
            };

      weakenRestrictedAttempt =
        if !isolatedDeclared then
          {
            ok = false;
            err = "isolated options missing; cannot prove access=public fails eval";
          }
        else
          let
            names = [
              "probes"
              "management-admin"
              "replication"
            ];
            leaked = filter (
              n:
              let
                r = builtins.tryEval (
                  (evalIsolated {
                    surmount.arti.services.${n}.access = lib.mkForce "public";
                  }).config.assertions
                );
                failed =
                  if !r.success then
                    [ "eval-threw" ]
                  else
                    filter (a: !(a.assertion or true)) r.value;
              in
              failed == [ ] && r.success
            ) names;
          in
          if leaked != [ ] then
            {
              ok = false;
              err = "access=public override must fail evaluation for ${concatStringsSep ", " leaked}";
            }
          else
            {
              ok = true;
              err = "";
            };

      tomlFromSys =
        sys: name:
        let
          etc = sys.config.environment.etc or { };
          key = "surmount/arti/${name}.toml";
        in
        if etc ? ${key} then asStr (etc.${key}.text or etc.${key}.source or "") else "";

      dropRestrictedTomlAttempt =
        if !isolatedDeclared then
          {
            ok = false;
            err = "isolated options missing; cannot prove restricted_discovery cannot be dropped";
          }
        else
          let
            names = [
              "probes"
              "management-admin"
              "replication"
            ];
            leaked = filter (
              n:
              let
                r = builtins.tryEval (evalIsolated {
                  surmount.arti.services.${n}.access = lib.mkForce "public";
                });
              in
              if !r.success then
                false
              else
                let
                  failed = filter (a: !(a.assertion or true)) (r.value.config.assertions or [ ]);
                  tomlR = builtins.tryEval (tomlFromSys r.value n);
                  toml = if tomlR.success then toLower tomlR.value else "";
                in
                failed == [ ]
                && tomlR.success
                && !(hasInfix "restricted_discovery" toml && hasInfix "enabled = true" toml)
            ) names;
          in
          if leaked != [ ] then
            {
              ok = false;
              err = "access=public must fail eval or keep restricted_discovery.toml for ${concatStringsSep ", " leaked}";
            }
          else
            {
              ok = true;
              err = "";
            };

      mkPortListener = virtualPort: protocol: {
        inherit virtualPort protocol;
        targetPort = virtualPort;
      };

      directoryListenersOverride = extraListeners: {
        surmount.arti.services.directory.listeners = lib.mkForce (
          [ (mkPortListener 80 "http") ] ++ extraListeners
        );
      };

      forbidden443Attempt = assertionOverrideFails (directoryListenersOverride [
        (mkPortListener 443 "https")
      ]) "directory listeners including 443 must fail evaluation";

      forbidden8080Attempt = assertionOverrideFails (directoryListenersOverride [
        (mkPortListener 8080 "http")
      ]) "directory listeners including 8080 must fail evaluation";

      undeclared993Attempt = assertionOverrideFails (directoryListenersOverride [
        (mkPortListener 993 "imaps")
      ]) "directory listeners including undeclared 993 must fail evaluation";

      extraCatalogNameAttempt = assertionOverrideFails {
        surmount.arti.services.xtraonion = {
          enable = true;
          index = 50;
          identity.expectedOnion = dummyOnion;
          listeners = [ (mkPortListener 443 "https") ];
        };
      } "attrsOf name outside the catalog with 443 must fail evaluation";

      mergedVirtualPorts =
        svc: map (l: l.virtualPort) (svc.listeners or [ ]);

      mergedFixedPortsOk =
        e != null
        && lib.all (
          n:
          let
            svc = (e.config.surmount.arti.services or { }).${n} or { };
            declared = catalog.fixedServices.${n}.declaredPorts;
          in
          !(svc.enable or false) || mergedVirtualPorts svc == declared
        ) catalog.fixedNames;

      mergedNoForbiddenPorts =
        e != null
        && !(lib.any (
          n:
          let
            svc = (e.config.surmount.arti.services or { }).${n} or { };
          in
          (svc.enable or false)
          && lib.any (p: builtins.elem p catalog.neverExposePorts) (mergedVirtualPorts svc)
        ) (attrNames (e.config.surmount.arti.services or { })));

      mergedRestrictedAccessOk =
        e != null
        && lib.all (
          n:
          let
            svc = (e.config.surmount.arti.services or { }).${n} or { };
          in
          !(svc.enable or false) || (svc.access or "public") == "restricted"
        ) catalog.restrictedDiscoveryNames;

      mergedDirectoryPortsOk =
        e != null
        && mergedVirtualPorts (e.config.surmount.arti.services.directory or { }) == [ 80 ];

      mergedProbesPortsOk =
        e != null
        && mergedVirtualPorts (e.config.surmount.arti.services.probes or { }) == [ 9444 ];

      genericArtiUnitStillTheDaemon =
        e != null
        && (
          let
            old = e.config.systemd.services.surmount-arti-hidden-service or null;
          in
          old != null
          && ((old.enable or true) != false)
          && ((old.wantedBy or [ ]) != [ ])
        );

      isolatedExecs = map (
        name:
        let
          u = unitOf name;
        in
        if u == null then "" else execBlob u
      ) isolatedNames;

      isolatedEnvs = map (
        name:
        let
          u = unitOf name;
        in
        if u == null then "" else envBlob u
      ) isolatedNames;

      isolatedHasShell =
        lib.any (
          b:
          hasInfix "writeshellscript" b
          || hasInfix "/bin/sh" b
          || hasInfix "bash -c" b
          || hasInfix "surmount-arti-publish" b
          || hasInfix "surmount-arti-status" b
        ) isolatedExecs;

      isolatedHasIdentityEnv = lib.all (
        b: hasInfix "surmount_arti_require_existing_identity=1" b
      ) isolatedEnvs;

      isolatedHasGenerate = lib.any (
        b: hasInfix "generate if-needed" b || hasInfix "--generate" b
      ) isolatedExecs;

      hostLogsStillGeneric =
        hasInfix "surmount-arti-hidden-service" hostLogsText
        && !(hasInfix "surmount-arti-directory" hostLogsText);

      hostLogsHasCatalogUnits = lib.all (
        n: hasInfix "surmount-arti-${n}" hostLogsText
      ) catalogNames;

      e2eStillGeneric =
        hasInfix "surmount-arti-hidden-service" e2eHostText
        && !(hasInfix "surmount-arti-directory" e2eHostText);

      e2eHasCatalogUnits = lib.all (n: hasInfix "surmount-arti-${n}" e2eHostText) catalogNames;

      patchExists = builtins.pathExists patchPath;

      patchHasRequireExisting =
        hasInfix "require_existing_hsid" patchText
        || hasInfix "SURMOUNT_ARTI_REQUIRE_EXISTING_IDENTITY" patchText;

      catalogPortsOk = catalog.arti_catalog_exposes_only_declared_ports or false;

      catalogRestrictedOk = catalog.arti_private_services_require_restricted_discovery or false;

      catalogNoForbidden = !(lib.any (
        n:
        let
          svc = catalog.fixedServices.${n};
        in
        lib.any (p: builtins.elem p catalog.neverExposePorts) (svc.declaredPorts or [ ])
      ) catalog.fixedNames);

      # Extra does not set mail-smtp or directory.index. Those values exist only
      # when the hidden-service module's imports = [ ./arti-service-catalog.nix ]
      # ran as a NixOS module.
      catalogNixosImportLanded =
        e != null
        && ((e.config.surmount.arti.services or { }) ? "mail-smtp")
        && ((e.config.surmount.arti.services."mail-smtp".index or 0)
          == catalog.fixedServices."mail-smtp".index)
        && ((e.config.surmount.arti.services.directory.index or 0)
          == catalog.fixedServices.directory.index);

      rows = [
        {
          name = "arti_each_service_has_distinct_daemon_user_and_paths";
          ok =
            helpersDistinct
            && isolatedDeclared
            && moduleHasCatalogImport
            && evalAttempt.ok
            && failedAssertions == [ ]
            && catalogNixosImportLanded
            && isolatedMissing == ""
            && !genericArtiUnitStillTheDaemon
            && hostLogsHasCatalogUnits
            && !hostLogsStillGeneric
            && e2eHasCatalogUnits
            && !e2eStillGeneric;
          err =
            if !helpersDistinct then
              "hardening.isolatedPaths directory and probes share a user or path"
            else if !isolatedDeclared then
              "isolated per-service units missing (shared surmount-arti-hidden-service still present)"
            else if !moduleHasCatalogImport then
              "modules/arti-hidden-service.nix must keep imports = [ ./arti-service-catalog.nix ]"
            else if !evalAttempt.ok then
              evalAttempt.err
            else if failedAssertions != [ ] then
              "assertions: ${concatStringsSep "; " failedAssertions}"
            else if !catalogNixosImportLanded then
              "nixosSystem dest-eval did not land catalog mkDefault mail-smtp.index (imports was hidden or catalog did not fill services)"
            else if isolatedMissing != "" then
              isolatedMissing
            else if genericArtiUnitStillTheDaemon then
              "shared surmount-arti-hidden-service still wantedBy when surmount.arti.enable is true"
            else if hostLogsStillGeneric || !hostLogsHasCatalogUnits then
              "host-logs must name surmount-arti-<name> catalog units, not surmount-arti-hidden-service"
            else if e2eStillGeneric || !e2eHasCatalogUnits then
              "e2e-host must name surmount-arti-<name> catalog units, not surmount-arti-hidden-service"
            else
              "distinct per-service user and paths contract failed";
        }
        {
          name = "arti_catalog_exposes_only_declared_ports";
          ok =
            catalogPortsOk
            && catalogNoForbidden
            && catalog.containsNoShellHelpers or false
            && mergedFixedPortsOk
            && mergedNoForbiddenPorts
            && mergedDirectoryPortsOk
            && mergedProbesPortsOk;
          err =
            if !catalogPortsOk then
              "catalog helper arti_catalog_exposes_only_declared_ports is false"
            else if !catalogNoForbidden then
              "catalog declaredPorts includes a never-expose port"
            else if !(catalog.containsNoShellHelpers or false) then
              "catalog contains shell helpers"
            else if !mergedFixedPortsOk then
              "merged enabled catalog listeners must equal catalog.fixedServices declaredPorts"
            else if !mergedNoForbiddenPorts then
              "merged enabled listeners include a never-expose port"
            else if !mergedDirectoryPortsOk then
              "merged directory listeners must be [ 80 ]"
            else if !mergedProbesPortsOk then
              "merged probes listeners must be [ 9444 ]"
            else
              "catalog contains shell helpers";
        }
        {
          name = "arti_private_services_require_restricted_discovery";
          ok =
            catalogRestrictedOk
            && emptyClientsAttempt.ok
            && weakenRestrictedAttempt.ok
            && mergedRestrictedAccessOk
            && (
              !isolatedDeclared
              || (
                hasInfix "restricted_discovery" (toLower probesToml)
                && hasInfix "enabled = true" (toLower probesToml)
                && !(hasInfix "restricted_discovery" (toLower directoryToml))
              )
            );
          err =
            if !catalogRestrictedOk then
              "catalog helper arti_private_services_require_restricted_discovery is false"
            else if !emptyClientsAttempt.ok then
              emptyClientsAttempt.err
            else if !weakenRestrictedAttempt.ok then
              weakenRestrictedAttempt.err
            else if !mergedRestrictedAccessOk then
              "merged probes, management-admin, and replication must keep access = restricted"
            else if isolatedDeclared && !(hasInfix "restricted_discovery" (toLower probesToml)) then
              "probes toml must render restricted_discovery.enabled = true"
            else if isolatedDeclared && hasInfix "restricted_discovery" (toLower directoryToml) then
              "directory (public) toml must not enable restricted_discovery"
            else
              "restricted-discovery contract failed";
        }
        {
          name = "arti_package_enables_restricted_discovery";
          ok =
            missingFeatures == [ ]
            && hasRestrictedPassthru
            && (countInfix "restricted-discovery" featuresBlock) >= 1;
          err =
            if missingFeatures != [ ] then
              "onionServiceFeatures missing ${concatStringsSep ", " missingFeatures}"
            else if !hasRestrictedPassthru then
              "passthru.surmountRestrictedDiscovery = true; is missing from nix/packages/arti-onion-service.nix"
            else
              "restricted-discovery is not in the onionServiceFeatures list";
        }
        {
          name = "arti_module_contains_no_shell_helpers";
          ok =
            isolatedDeclared
            && evalAttempt.ok
            && !isolatedHasShell
            && !(
              moduleHasShellHelpers
              && !hasInfix "mkIf (!cfg.arti.enable" moduleText
              && !hasInfix "mkIf (!config.surmount.arti.enable" moduleText
              && !hasInfix "mkIf (!(config.surmount.arti.enable or false)" moduleText
            );
          err =
            if !isolatedDeclared then
              "isolated units missing; modules/arti-hidden-service.nix still uses writeShellScript helpers"
            else if !evalAttempt.ok then
              evalAttempt.err
            else if isolatedHasShell then
              "isolated ExecStart still invokes a shell helper"
            else if moduleHasShellHelpers then
              "modules/arti-hidden-service.nix still contains writeShellScript (must be gone when isolated daemons are enabled)"
            else
              "generated Arti units must invoke only Rust tools and Arti";
        }
        {
          name = "arti_launch_never_regenerates_missing_identity";
          ok =
            patchExists
            && patchHasRequireExisting
            && packageAppliesIdentityPatch
            && isolatedDeclared
            && evalAttempt.ok
            && isolatedHasIdentityEnv
            && !isolatedHasGenerate
            && !moduleHasGenerateIfNeeded;
          err =
            if !patchExists then
              "nix/patches/arti-require-existing-identity.patch is missing"
            else if !patchHasRequireExisting then
              "identity patch does not require existing HS identity"
            else if !packageAppliesIdentityPatch then
              "nix/packages/arti-onion-service.nix does not apply arti-require-existing-identity.patch"
            else if !isolatedDeclared then
              "isolated units missing; SURMOUNT_ARTI_REQUIRE_EXISTING_IDENTITY=1 is not on per-service daemons"
            else if !evalAttempt.ok then
              evalAttempt.err
            else if !isolatedHasIdentityEnv then
              "isolated units must set SURMOUNT_ARTI_REQUIRE_EXISTING_IDENTITY=1"
            else if isolatedHasGenerate || moduleHasGenerateIfNeeded then
              "launch must not pass --generate if-needed"
            else
              "missing identity must fail launch";
        }
        {
          name = "arti_override_cannot_weaken_restricted_discovery";
          ok = weakenRestrictedAttempt.ok && mergedRestrictedAccessOk;
          err =
            if !weakenRestrictedAttempt.ok then
              weakenRestrictedAttempt.err
            else if !mergedRestrictedAccessOk then
              "default eval must keep probes, management-admin, and replication access = restricted"
            else
              "restricted-discovery access override contract failed";
        }
        {
          name = "arti_override_cannot_drop_restricted_discovery_toml";
          ok =
            dropRestrictedTomlAttempt.ok
            && (
              !isolatedDeclared
              || (
                hasInfix "restricted_discovery" (toLower probesToml)
                && hasInfix "enabled = true" (toLower probesToml)
                && !(hasInfix "restricted_discovery" (toLower directoryToml))
              )
            );
          err =
            if !dropRestrictedTomlAttempt.ok then
              dropRestrictedTomlAttempt.err
            else if isolatedDeclared && !(hasInfix "restricted_discovery" (toLower probesToml)) then
              "default probes toml must render restricted_discovery.enabled = true"
            else if isolatedDeclared && hasInfix "restricted_discovery" (toLower directoryToml) then
              "directory (public) toml must not enable restricted_discovery"
            else
              "restricted_discovery toml override contract failed";
        }
        {
          name = "arti_override_cannot_open_undeclared_or_forbidden_ports";
          ok =
            forbidden443Attempt.ok
            && forbidden8080Attempt.ok
            && undeclared993Attempt.ok
            && extraCatalogNameAttempt.ok
            && mergedDirectoryPortsOk
            && mergedProbesPortsOk
            && mergedNoForbiddenPorts;
          err =
            if !forbidden443Attempt.ok then
              forbidden443Attempt.err
            else if !forbidden8080Attempt.ok then
              forbidden8080Attempt.err
            else if !undeclared993Attempt.ok then
              undeclared993Attempt.err
            else if !extraCatalogNameAttempt.ok then
              extraCatalogNameAttempt.err
            else if !mergedDirectoryPortsOk then
              "merged default directory listeners must be [ 80 ]"
            else if !mergedProbesPortsOk then
              "merged default probes listeners must be [ 9444 ]"
            else if !mergedNoForbiddenPorts then
              "merged default listeners include a never-expose port"
            else
              "undeclared or forbidden port override contract failed";
        }
      ];

      failed = filter (r: !r.ok) rows;
      results = map (r: r.name) rows;
    in
    if failed != [ ] then
      throw (concatMapStringsSep "\n" (r: "${r.name}: ${r.err}") failed)
    else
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
      flake = builtins.getFlake (toString ./..);
      system = "x86_64-linux";
      pkgs = flake.inputs.nixpkgs.legacyPackages.${system};
      inherit (flake.inputs.nixpkgs) lib;
    in
    builtins.concatStringsSep "\n" (call { inherit pkgs lib; }).ok;
}
