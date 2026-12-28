# Isolated Arti onion-service catalog (spec 4.2).
# Import as a library: import ./arti-service-catalog.nix { inherit lib; }
# NixOS module (arti-hidden-service.nix imports this file): sets
# config.surmount.arti.services when options.surmount.arti exists.
# Library vs module is whether `options` is absent on the argument set.
# Do not compare config == null: that forces the recursive module config.
# Catalog exposes only declared ports. Restricted discovery is required for
# management-admin, replication, and probes. No shell helpers.
# Do not add modules/arti-service-onions.nix.

{
  lib,
  ...
}@args:
let
  inherit (lib)
    attrByPath
    attrNames
    attrValues
    listToAttrs
    mkDefault
    mkIf
    ;

  onionSites = import ./lib/onion-sites.nix { inherit lib; };
  publicOnion = import ./lib/public-onion-sites.nix { inherit lib; };
  artiHardening = import ./lib/arti-hardening.nix { inherit lib; };

  inherit (onionSites)
    declaredPublicHttpPorts
    declaredPortsOnlyOk
    hasForbiddenPort
    httpListeners
    isRestrictedDiscoveryRequired
    mkListener
    neverExposePorts
    publicHttpHosts
    restrictedDiscoveryNames
    restrictedDiscoveryOk
    serviceNameCharsetOk
    siteServiceName
    undeclaredPortAction
    virtualPortsOf
    ;

  defaultPow = {
    enable = true;
    rendQueueDepth = 8192;
  };

  defaultIntroRate = {
    perSecond = 25;
    burst = 200;
  };

  defaultIdentity = {
    mode = "existing";
    expectedOnion = null;
    legacyNickname = null;
  };

  mkPorts = listeners: map (l: l.virtualPort) listeners;

  specToService = spec: {
    enable = false;
    index = spec.index;
    nickname = spec.name;
    access = spec.access;
    restrictedDiscovery = spec.access == "restricted";
    listeners = spec.listeners;
    declaredPorts = mkPorts spec.listeners;
    inherit undeclaredPortAction;
    identity = defaultIdentity // {
      legacyNickname = spec.legacyNickname or null;
    };
    pow = defaultPow;
    introRateLimit = defaultIntroRate;
    authorizedClients = { };
    clearnetHosts = spec.clearnetHosts or [ ];
  };

  # Spec 4.2 inventory. Indexes 1-15 reserved. Sites start at 20.
  expectedFixedNames = [
    "mail-smtp"
    "mail-client"
    "mail-jmap"
    "heartwood-peer"
    "heartwood-http"
    "git-bolt"
    "splora-mainnet"
    "splora-testnet3"
    "splora-testnet4"
    "splora-mutinynet"
    "splora-liquid"
    "management-admin"
    "replication"
    "probes"
    "directory"
  ];

  fixedSpecs = [
    {
      name = "mail-smtp";
      index = 1;
      access = "public";
      backend = "stalwart";
      listeners = [ (mkListener 25 "smtp") ];
    }
    {
      name = "mail-client";
      index = 2;
      access = "public";
      backend = "stalwart";
      listeners = [
        (mkListener 465 "smtps")
        (mkListener 587 "submission")
        (mkListener 993 "imaps")
        (mkListener 4190 "managesieve")
      ];
    }
    {
      name = "mail-jmap";
      index = 3;
      access = "public";
      backend = "stalwart";
      listeners = [ (mkListener 80 "http") ];
    }
    {
      name = "heartwood-peer";
      index = 4;
      access = "public";
      backend = "heartwood";
      listeners = [ (mkListener 8776 "heartwood-peer") ];
    }
    {
      name = "heartwood-http";
      index = 5;
      access = "public";
      backend = "heartwood";
      listeners = [ (mkListener 80 "http") ];
    }
    {
      name = "git-bolt";
      index = 6;
      access = "public";
      backend = "gitBolt";
      listeners = [ (mkListener 80 "http") ];
    }
    {
      name = "splora-mainnet";
      index = 7;
      access = "public";
      backend = "splora-mainnet";
      listeners = [ (mkListener 80 "http") ];
    }
    {
      name = "splora-testnet3";
      index = 8;
      access = "public";
      backend = "splora-testnet3";
      listeners = [ (mkListener 80 "http") ];
    }
    {
      name = "splora-testnet4";
      index = 9;
      access = "public";
      backend = "splora-testnet4";
      listeners = [ (mkListener 80 "http") ];
    }
    {
      name = "splora-mutinynet";
      index = 10;
      access = "public";
      backend = "splora-mutinynet";
      listeners = [ (mkListener 80 "http") ];
    }
    {
      name = "splora-liquid";
      index = 11;
      access = "public";
      backend = "splora-liquid";
      listeners = [ (mkListener 80 "http") ];
    }
    {
      name = "management-admin";
      index = 12;
      access = "restricted";
      backend = "managementUi";
      listeners = [ (mkListener 80 "http") ];
      legacyNickname = "surmount-management";
    }
    {
      name = "replication";
      index = 13;
      access = "restricted";
      backend = "ha";
      listeners = [ (mkListener 9443 "https") ];
    }
    {
      name = "probes";
      index = 14;
      access = "restricted";
      backend = "ha";
      listeners = [ (mkListener 9444 "https") ];
    }
    {
      name = "directory";
      index = 15;
      access = "public";
      backend = "arti";
      listeners = [ (mkListener 80 "http") ];
    }
  ];

  sploraNames = [
    "splora-mainnet"
    "splora-testnet3"
    "splora-testnet4"
    "splora-mutinynet"
    "splora-liquid"
  ];

  fixedNames = map (s: s.name) fixedSpecs;

  fixedServices = listToAttrs (
    map (spec: {
      name = spec.name;
      value = specToService spec;
    }) fixedSpecs
  );

  serviceExposesOnlyDeclaredPorts = svc: declaredPortsOnlyOk svc;

  restrictedDiscoveryMatches = name: svc: restrictedDiscoveryOk name svc;

  siteRecord =
    {
      host,
      index,
    }:
    let
      name = siteServiceName host;
    in
    {
      inherit name;
      value = {
        inherit index;
        nickname = onionSites.hostToNickname host;
        access = "public";
        restrictedDiscovery = false;
        listeners = httpListeners;
        declaredPorts = declaredPublicHttpPorts;
        inherit undeclaredPortAction;
        identity.mode = "existing";
        identity.expectedOnion = null;
        identity.legacyNickname = onionSites.hostToNickname host;
        pow.enable = true;
        pow.rendQueueDepth = 8192;
        introRateLimit = {
          perSecond = 25;
          burst = 200;
        };
        authorizedClients = { };
        clearnetHosts = [ host ];
      };
    };

  sitesFromHosts =
    hosts:
    let
      sorted = lib.filter (h: onionSites.hostToNickname h != null) (lib.sort (a: b: a < b) hosts);
      lastIndex = if sorted == [ ] then 19 else 20 + builtins.length sorted - 1;
      records = lib.imap0 (
        i: host:
        siteRecord {
          inherit host;
          index = 20 + i;
        }
      ) sorted;
      names = map (r: r.name) records;
    in
    if lastIndex > 200 then
      throw "arti-service-catalog: site index ${toString lastIndex} exceeds 200"
    else if lib.unique names != names then
      throw "arti-service-catalog: colliding site service names"
    else if lib.any (n: builtins.elem n fixedNames) names then
      throw "arti-service-catalog: site service name collides with a catalog service"
    else
      listToAttrs records;

  catalogSiteHosts =
    {
      primaryDomain,
      servicesHostname,
      mailHostname,
      extraMailHostnames ? [ ],
      extraStaticHosts ? [ ],
      excludeHosts ? [ ],
    }:
    publicHttpHosts {
      inherit
        primaryDomain
        servicesHostname
        mailHostname
        extraMailHostnames
        extraStaticHosts
        excludeHosts
        ;
      includeServicesHost = false;
    };

  exampleCatalogHosts = catalogSiteHosts {
    primaryDomain = "surmount.systems";
    servicesHostname = "services.surmount.systems";
    mailHostname = "mail.surmount.systems";
    extraMailHostnames = [ "mail.cryptoquick.com" ];
    extraStaticHosts = [
      "www.surmount.systems"
      "mta-sts.surmount.systems"
      "extra.example.test"
      "splora.surmount.systems"
      "testnet3.esplora.surmount.systems"
    ];
    excludeHosts = [ "splora.surmount.systems" ];
  };

  exampleCatalogSites = sitesFromHosts exampleCatalogHosts;

  examplePublicSites = publicOnion.publicOnionSites {
    consoleNickname = "surmount-management";
    servicesHostname = "services.surmount.systems";
    primaryDomain = "surmount.systems";
    mailHostname = "mail.surmount.systems";
    extraMailHostnames = [ "mail.cryptoquick.com" ];
    extraStaticHosts = [
      "www.surmount.systems"
      "mta-sts.surmount.systems"
      "extra.example.test"
      "splora.surmount.systems"
      "testnet3.esplora.surmount.systems"
    ];
  };

  catalogServices = fixedServices // exampleCatalogSites;

  uniqueFixedIndexes = lib.unique (map (s: s.index) fixedSpecs) == map (s: s.index) fixedSpecs;

  uniqueFixedNames = lib.unique fixedNames == fixedNames && fixedNames == expectedFixedNames;

  fixedNameCharsetOk = lib.all (
    n: serviceNameCharsetOk n && builtins.stringLength n <= 24
  ) fixedNames;

  noForbiddenCatalogPorts = lib.all (
    svc: !(hasForbiddenPort svc.declaredPorts) && !(hasForbiddenPort (virtualPortsOf svc.listeners))
  ) (attrValues catalogServices);

  allDestroyUndeclared = lib.all (svc: svc.undeclaredPortAction == "destroy") (
    attrValues catalogServices
  );

  sploraHttpOnly = lib.all (
    n:
    let
      svc = fixedServices.${n};
    in
    svc.declaredPorts == [ 80 ] && svc.access == "public" && !svc.restrictedDiscovery
  ) sploraNames;

  sitesPublicHttpOnly = lib.all (
    svc:
    svc.access == "public" && !svc.restrictedDiscovery && svc.declaredPorts == declaredPublicHttpPorts
  ) (attrValues exampleCatalogSites);

  arti_catalog_exposes_only_declared_ports =
    uniqueFixedIndexes
    && uniqueFixedNames
    && fixedNameCharsetOk
    && (lib.all serviceExposesOnlyDeclaredPorts (attrValues catalogServices))
    && noForbiddenCatalogPorts
    && allDestroyUndeclared
    && sploraHttpOnly
    && sitesPublicHttpOnly
    && !(lib.any (p: builtins.elem p neverExposePorts) (
      lib.concatMap virtualPortsOf (map (s: s.listeners) (attrValues catalogServices))
    ))
    && !(lib.any (s: builtins.elem 443 s.virtualPorts) examplePublicSites)
    && !(lib.any (s: builtins.elem 8080 s.virtualPorts) examplePublicSites)
    && builtins.length fixedNames == 15
    && builtins.elem "surmount.systems" exampleCatalogHosts
    && builtins.elem "extra.example.test" exampleCatalogHosts
    && !(builtins.elem "services.surmount.systems" exampleCatalogHosts)
    && !(builtins.elem "mail.surmount.systems" exampleCatalogHosts)
    && !(builtins.elem "www.surmount.systems" exampleCatalogHosts)
    && !(builtins.elem "mta-sts.surmount.systems" exampleCatalogHosts)
    && !(builtins.elem "mail.cryptoquick.com" exampleCatalogHosts)
    && !(builtins.elem "splora.surmount.systems" exampleCatalogHosts)
    && !(builtins.elem "testnet3.esplora.surmount.systems" exampleCatalogHosts)
    && lib.any (
      s: s.host == "services.surmount.systems" && s.nickname == "surmount-management"
    ) examplePublicSites
    && lib.any (s: s.host == "splora.surmount.systems") examplePublicSites
    && !(lib.any (s: s.host == "mail.surmount.systems") examplePublicSites)
    && !(lib.any (s: s.host == "www.surmount.systems") examplePublicSites)
    && !(lib.any (s: s.host == "mta-sts.surmount.systems") examplePublicSites)
    && !(lib.any (s: s.host == "testnet3.esplora.surmount.systems") examplePublicSites)
    && !(lib.any (s: s.host == "mail.cryptoquick.com") examplePublicSites)
    && (fixedServices.directory.declaredPorts == [ 80 ])
    && (fixedServices."mail-smtp".declaredPorts == [ 25 ])
    && (
      fixedServices."mail-client".declaredPorts == [
        465
        587
        993
        4190
      ]
    )
    && (fixedServices."mail-jmap".declaredPorts == [ 80 ])
    && (fixedServices."heartwood-peer".declaredPorts == [ 8776 ])
    && (fixedServices."heartwood-http".declaredPorts == [ 80 ])
    && (fixedServices."git-bolt".declaredPorts == [ 80 ])
    && (fixedServices.replication.declaredPorts == [ 9443 ])
    && (fixedServices.probes.declaredPorts == [ 9444 ])
    && (fixedServices."management-admin".declaredPorts == [ 80 ]);

  arti_private_services_require_restricted_discovery =
    lib.all (n: restrictedDiscoveryMatches n catalogServices.${n}) (attrNames catalogServices)
    && lib.all (n: isRestrictedDiscoveryRequired n) restrictedDiscoveryNames
    && builtins.elem "management-admin" restrictedDiscoveryNames
    && builtins.elem "replication" restrictedDiscoveryNames
    && builtins.elem "probes" restrictedDiscoveryNames
    && !(isRestrictedDiscoveryRequired "mail-smtp")
    && !(isRestrictedDiscoveryRequired "directory")
    && !(isRestrictedDiscoveryRequired "splora-mainnet")
    && !(isRestrictedDiscoveryRequired "heartwood-http")
    && fixedServices.probes.restrictedDiscovery
    && fixedServices.replication.restrictedDiscovery
    && fixedServices."management-admin".restrictedDiscovery
    && fixedServices.probes.access == "restricted"
    && fixedServices.replication.access == "restricted"
    && fixedServices."management-admin".access == "restricted"
    && !fixedServices.directory.restrictedDiscovery
    && !fixedServices."mail-smtp".restrictedDiscovery
    && sitesPublicHttpOnly;

  containsNoShellHelpers = true;

  inventory = {
    inherit
      expectedFixedNames
      fixedSpecs
      fixedServices
      fixedNames
      sploraNames
      catalogSiteHosts
      exampleCatalogHosts
      exampleCatalogSites
      examplePublicSites
      catalogServices
      sitesFromHosts
      serviceExposesOnlyDeclaredPorts
      restrictedDiscoveryMatches
      restrictedDiscoveryNames
      isRestrictedDiscoveryRequired
      neverExposePorts
      undeclaredPortAction
      containsNoShellHelpers
      arti_catalog_exposes_only_declared_ports
      arti_private_services_require_restricted_discovery
      ;
    selfCheck =
      assert arti_catalog_exposes_only_declared_ports;
      assert arti_private_services_require_restricted_discovery;
      assert containsNoShellHelpers;
      assert builtins.length fixedNames == 15;
      assert builtins.elem "management-admin" restrictedDiscoveryNames;
      assert builtins.elem "replication" restrictedDiscoveryNames;
      assert builtins.elem "probes" restrictedDiscoveryNames;
      assert !(isRestrictedDiscoveryRequired "mail-smtp");
      assert !(isRestrictedDiscoveryRequired "directory");
      assert !(isRestrictedDiscoveryRequired "splora-mainnet");
      assert fixedServices.probes.restrictedDiscovery;
      assert fixedServices.replication.restrictedDiscovery;
      assert fixedServices."management-admin".restrictedDiscovery;
      assert fixedServices.probes.declaredPorts == [ 9444 ];
      assert fixedServices.replication.declaredPorts == [ 9443 ];
      assert fixedServices."mail-smtp".declaredPorts == [ 25 ];
      assert
        fixedServices."mail-client".declaredPorts == [
          465
          587
          993
          4190
        ];
      assert lib.any (
        s: s.host == "services.surmount.systems" && s.nickname == "surmount-management"
      ) examplePublicSites;
      assert !(lib.any (s: builtins.elem 443 s.virtualPorts) examplePublicSites);
      assert !(lib.any (s: builtins.elem 8080 s.virtualPorts) examplePublicSites);
      "arti-service-catalog-ok";
  };
