# Eval-only contracts for modules/ha-service-backends.nix + modules/web.nix.
# Named dest dest-eval tokens (L2-2E, spec section 5.1 / 7 / 9):
#   backends_blue_green_units_exist
#   backends_inactive_slot_receives_no_ingress
#   web_legacy_unit_disabled_when_ha_enabled
#   backends_ha_enable_without_packages_fails_eval
#   backends_host_surmount_1_eval
#   backends_host_surmount_2_eval
#
# Pattern copied from tests/carbonado-module.nix (functor + __toString
# standalone --file dest-eval). Does not import flake.nix or
# tests/module-eval.nix. Does not import heartwood, git-bolt, bus-relay,
# splora-indexer, stalwart, or management-ui modules.
#
# Call from flake (L2-REG dest-eval-contracts):
#   import ./tests/ha-service-backends.nix { inherit pkgs lib; }
# Returns { ok = [ "backends_..." ... ]; } or throws on a failed assert.
#
# Standalone from a checkout that has a flake at ../. :
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --file tests/ha-service-backends.nix
#
# Spec quotes:
#   "Each service has units surmount-<service>-blue.service and
#    surmount-<service>-green.service."
#   Catalog management-admin index 12: blue 127.31.12.1, green 127.32.12.1.
#   HTTP virtualPort 80 -> destination 10000+virtualPort = 10080.
#   "The stable surmount-ingress-router.service owns public clearnet ports
#    80 and 443"
#   "Run protocol readiness checks against the inactive slot without
#    sending it public writes."
#   "When surmount.ha.enable is true, each existing service module disables
#    or rebinds its own legacy unit: ... L2-2E in ... modules/web.nix"
#   "L2-2E creates the replacement slot units in modules/ha-service-backends.nix."
# Legacy web unit is systemd.services.nginx (modules/web.nix services.nginx.enable).
# Listener mechanism is process bind (SURMOUNT_LISTEN). systemd.sockets must
# not ListenStream the slot address. HA enable without slot packages fails eval.

let
  call =
    {
      pkgs,
      lib,
    }:
    let
      webPath = ../modules/web.nix;
      ingressPath = ../modules/ha-ingress.nix;

      # Catalog name (spec 4.1 / 5.1). Not a fixture nickname.
      serviceName = "management-admin";
      serviceIndex = 12;
      blueUnit = "surmount-${serviceName}-blue";
      greenUnit = "surmount-${serviceName}-green";
      blueLoopback = "127.31.${toString serviceIndex}.1";
      greenLoopback = "127.32.${toString serviceIndex}.1";
      # Spec 4.1 port map reused by 5.1: virtualPort 80 -> 10080.
      slotHttpPort = 10080;
      blueBind = "${blueLoopback}:${toString slotHttpPort}";
      greenBind = "${greenLoopback}:${toString slotHttpPort}";
      # Default active is blue; green is the inactive candidate.
      inactiveLoopback = greenLoopback;
      inactiveBind = greenBind;
      inactiveUnit = greenUnit;

      catalogSlotNames = [
        "mail-smtp"
        "mail-client"
        "mail-jmap"
        "splora-mainnet"
        "splora-testnet3"
        "splora-testnet4"
        "splora-mutinynet"
        "splora-liquid"
        "management-admin"
      ];

      dummySlot = pkgs.writeShellScriptBin "surmount-ha-slot" ''
        exec true
      '';
      dummyIngress = pkgs.writeShellScriptBin "surmount-ingress-router" ''
        exit 0
      '';

      slotPackageAttrs = lib.genAttrs catalogSlotNames (_: {
        bluePackage = dummySlot;
        greenPackage = dummySlot;
      });

      asList =
        v:
        if v == null then
          [ ]
        else if builtins.isList v then
          v
        else
          [ v ];

      flattenStrings =
        v:
        lib.concatMapStringsSep " " (
          x:
          if x == null then
            ""
          else if builtins.isString x then
            x
          else if builtins.isList x then
            flattenStrings x
          else
            toString x
        ) (asList v);

      asStr =
        v:
        if v == null then
          ""
        else if builtins.isString v then
          v
        else
          flattenStrings v;

      unitBlob =
        u:
        let
          sc = u.serviceConfig or { };
        in
        lib.concatStringsSep " " [
          (flattenStrings (sc.ExecStart or null))
          (flattenStrings (sc.ExecStartPre or null))
          (flattenStrings (sc.Environment or [ ]))
          (flattenStrings (sc.EnvironmentFile or [ ]))
          (flattenStrings (sc.ListenStream or null))
          (flattenStrings (sc.BindPaths or [ ]))
          (flattenStrings (sc.BindReadOnlyPaths or [ ]))
        ];

      socketBlob =
        s:
        let
          sc = s.socketConfig or { };
        in
        flattenStrings (sc.ListenStream or null);

      envOf =
        u: flattenStrings ((u.serviceConfig or { }).Environment or [ ]);

      execOf =
        u: flattenStrings ((u.serviceConfig or { }).ExecStart or null);

      nginxProxyText =
        e:
        let
          vhosts = e.config.services.nginx.virtualHosts or { };
        in
        lib.concatStringsSep "\n" (
          lib.mapAttrsToList (
            _n: v:
            lib.concatStringsSep "\n" (
              lib.mapAttrsToList (
                _ln: loc:
                (asStr (loc.proxyPass or null))
                + " "
                + (asStr (loc.extraConfig or null))
                + " "
                + (asStr (loc.return or null))
              ) (v.locations or { })
            )
          ) vhosts
        );

      allUnitBlobs =
        e:
        lib.concatStringsSep "\n" (
          lib.mapAttrsToList (n: u: n + " " + unitBlob u) (e.config.systemd.services or { })
        );

      allSocketBlobs =
        e:
        lib.concatStringsSep "\n" (
          lib.mapAttrsToList (n: s: n + " " + socketBlob s) (e.config.systemd.sockets or { })
        );

      publicListenHaystack = e: (allUnitBlobs e) + "\n" + (allSocketBlobs e) + "\n" + (nginxProxyText e);

      isPublicListener =
        blob:
        lib.hasInfix "0.0.0.0" blob
        || lib.hasInfix "[::]" blob
        || lib.hasInfix "[::0]" blob
        || lib.hasInfix "*:80" blob
        || lib.hasInfix "*:443" blob;

      inactiveHasPublicListen =
        e:
        let
          u = e.config.systemd.services.${inactiveUnit} or { };
          s = e.config.systemd.sockets.${inactiveUnit} or { };
          blob = (unitBlob u) + " " + (socketBlob s);
        in
        isPublicListener blob
        || lib.hasInfix ":80 " blob
        || lib.hasInfix ":443" blob && !lib.hasInfix inactiveLoopback blob;

      inactiveInIngress =
        e:
        let
          proxy = nginxProxyText e;
          nginxBlob = unitBlob (e.config.systemd.services.nginx or { });
        in
        lib.hasInfix inactiveLoopback proxy
        || lib.hasInfix inactiveBind proxy
        || lib.hasInfix inactiveLoopback nginxBlob;

      nginxLegacyEnabled =
        e:
        (e.config.services.nginx.enable or false)
        || ((e.config.systemd.services.nginx.enable or false) == true);

      slotSocketNames =
        e:
        lib.filter (
          n:
          lib.hasPrefix "surmount-" n
          && (lib.hasSuffix "-blue" n || lib.hasSuffix "-green" n)
        ) (lib.attrNames (e.config.systemd.sockets or { }));

      execLooksLikeCoreutilsTrue =
        exec:
        lib.hasInfix "/bin/true" exec
        || lib.hasInfix "coreutils" exec
        || (
          lib.hasInfix "true" exec && !lib.hasInfix "surmount-ha-slot" exec
        );

      baseSystem =
        {
          hostName,
          node,
          withSlotPackages,
        }:
        {
          system.stateVersion = "26.05";
          networking.hostName = hostName;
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
          surmount.web.enable = true;
          surmount.ha =
            {
              enable = true;
              node = node;
              package = dummyIngress;
            }
            // lib.optionalAttrs withSlotPackages { services = slotPackageAttrs; };
        };

      evalHaFor =
        {
          hostName,
          node,
          withSlotPackages,
          withWeb,
        }:
        lib.nixosSystem {
          system = "x86_64-linux";
          modules = [
            ../modules/options.nix
            ingressPath
          ]
          ++ lib.optional withWeb webPath
          ++ [
            (
              { ... }:
              baseSystem {
                inherit hostName node withSlotPackages;
              }
            )
          ];
        };

      evalHa = evalHaFor {
        hostName = "surmount-1";
        node = "surmount-1";
        withSlotPackages = true;
        withWeb = true;
      };

      evalHost2 = evalHaFor {
        hostName = "surmount-2";
        node = "surmount-2";
        withSlotPackages = true;
        withWeb = true;
      };

      evalNullPkgs = evalHaFor {
        hostName = "surmount-1";
        node = "surmount-1";
        withSlotPackages = false;
        withWeb = false;
      };

      e = evalHa;
      units = e.config.systemd.services;
      blue = units.${blueUnit} or null;
      green = units.${greenUnit} or null;
      blueEnv = if blue == null then "" else envOf blue;
      greenEnv = if green == null then "" else envOf green;
      blueExec = if blue == null then "" else execOf blue;
      greenExec = if green == null then "" else execOf green;
      blueSock = e.config.systemd.sockets.${blueUnit} or null;
      greenSock = e.config.systemd.sockets.${greenUnit} or null;

      backends_blue_green_units_exist =
        if !(units ? "${blueUnit}") then
          throw "backends_blue_green_units_exist: systemd.services.${blueUnit} must exist when surmount.ha.enable is true (spec: surmount-<service>-blue.service)"
        else if !(units ? "${greenUnit}") then
          throw "backends_blue_green_units_exist: systemd.services.${greenUnit} must exist when surmount.ha.enable is true (spec: surmount-<service>-green.service)"
        else if !(lib.hasInfix "SURMOUNT_LISTEN=${blueBind}" blueEnv) then
          throw "backends_blue_green_units_exist: ${blueUnit} process Environment must set SURMOUNT_LISTEN=${blueBind} (not systemd.sockets)"
        else if !(lib.hasInfix "SURMOUNT_LISTEN=${greenBind}" greenEnv) then
          throw "backends_blue_green_units_exist: ${greenUnit} process Environment must set SURMOUNT_LISTEN=${greenBind} (not systemd.sockets)"
        else if !(lib.hasInfix (toString slotHttpPort) blueEnv) then
          throw "backends_blue_green_units_exist: ${blueUnit} must use destination port ${toString slotHttpPort} (spec 4.1/5.1: 10000+virtualPort for HTTP 80)"
        else if !(lib.hasInfix (toString slotHttpPort) greenEnv) then
          throw "backends_blue_green_units_exist: ${greenUnit} must use destination port ${toString slotHttpPort} (spec 4.1/5.1: 10000+virtualPort for HTTP 80)"
        else if execLooksLikeCoreutilsTrue blueExec then
          throw "backends_blue_green_units_exist: ${blueUnit} ExecStart must not be coreutils true (${blueExec})"
        else if execLooksLikeCoreutilsTrue greenExec then
          throw "backends_blue_green_units_exist: ${greenUnit} ExecStart must not be coreutils true (${greenExec})"
        else if !(lib.hasInfix "surmount-ha-slot" blueExec) then
          throw "backends_blue_green_units_exist: ${blueUnit} ExecStart must be the dummy slot package bin"
        else if blueSock != null && lib.hasInfix blueBind (socketBlob blueSock) then
          throw "backends_blue_green_units_exist: systemd.sockets.${blueUnit} must not ListenStream ${blueBind} (process bind only)"
        else if greenSock != null && lib.hasInfix greenBind (socketBlob greenSock) then
          throw "backends_blue_green_units_exist: systemd.sockets.${greenUnit} must not ListenStream ${greenBind} (process bind only)"
        else if (e.config.systemd.sockets or { }) ? ${blueUnit} then
          throw "backends_blue_green_units_exist: systemd.sockets.${blueUnit} must not exist (process bind only)"
        else if (e.config.systemd.sockets or { }) ? ${greenUnit} then
          throw "backends_blue_green_units_exist: systemd.sockets.${greenUnit} must not exist (process bind only)"
        else if slotSocketNames e != [ ] then
          throw "backends_blue_green_units_exist: systemd.sockets must not have slot units ${lib.concatStringsSep "," (slotSocketNames e)}"
        else
          "backends_blue_green_units_exist";

      backends_inactive_slot_receives_no_ingress =
        let
          inactiveEnv = greenEnv;
          inactiveSock = e.config.systemd.sockets.${inactiveUnit} or null;
          hasProcessListen = lib.hasInfix "SURMOUNT_LISTEN=${inactiveBind}" inactiveEnv;
          hasSocketListen =
            inactiveSock != null && lib.hasInfix inactiveBind (socketBlob inactiveSock);
        in
        if !(units ? "${inactiveUnit}") then
          throw "backends_inactive_slot_receives_no_ingress: inactive unit ${inactiveUnit} must exist so it can be probed without public writes"
        else if !hasProcessListen then
          throw "backends_inactive_slot_receives_no_ingress: inactive ${inactiveUnit} process must set SURMOUNT_LISTEN=${inactiveBind} for readiness without public writes"
        else if hasProcessListen && hasSocketListen then
          throw "backends_inactive_slot_receives_no_ingress: inactive ${inactiveUnit} must not have both systemd.socket ListenStream and SURMOUNT_LISTEN on ${inactiveBind}"
        else if inactiveHasPublicListen e then
          throw "backends_inactive_slot_receives_no_ingress: ${inactiveUnit} must not ListenStream on public 0.0.0.0/[::]/:80/:443 (ingress-router owns 80/443)"
        else if lib.hasInfix inactiveLoopback (nginxProxyText e) then
          throw "backends_inactive_slot_receives_no_ingress: nginx proxyPass must not bind inactive ${inactiveLoopback}"
        else if lib.hasInfix inactiveBind (nginxProxyText e) then
          throw "backends_inactive_slot_receives_no_ingress: nginx proxyPass must not bind inactive ${inactiveBind}"
        else if
          inactiveInIngress e
          && lib.hasInfix inactiveLoopback (unitBlob (e.config.systemd.services.nginx or { }))
        then
          throw "backends_inactive_slot_receives_no_ingress: nginx unit must not proxy to inactive ${inactiveLoopback}"
        else if
          lib.hasInfix "INGRESS_ACCEPTED" (lib.toUpper inactiveEnv)
          && !(lib.hasInfix "INGRESS_ACCEPTED=0" (lib.toUpper inactiveEnv))
          && !(lib.hasInfix "INGRESS_ACCEPTED=false" (lib.toLower inactiveEnv))
        then
          throw "backends_inactive_slot_receives_no_ingress: inactive ${inactiveUnit} must not carry an ingress accepted-path"
        else
          "backends_inactive_slot_receives_no_ingress";

      web_legacy_unit_disabled_when_ha_enabled =
        if nginxLegacyEnabled e then
          throw "web_legacy_unit_disabled_when_ha_enabled: systemd.services.nginx / services.nginx.enable must be false when surmount.ha.enable is true (modules/web.nix rebinds the legacy nginx unit)"
        else
          "web_legacy_unit_disabled_when_ha_enabled";

      backends_ha_enable_without_packages_fails_eval =
        let
          assertionsTried = builtins.tryEval evalNullPkgs.config.assertions;
          failed =
            if !assertionsTried.success then
              [ ]
            else
              builtins.filter (a: !(a.assertion or true)) assertionsTried.value;
          msgs = lib.concatMapStringsSep "\n" (a: a.message or "") failed;
          packageFailed = builtins.filter (
            a:
            let
              m = a.message or "";
            in
            lib.hasInfix "bluePackage" m
            || lib.hasInfix "greenPackage" m
            || lib.hasInfix "slot packages" m
            || lib.hasInfix "coreutils true" m
          ) failed;
          forced = builtins.tryEval (
            if packageFailed == [ ] then
              true
            else
              throw msgs
          );
        in
        if !assertionsTried.success then
          throw "backends_ha_enable_without_packages_fails_eval: null-package eval did not produce config.assertions"
        else if packageFailed == [ ] then
          throw "backends_ha_enable_without_packages_fails_eval: expected backends package assertion when ha.enable is true and slot packages are null"
        else if forced.success then
          throw "backends_ha_enable_without_packages_fails_eval: tryEval must fail when HA enable lacks slot packages"
        else if !(lib.hasInfix "bluePackage" msgs || lib.hasInfix "greenPackage" msgs) then
          throw "backends_ha_enable_without_packages_fails_eval: error must mention bluePackage or greenPackage (${msgs})"
        else if !(lib.hasInfix "mail-smtp" msgs || lib.hasInfix "management-admin" msgs) then
          throw "backends_ha_enable_without_packages_fails_eval: error must name a catalog service key (${msgs})"
        else
          "backends_ha_enable_without_packages_fails_eval";

      hostProcessBindOk =
        hostE: token: hostName: node:
        let
          hu = hostE.config.systemd.services;
          hBlue = hu.${blueUnit} or null;
          hGreen = hu.${greenUnit} or null;
          hBlueEnv = if hBlue == null then "" else envOf hBlue;
          hGreenEnv = if hGreen == null then "" else envOf hGreen;
          hBlueExec = if hBlue == null then "" else execOf hBlue;
          mailSmtp = hu."surmount-mail-smtp-blue" or null;
          mailEnv = if mailSmtp == null then "" else envOf mailSmtp;
          splora = hu."surmount-splora-mainnet-blue" or null;
          sploraEnv = if splora == null then "" else envOf splora;
          mailBind = "127.31.1.1:10025";
          sploraListen = "/run/surmount-slots/splora-mainnet-blue.sock";
        in
        if hostE.config.networking.hostName != hostName then
          throw "${token}: networking.hostName must be ${hostName}"
        else if hostE.config.surmount.ha.node != node then
          throw "${token}: surmount.ha.node must be ${node}"
        else if !(hu ? "${blueUnit}") || !(hu ? "${greenUnit}") then
          throw "${token}: slot units must exist"
        else if !(lib.hasInfix "SURMOUNT_LISTEN=${blueBind}" hBlueEnv) then
          throw "${token}: process SURMOUNT_LISTEN=${blueBind} missing"
        else if !(lib.hasInfix "SURMOUNT_LISTEN=${greenBind}" hGreenEnv) then
          throw "${token}: process SURMOUNT_LISTEN=${greenBind} missing"
        else if execLooksLikeCoreutilsTrue hBlueExec then
          throw "${token}: ExecStart must not be coreutils true"
        else if slotSocketNames hostE != [ ] then
          throw "${token}: systemd.sockets must not have slot units"
        else if mailSmtp == null then
          throw "${token}: surmount-mail-smtp-blue must exist"
        else if !(lib.hasInfix "SURMOUNT_LISTEN=${mailBind}" mailEnv) then
          throw "${token}: mail-smtp process must set SURMOUNT_LISTEN=${mailBind}"
        else if splora == null then
          throw "${token}: surmount-splora-mainnet-blue must exist"
        else if !(lib.hasInfix "SURMOUNT_LISTEN=${sploraListen}" sploraEnv) then
          throw "${token}: splora-mainnet process must set SURMOUNT_LISTEN to the unix path"
        else if !(lib.hasInfix "SURMOUNT_LISTEN_MODE=http" hBlueEnv) then
          throw "${token}: management-admin must keep SURMOUNT_LISTEN_MODE=http"
        else if !(lib.hasInfix "SURMOUNT_LOCAL_CLEARTEXT_LISTEN=${blueBind}" hBlueEnv) then
          throw "${token}: management-admin must keep SURMOUNT_LOCAL_CLEARTEXT_LISTEN"
        else
          token;

      backends_host_surmount_1_eval = hostProcessBindOk e "backends_host_surmount_1_eval" "surmount-1" "surmount-1";

      backends_host_surmount_2_eval =
        hostProcessBindOk evalHost2 "backends_host_surmount_2_eval" "surmount-2" "surmount-2";

      results = [
        backends_blue_green_units_exist
        backends_inactive_slot_receives_no_ingress
        web_legacy_unit_disabled_when_ha_enabled
        backends_ha_enable_without_packages_fails_eval
        backends_host_surmount_1_eval
        backends_host_surmount_2_eval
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