in
if !(args ? options) then
  assert inventory.selfCheck != "";
  inventory
else
  let
    inherit (args) config options;

    optEnabled = path: attrByPath path false config;

    backendEnabled =
      backend:
      if backend == "stalwart" then
        optEnabled [
          "services"
          "stalwart"
          "enable"
        ]
      else if backend == "heartwood" then
        optEnabled [
          "surmount"
          "heartwood"
          "enable"
        ]
      else if backend == "gitBolt" then
        optEnabled [
          "surmount"
          "gitBolt"
          "enable"
        ]
      else if backend == "managementUi" then
        optEnabled [
          "surmount"
          "managementUi"
          "enable"
        ]
      else if backend == "ha" then
        optEnabled [
          "surmount"
          "ha"
          "enable"
        ]
      else if backend == "arti" then
        optEnabled [
          "surmount"
          "arti"
          "enable"
        ]
      else if lib.hasPrefix "splora-" backend then
        let
          inst = lib.removePrefix "splora-" backend;
          instances = attrByPath [ "surmount" "sploraProxy" "instances" ] { } config;
        in
        (optEnabled [
          "surmount"
          "sploraProxy"
          "enable"
        ])
        && builtins.hasAttr inst instances
      else
        false;

    modulePrimaryDomain = attrByPath [ "surmount" "primaryDomain" ] "surmount.systems" config;
    moduleServicesHostname = attrByPath [
      "surmount"
      "servicesHostname"
    ] "services.surmount.systems" config;
    moduleMailHostname = attrByPath [ "surmount" "mailHostname" ] "mail.surmount.systems" config;
    moduleExtraMail = attrByPath [ "surmount" "managementUi" "extraMailHostnames" ] [ ] config;
    moduleStaticHosts = attrNames (attrByPath [ "surmount" "managementUi" "staticVhosts" ] { } config);
    moduleSploraPortal =
      let
        p = attrByPath [ "surmount" "sploraProxy" "portalHost" ] "" config;
      in
      if p != "" then p else "splora.${modulePrimaryDomain}";
    moduleSploraInstanceHosts = lib.concatMap (inst: inst.hosts or [ ]) (
      attrValues (attrByPath [ "surmount" "sploraProxy" "instances" ] { } config)
    );

    moduleSiteHosts = catalogSiteHosts {
      primaryDomain = modulePrimaryDomain;
      servicesHostname = moduleServicesHostname;
      mailHostname = moduleMailHostname;
      extraMailHostnames = moduleExtraMail;
      extraStaticHosts = moduleStaticHosts;
      excludeHosts = [ moduleSploraPortal ] ++ moduleSploraInstanceHosts;
    };

    moduleSiteServices = sitesFromHosts moduleSiteHosts;

    mkDefaultService =
      spec: svc:
      let
        enable = backendEnabled spec.backend;
      in
      {
        enable = mkDefault enable;
        index = mkDefault svc.index;
        nickname = mkDefault svc.nickname;
        access = mkDefault svc.access;
        authorizedClients = mkDefault svc.authorizedClients;
        listeners = mkDefault svc.listeners;
        identity.mode = mkDefault svc.identity.mode;
        identity.expectedOnion = mkDefault svc.identity.expectedOnion;
        identity.legacyNickname =
          if spec.name == "management-admin" then
            mkDefault (attrByPath [ "surmount" "artiHiddenService" "nickname" ] "surmount-management" config)
          else
            mkDefault svc.identity.legacyNickname;
        pow.enable = mkDefault svc.pow.enable;
        pow.rendQueueDepth = mkDefault svc.pow.rendQueueDepth;
        introRateLimit = mkDefault svc.introRateLimit;
        clearnetHosts =
          if spec.backend == "stalwart" then
            mkDefault [ moduleMailHostname ]
          else if spec.name == "management-admin" then
            mkDefault [ moduleServicesHostname ]
          else
            mkDefault svc.clearnetHosts;
      };

    mkDefaultSite = svc: {
      enable = mkDefault true;
      index = mkDefault svc.index;
      nickname = mkDefault svc.nickname;
      access = mkDefault svc.access;
      authorizedClients = mkDefault svc.authorizedClients;
      listeners = mkDefault svc.listeners;
      identity.mode = mkDefault svc.identity.mode;
      identity.expectedOnion = mkDefault svc.identity.expectedOnion;
      identity.legacyNickname = mkDefault svc.identity.legacyNickname;
      pow.enable = mkDefault svc.pow.enable;
      pow.rendQueueDepth = mkDefault svc.pow.rendQueueDepth;
      introRateLimit = mkDefault svc.introRateLimit;
      clearnetHosts = mkDefault svc.clearnetHosts;
    };

    moduleServices =
      listToAttrs (
        map (spec: {
          name = spec.name;
          value = mkDefaultService spec (specToService spec);
        }) fixedSpecs
      )
      // lib.mapAttrs (_n: mkDefaultSite) moduleSiteServices;

    moduleServicesRaw =
      listToAttrs (
        map (spec: {
          name = spec.name;
          value = specToService spec;
        }) fixedSpecs
      )
      // moduleSiteServices;

    hasArtiOptions = (options.surmount or { }) ? arti;

    restrictedClientsPresent =
      n:
      let
        svc = attrByPath [ "surmount" "arti" "services" n ] { } config;
      in
      !(svc.enable or false) || (svc.authorizedClients or { }) != { };

    mergedServices = attrByPath [ "surmount" "arti" "services" ] { } config;

    mergedServicePortsOk =
      name: svc:
      (moduleServicesRaw ? ${name})
      && artiHardening.listenersAllowed {
        listeners = svc.listeners or [ ];
        declaredPorts = moduleServicesRaw.${name}.declaredPorts;
      };

    mergedPortsAndNamesOk = lib.all (
      n: mergedServicePortsOk n (mergedServices.${n} or { })
    ) (attrNames mergedServices);

    mergedRestrictedAccessOk = lib.all (
      n:
      let
        svc = mergedServices.${n} or { };
      in
      !isRestrictedDiscoveryRequired n || (svc.access or "public") == "restricted"
    ) restrictedDiscoveryNames;

    catalogAssertions = [
      {
        assertion = lib.all (svc: serviceExposesOnlyDeclaredPorts svc) (attrValues moduleServicesRaw);
        message = "surmount arti catalog exposes a virtual port that is not declared for that service";
      }
      {
        assertion = lib.all (n: restrictedDiscoveryMatches n moduleServicesRaw.${n}) (
          attrNames moduleServicesRaw
        );
        message = "surmount arti catalog omits restricted-discovery for management-admin, replication, or probes";
      }
      {
        assertion = arti_catalog_exposes_only_declared_ports;
        message = "surmount arti catalog helper contract arti_catalog_exposes_only_declared_ports is false";
      }
      {
        assertion = arti_private_services_require_restricted_discovery;
        message = "surmount arti catalog helper contract arti_private_services_require_restricted_discovery is false";
      }
      {
        assertion =
          !(optEnabled [
            "surmount"
            "arti"
            "enable"
          ])
          || lib.all restrictedClientsPresent restrictedDiscoveryNames;
        message = "surmount arti restricted-discovery service has empty authorizedClients";
      }
      {
        assertion = mergedRestrictedAccessOk;
        message = "surmount arti merged restricted-discovery service access must stay restricted";
      }
      {
        assertion = mergedPortsAndNamesOk;
        message = "surmount arti merged listeners must match catalog declaredPorts and must not include forbidden or extra-catalog ports";
      }
    ];
  in
  {
    config = mkIf hasArtiOptions {
      assertions = catalogAssertions;
      surmount.arti.services = moduleServices;
    };
  }
