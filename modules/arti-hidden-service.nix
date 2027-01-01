# Arti onion / hidden service (REQUIRED product surface).
#
# Operator direction 2026-07-30: services must be reachable via Arti HS
# alongside clearnet. Isolated daemons (spec 4.1, 2026-12-26): one process,
# user, keystore, cache, and HOME per enabled onion. Restricted-discovery
# for management-admin, replication, and probes. No shell helpers. ExecStart
# never regenerates a missing identity. No generic control socket.
#
# Absolute: HS private keys and identity state are deploy secrets on the
# host only. Never put keys (plain or ciphertext) in git or module examples.
#
# When surmount.arti.enable is false, retain the previous shared-daemon
# management-publish path for migration and rollback. When it is true,
# disable that shared daemon and its helpers.
#
# Catalog: this file imports modules/arti-service-catalog.nix. Do not add
# modules/arti-service-onions.nix.
#
# Research: docs/research/arti-and-secrets-manager.md
# Living: docs/COMPACTION-PIN.md section 7, docs/EDGE_AND_TLS.md

{
  config,
  lib,
  pkgs,
  ...
}:
let
  inherit (lib)
    attrNames
    attrValues
    concatMapStrings
    concatStringsSep
    filterAttrs
    listToAttrs
    mapAttrs'
    mkDefault
    mkIf
    mkMerge
    mkOption
    nameValuePair
    optional
    optionalAttrs
    optionals
    types
    unique
    ;

  cfg = config.surmount;
  hs = cfg.artiHiddenService;
  ui = cfg.managementUi;
  isolated = cfg.arti;
  haEnabled = cfg.ha.enable or false;

  hostPaths = import ./lib/host-paths.nix { inherit lib; };
  localCleartext = import ./lib/local-cleartext.nix { inherit lib; };
  publicOnion = import ./lib/public-onion-sites.nix { inherit lib; };
  artiHardening = import ./lib/arti-hardening.nix { inherit lib; };

  sploraProxy = cfg.sploraProxy;
  sploraPortalHost =
    if sploraProxy.portalHost != "" then sploraProxy.portalHost else "splora.${cfg.primaryDomain}";
  sploraExtraOnionHosts =
    if sploraProxy.enable then
      lib.unique (
        (lib.concatMap (inst: inst.hosts or [ ]) (lib.attrValues sploraProxy.instances))
        ++ [ sploraPortalHost ]
      )
    else
      [ ];
  publicOnionSites = publicOnion.publicOnionSites {
    primaryDomain = cfg.primaryDomain;
    servicesHostname = cfg.servicesHostname;
    mailHostname = cfg.mailHostname;
    extraStaticHosts = lib.unique ((lib.attrNames ui.staticVhosts) ++ sploraExtraOnionHosts);
    extraMailHostnames = ui.extraMailHostnames;
    consoleNickname = hs.nickname;
  };
  publicOnionNicknames = publicOnion.nicknamesJsonMap publicOnionSites;
  publicOnionNicknamesJson = builtins.toJSON publicOnionNicknames;
  publicOnionNicknameList = map (s: s.nickname) publicOnionSites;
  publishedHostnamesDir = "${hs.stateDir}/published-hostnames";

  isolatedPkg =
    if isolated.package != null then
      isolated.package
    else if (pkgs ? artiOnionService) && pkgs.artiOnionService != null then
      pkgs.artiOnionService
    else if (pkgs ? arti) && pkgs.arti != null then
      pkgs.arti
    else
      null;

  pkg =
    if isolated.enable then
      isolatedPkg
    else if hs.package != null then
      hs.package
    else if (pkgs ? artiOnionService) && pkgs.artiOnionService != null then
      pkgs.artiOnionService
    else if (pkgs ? arti) && pkgs.arti != null then
      pkgs.arti
    else
      null;

  packageClaimsOnionServiceCapable =
    pkg != null
    && (
      (pkg.passthru.surmountOnionServiceCapable or false) || (pkg.surmountOnionServiceCapable or false)
    );

  onionServiceCapable =
    if isolated.enable then
      isolated.packageIsOnionServiceCapable || packageClaimsOnionServiceCapable
    else
      hs.packageIsOnionServiceCapable || packageClaimsOnionServiceCapable;

  packageClaimsHsPowFull =
    pkg != null && ((pkg.passthru.surmountHsPowFull or false) || (pkg.surmountHsPowFull or false));

  packageClaimsRestrictedDiscovery =
    pkg != null
    && (
      (pkg.passthru.surmountRestrictedDiscovery or false) || (pkg.surmountRestrictedDiscovery or false)
    );

  artiBin = if pkg != null then "${pkg}/bin/arti" else "arti-package-missing";

  onionKeysPkg =
    if isolated.onionKeysPackage != null then
      isolated.onionKeysPackage
    else if (pkgs ? surmountOnionKeys) && pkgs.surmountOnionKeys != null then
      pkgs.surmountOnionKeys
    else if (pkgs ? surmount-onion-keys) && pkgs."surmount-onion-keys" != null then
      pkgs."surmount-onion-keys"
    else
      null;

  onionKeysBin =
    if onionKeysPkg != null then
      "${onionKeysPkg}/bin/surmount-onion-keys"
    else
      "surmount-onion-keys-missing";

  derivedUiTcp = "${ui.listenAddress}:${toString ui.port}";

  effectiveLocalCleartext = localCleartext.effectiveLocalCleartextListen {
    inherit ui hs;
  };

  proxyTarget =
    if hs.backendUnixSocket != null then
      "unix:${hs.backendUnixSocket}"
    else if hs.backendAddress != null then
      hs.backendAddress
    else if effectiveLocalCleartext != null then
      effectiveLocalCleartext
    else
      derivedUiTcp;

  proxiesToManagementUiTcp = hs.backendUnixSocket == null && (proxyTarget == derivedUiTcp);

  backendAddressOk =
    hs.backendAddress == null
    || builtins.match "[A-Za-z0-9._-]+:[0-9]+" hs.backendAddress != null
    || builtins.match "[[][0-9a-fA-F:]+[]]:[0-9]+" hs.backendAddress != null;

  onionServiceStanzas = concatMapStrings (s: ''
    [onion_services."${s.nickname}"]
    proxy_ports = [
        ["80", "${proxyTarget}"],
        ["*", "destroy"]
    ]
    ${artiHardening.onionServiceHardeningKeys { inherit (hs) pow introRateLimit; }}

  '') publicOnionSites;

  artiConfigText = ''
    # Surmount Arti HS management-publish config (generated).
    # No private keys in this file. Onion service identity lives under
    # onionServiceStateDir on the host (deploy secrets; never in git).
    #
    # Version assumption: Surmount-owned Arti 2.9.0 config shape
    # (nix/packages/arti-onion-service.nix; GitLab arti-v2.9.0). Not stock
    # nixpkgs 1.4.x lag. Keys: socks_listen, onion_services, proxy_ports.
    # Command: arti proxy -c /etc/surmount/arti.toml
    #
    # One [onion_services] table per public site. Not per www Host,
    # not per esplora subdomain, and not for mta-sts.<apex>. Same
    # cleartext backend. Mail Hosts are not listed. Console nickname
    # stays artiHiddenService.nickname.
    #
    # NOTE: systemd unit active does not prove an onion is published.
    # Prefer pkgs.artiOnionService (Surmount overlay). Stock pkgs.arti is
    # client-default. Live Tor verify + operator HS keys remain residual.

    [application]
    watch_configuration = false

    [proxy]
    # HS publisher only; no local SOCKS egress required for lean management onion.
    socks_listen = 0

    [storage]
    cache_dir = "${hs.stateDir}/cache"
    # HS identity + HS instance state (operator-placed deploy secrets root).
    state_dir = "${hs.onionServiceStateDir}"

    [storage.permissions]
    trust_user = ":current"

    # stdout -> journald via the unit. Never log HS keys.
    [logging]
    # info is Arti's own default and keeps bootstrap, onion-service status
    # and descriptor re-upload lines. debug also logged every circuit build
    # and every retried descriptor upload (about 1,500 lines in the first 8
    # minutes after a deploy, 2026-12-12). Sensitive material (including
    # hidden-service keys) stays off. Do not set trace.
    console = "info"
    log_sensitive_information = false

    # Layer-2 and layer-3 guard sets against guard discovery. auto is lite.
    ${artiHardening.vanguardsTable { inherit (hs.vanguards) mode; }}

    # Per-site v3 onions reverse-proxing to management UI cleartext.
    # Backend is cleartext TCP or unix: (not TLS). Stalwart admin/JMAP publish
    # options default false and do not add stanzas yet.
    ${onionServiceStanzas}
  '';

  enabledServices = filterAttrs (_n: s: s.enable) isolated.services;
  enabledNames = attrNames enabledServices;
  enabledList = attrValues enabledServices;

  restrictedEnabled = filterAttrs (_n: s: s.enable && s.access == "restricted") isolated.services;

  clientNames =
    if isolated.node == "surmount-witness" then
      [
        "probes"
        "replication"
        "uptime"
      ]
    else
      [
        "probes"
        "replication"
      ];

  isolatedSlice = optionalAttrs haEnabled { Slice = "surmount-production.slice"; };

  otherSecretDirs =
    name:
    map (n: "/var/lib/surmount/secrets/arti-services/${n}") (lib.filter (n: n != name) enabledNames)
    ++ map (n: "/var/lib/surmount/secrets/arti-clients/${n}") clientNames;

  serviceExecStart =
    name:
    if onionKeysPkg != null then
      "${onionKeysBin} run --config /etc/surmount/arti/${name}.run.json --service ${name}"
    else
      "${artiBin} proxy -c /etc/surmount/arti/${name}.toml";

  listenerJson = l: {
    virtual_port = l.virtualPort;
    protocol = l.protocol;
    target_port = if l.targetPort != null then l.targetPort else l.virtualPort;
  };

  runJsonFor =
    name: svc:
    let
      p = artiHardening.isolatedPaths name;
    in
    builtins.toJSON {
      node = isolated.node;
      service = name;
      nickname = svc.nickname;
      access = svc.access;
      identity = {
        mode = svc.identity.mode;
        expected_onion = svc.identity.expectedOnion;
        legacy_nickname = svc.identity.legacyNickname;
      };
      state_dir = p.stateDir;
      public_directory = isolated.publicDirectory;
      private_directory = isolated.privateDirectory;
      arti_bin = if pkg != null then "${pkg}/bin/arti" else null;
      arti_args = [
        "proxy"
        "-c"
        "/etc/surmount/arti/${name}.toml"
      ];
      authorized_clients = svc.authorizedClients;
      clearnet_hosts = svc.clearnetHosts;
      listeners = map listenerJson svc.listeners;
    };

  directoryPublishJson = builtins.toJSON {
    node = isolated.node;
    public_directory = isolated.publicDirectory;
    private_directory = isolated.privateDirectory;
    signing_key_path = isolated.directorySigningKeyPath;
    signing_key_id = isolated.directorySigningKeyId;
    sequence = 0;
    epoch = 0;
    ttl_seconds = 180;
    incoming_dir = null;
    certificate_path = null;
    trusted_keys = map (n: {
      node = n;
      key_id = n;
      public_ed25519 = isolated.trustedDirectoryKeys.${n};
    }) (attrNames isolated.trustedDirectoryKeys);
  };

  isolatedEtcFiles = listToAttrs (
    lib.concatMap (
      name:
      let
        svc = enabledServices.${name};
        p = artiHardening.isolatedPaths name;
      in
      [
        (nameValuePair p.configEtc {
          text = artiHardening.isolatedServiceToml {
            inherit name svc;
            cacheDir = p.cacheDir;
            stateDir = p.stateDir;
          };
        })
        (nameValuePair p.runJsonEtc {
          text = runJsonFor name svc;
        })
      ]
    ) enabledNames
    ++ map (
      name:
      let
        p = artiHardening.clientPaths name;
      in
      nameValuePair p.configEtc {
        text = artiHardening.isolatedClientToml {
          cacheDir = p.cacheDir;
          stateDir = p.stateDir;
          socksPath = p.socksPath;
        };
      }
    ) clientNames
    ++ [
      (nameValuePair "surmount/arti/directory-publish.json" {
        text = directoryPublishJson;
      })
    ]
  );

  isolatedUsers = listToAttrs (
    map (
      name:
      let
        p = artiHardening.isolatedPaths name;
      in
      nameValuePair p.user {
        isSystemUser = true;
        group = p.group;
        home = p.homeDir;
        createHome = false;
        description = "Surmount isolated Arti onion ${name}";
      }
    ) enabledNames
    ++ map (
      name:
      let
        p = artiHardening.clientPaths name;
      in
      nameValuePair p.user {
        isSystemUser = true;
        group = p.group;
        home = p.homeDir;
        createHome = false;
        description = "Surmount Arti client ${name}";
      }
    ) clientNames
    ++ [
      (nameValuePair "surmount-onion-dir" {
        isSystemUser = true;
        group = "surmount-onion-dir";
        home = isolated.publicDirectory;
        createHome = false;
        description = "Surmount signed onion directory publisher";
      })
    ]
  );

  isolatedGroups = listToAttrs (
    map (
      name:
      let
        p = artiHardening.isolatedPaths name;
      in
      nameValuePair p.group { }
    ) enabledNames
    ++ map (
      name:
      let
        p = artiHardening.clientPaths name;
      in
      nameValuePair p.group { }
    ) clientNames
    ++ [ (nameValuePair "surmount-onion-dir" { }) ]
  );

  isolatedTmpfiles =
    lib.concatMap (
      name:
      let
        p = artiHardening.isolatedPaths name;
        metaDir =
          if enabledServices.${name}.access == "restricted" then
            "${isolated.privateDirectory}/nodes/${name}"
          else
            "${isolated.publicDirectory}/nodes/${name}";
      in
      [
        "d ${p.cacheDir} 0700 ${p.user} ${p.group} -"
        "d ${p.homeDir} 0700 ${p.user} ${p.group} -"
        "d ${p.xdgDataHome} 0700 ${p.user} ${p.group} -"
        "d ${p.xdgConfigHome} 0700 ${p.user} ${p.group} -"
        "d ${p.stateDir} 0700 ${p.user} ${p.group} -"
        "d ${p.keystoreDir} 0700 ${p.user} ${p.group} -"
        "d ${metaDir} 0750 ${p.user} ${p.group} -"
      ]
    ) enabledNames
    ++ lib.concatMap (
      name:
      let
        p = artiHardening.clientPaths name;
      in
      [
        "d ${p.cacheDir} 0700 ${p.user} ${p.group} -"
        "d ${p.homeDir} 0700 ${p.user} ${p.group} -"
        "d ${p.stateDir} 0700 ${p.user} ${p.group} -"
        "d ${p.socksDir} 0750 ${p.user} ${p.group} -"
      ]
    ) clientNames
    ++ [
      "d ${isolated.publicDirectory} 0755 surmount-onion-dir surmount-onion-dir -"
      "d ${isolated.publicDirectory}/nodes 0755 surmount-onion-dir surmount-onion-dir -"
      "d ${isolated.privateDirectory} 0750 surmount-onion-dir surmount-onion-dir -"
      "d ${isolated.privateDirectory}/nodes 0750 surmount-onion-dir surmount-onion-dir -"
    ];

  isolatedUnits = listToAttrs (
    map (
      name:
      let
        svc = enabledServices.${name};
        p = artiHardening.isolatedPaths name;
        extras = artiHardening.isolatedServiceConfigExtras;
      in
      nameValuePair p.unit {
        description = "Surmount isolated Arti onion ${name}";
        wantedBy = optionals isolated.startDaemons [ "multi-user.target" ];
        after = [ "network-online.target" ];
        wants = [ "network-online.target" ];
        restartTriggers = [
          config.environment.etc.${p.configEtc}.source
          config.environment.etc.${p.runJsonEtc}.source
        ];
        unitConfig = {
          StartLimitIntervalSec = 300;
          StartLimitBurst = 5;
        };
        serviceConfig = {
          Type = "simple";
          User = p.user;
          Group = p.group;
          ExecStart = serviceExecStart name;
          Restart = "on-failure";
          RestartSec = "10s";
          Nice = -18;
          SyslogIdentifier = p.unit;
          StandardOutput = "journal";
          StandardError = "journal";
          LogRateLimitIntervalSec = "30s";
          LogRateLimitBurst = 50000;
          Environment = [
            "HOME=${p.homeDir}"
            "XDG_CACHE_HOME=${p.xdgCacheHome}"
            "XDG_DATA_HOME=${p.xdgDataHome}"
            "XDG_CONFIG_HOME=${p.xdgConfigHome}"
            "SURMOUNT_ARTI_REQUIRE_EXISTING_IDENTITY=1"
          ];
          WorkingDirectory = p.homeDir;
          ReadWritePaths = [
            p.stateDir
            p.cacheDir
            p.homeDir
            (
              if svc.access == "restricted" then
                "${isolated.privateDirectory}/nodes/${name}"
              else
                "${isolated.publicDirectory}/nodes/${name}"
            )
          ];
          InaccessiblePaths = otherSecretDirs name;
          NoNewPrivileges = true;
          PrivateTmp = true;
          ProtectSystem = "strict";
          ProtectHome = true;
          RestrictAddressFamilies = [
            "AF_INET"
            "AF_INET6"
            "AF_UNIX"
          ];
          SystemCallArchitectures = "native";
        }
        // extras
        // isolatedSlice;
      }
    ) enabledNames
  );

  clientUnits = listToAttrs (
    map (
      name:
      let
        p = artiHardening.clientPaths name;
        extras = artiHardening.isolatedServiceConfigExtras;
      in
      nameValuePair p.unit {
        description = "Surmount Arti client ${name}";
        wantedBy = optionals isolated.startDaemons [ "multi-user.target" ];
        after = [ "network-online.target" ];
        wants = [ "network-online.target" ];
        restartTriggers = [ config.environment.etc.${p.configEtc}.source ];
        unitConfig = {
          StartLimitIntervalSec = 300;
          StartLimitBurst = 5;
        };
        serviceConfig = {
          Type = "simple";
          User = p.user;
          Group = p.group;
          ExecStart = "${artiBin} proxy -c /etc/surmount/arti/client-${name}.toml";
          Restart = "on-failure";
          RestartSec = "10s";
          Nice = -18;
          SyslogIdentifier = p.unit;
          StandardOutput = "journal";
          StandardError = "journal";
          Environment = [
            "HOME=${p.homeDir}"
            "XDG_CACHE_HOME=${p.cacheDir}"
            "SURMOUNT_ARTI_REQUIRE_EXISTING_IDENTITY=1"
          ];
          WorkingDirectory = p.homeDir;
          ReadWritePaths = [
            p.stateDir
            p.cacheDir
            p.homeDir
            p.socksDir
          ];
          NoNewPrivileges = true;
          PrivateTmp = true;
          ProtectSystem = "strict";
          ProtectHome = true;
          RestrictAddressFamilies = [
            "AF_INET"
            "AF_INET6"
            "AF_UNIX"
          ];
          SystemCallArchitectures = "native";
        }
        // extras
        // isolatedSlice;
      }
    ) clientNames
  );

  directoryUnit = {
    surmount-onion-directory = {
      description = "Surmount signed onion directory publisher";
      wantedBy = optionals isolated.startDaemons [ "multi-user.target" ];
      after = [ "network-online.target" ];
      wants = [ "network-online.target" ];
      restartTriggers = [ config.environment.etc."surmount/arti/directory-publish.json".source ];
      unitConfig = {
        StartLimitIntervalSec = 300;
        StartLimitBurst = 5;
      };
      serviceConfig = {
        Type = "oneshot";
        User = "surmount-onion-dir";
        Group = "surmount-onion-dir";
        ExecStart = "${onionKeysBin} publish --config /etc/surmount/arti/directory-publish.json";
        Environment = [ "SURMOUNT_ARTI_REQUIRE_EXISTING_IDENTITY=1" ];
        ReadWritePaths = [
          isolated.publicDirectory
          isolated.privateDirectory
        ];
        NoNewPrivileges = true;
        PrivateTmp = true;
        ProtectSystem = "strict";
        ProtectHome = true;
        PrivateDevices = true;
        ProtectKernelTunables = true;
        ProtectKernelModules = true;
        ProtectControlGroups = true;
        RestrictSUIDSGID = true;
        CapabilityBoundingSet = "";
        UMask = "0077";
        MemoryDenyWriteExecute = true;
        RestrictNamespaces = true;
        LockPersonality = true;
        RestrictRealtime = true;
        RestrictAddressFamilies = [ "AF_UNIX" ];
        SystemCallArchitectures = "native";
      }
      // isolatedSlice;
    };
  };

  directoryTimer = {
    surmount-onion-directory = {
      description = "Publish signed onion directory every 60 seconds";
      wantedBy = optionals isolated.startDaemons [ "timers.target" ];
      timerConfig = {
        OnBootSec = "30s";
        OnUnitActiveSec = "60s";
        AccuracySec = "5s";
        Persistent = true;
        Unit = "surmount-onion-directory.service";
      };
    };
  };

  enabledIndexes = map (s: s.index) enabledList;
  enabledNicknames = map (s: s.nickname) enabledList;

  uniqueIndexes = lib.length enabledIndexes == lib.length (unique enabledIndexes);
  uniqueNicknames = lib.length enabledNicknames == lib.length (unique enabledNicknames);

  uniquePortsInService =
    svc:
    let
      ports = map (l: l.virtualPort) svc.listeners;
    in
    lib.length ports == lib.length (unique ports);

  nameCharsetOk = lib.all artiHardening.serviceNameOk enabledNames;

  restrictedClientsOk = lib.all (
    n:
    let
      svc = restrictedEnabled.${n};
    in
    svc.authorizedClients != { }
    && lib.all artiHardening.authorizedClientValueOk (attrValues svc.authorizedClients)
  ) (attrNames restrictedEnabled);

  expectedOnionOk = lib.all (
    n:
    let
      svc = enabledServices.${n};
    in
    !(
      isolated.startDaemons && (svc.identity.mode == "existing" || svc.identity.mode == "migrate-local")
    )
    || (svc.identity.expectedOnion != null && svc.identity.expectedOnion != "")
  ) enabledNames;

  powNeedsClaim = isolated.startDaemons && lib.any (s: s.pow.enable) enabledList;

  listenerType = types.submodule {
    options = {
      virtualPort = mkOption {
        type = types.port;
        description = "Onion virtual port this service publishes.";
      };
      protocol = mkOption {
        type = types.str;
        default = "http";
        description = "Listener protocol (http, smtp, smtps, imaps, ...).";
      };
      targetPort = mkOption {
        type = types.nullOr types.port;
        default = null;
        description = "Local ingress port override. Null uses the mapped virtual port.";
      };
    };
  };

  serviceType = types.submodule (
    { name, ... }:
    {
      options = {
        enable = mkOption {
          type = types.bool;
          default = false;
          description = "Enable the isolated Arti daemon for this catalog service.";
        };
        index = mkOption {
          type = types.ints.between 1 200;
          description = "Unique 1..200 index. Fixes 127.30.<index>.1 ingress.";
        };
        nickname = mkOption {
          type = types.str;
          default = name;
          description = "Arti onion-service nickname. May be longer than the Linux user suffix.";
        };
        access = mkOption {
          type = types.enum [
            "public"
            "restricted"
          ];
          default = "public";
          description = "public discovery or restricted-discovery.";
        };
        authorizedClients = mkOption {
          type = types.attrsOf types.str;
          default = { };
          description = "Restricted-discovery client nickname -> descriptor:x25519:<base32>.";
        };
        clearnetHosts = mkOption {
          type = types.listOf types.str;
          default = [ ];
          description = "Clearnet Host names this onion serves.";
        };
        identity = {
          mode = mkOption {
            type = types.enum [
              "bootstrap"
              "existing"
              "migrate-local"
            ];
            default = "existing";
            description = "Identity lifecycle. systemd ExecStart never bootstraps.";
          };
          expectedOnion = mkOption {
            type = types.nullOr types.str;
            default = null;
            description = "Required public v3 address for existing and migrate-local.";
          };
          legacyNickname = mkOption {
            type = types.nullOr types.str;
            default = null;
            description = "Shared-daemon nickname to migrate from on this host.";
          };
        };
        listeners = mkOption {
          type = types.listOf listenerType;
          default = [ ];
          description = "Declared onion listeners. Undeclared ports are destroy.";
        };
        pow = {
          enable = mkOption {
            type = types.bool;
            default = true;
            description = "enable_pow on this onion service.";
          };
          rendQueueDepth = mkOption {
            type = types.ints.positive;
            default = 8192;
            description = "pow_rend_queue_depth.";
          };
        };
        introRateLimit = {
          perSecond = mkOption {
            type = types.ints.positive;
            default = 25;
            description = "rate_limit_at_intro rate per second.";
          };
          burst = mkOption {
            type = types.ints.positive;
            default = 200;
            description = "rate_limit_at_intro burst.";
          };
        };
      };
    }
  );

  legacyPublishUnits = listToAttrs (
    map (s: {
      name = "surmount-arti-publish-hostname-${s.nickname}";
      value = {
        description = "Publish public onion address for ${s.nickname}";
        after = [
          "systemd-tmpfiles-setup.service"
          "surmount-arti-hidden-service.service"
        ];
        wantedBy = optionals hs.startDaemon [ "multi-user.target" ];
        serviceConfig = {
          Type = "oneshot";
          User = "arti";
          Group = "arti";
          ExecStart = "${artiBin} hss -c /etc/surmount/arti.toml --nickname ${s.nickname} onion-address --generate no";
          StandardOutput = "truncate:${publishedHostnamesDir}/${s.nickname}";
          StandardError = "journal";
          SyslogIdentifier = "surmount-arti-publish-hostname-${s.nickname}";
        };
      };
    }) publicOnionSites
  );

  isolatedBackendTarget = ''
    isolated=true
    node=${isolated.node}
    startDaemons=${if isolated.startDaemons then "true" else "false"}
    onionServiceCapable=${if onionServiceCapable then "true" else "false"}
    packageClaimsRestrictedDiscovery=${if packageClaimsRestrictedDiscovery then "true" else "false"}
    packageClaimsHsPowFull=${if packageClaimsHsPowFull then "true" else "false"}
    enabledCount=${toString (lib.length enabledNames)}
    requireExistingIdentity=true
    socksListen=0
    noGenericControlSocket=true
  '';
in
{
  imports = [ ./arti-service-catalog.nix ];

  options.surmount.arti = {
    enable = mkOption {
      type = types.bool;
      default = false;
      description = ''
        Isolated per-service Arti daemons (spec 4.1). Default false keeps the
        shared management-publish daemon for migration. Production hosts set
        this true. When true, the shared surmount-arti-hidden-service unit is
        not started.
      '';
    };

    startDaemons = mkOption {
      type = types.bool;
      default = false;
      description = ''
        Start isolated surmount-arti-<name>.service units under multi-user.
        Default false generates users, configs, and directories only.
        ExecStart verifies identity then execs Arti. A missing identity fails
        the unit and creates no key.
      '';
    };

    node = mkOption {
      type = types.enum [
        "surmount-1"
        "surmount-2"
        "surmount-witness"
      ];
      default = "surmount-1";
      description = "HA node this configuration belongs to.";
    };

    package = mkOption {
      type = types.nullOr types.package;
      default = null;
      description = ''
        Arti package for isolated daemons. Null prefers pkgs.artiOnionService.
      '';
    };

    packageIsOnionServiceCapable = mkOption {
      type = types.bool;
      default = false;
      description = "Operator claim that package was built with onion-service-service.";
    };

    onionKeysPackage = mkOption {
      type = types.nullOr types.package;
      default = null;
      description = ''
        surmount-onion-keys package used as ExecStart. Null prefers
        pkgs.surmountOnionKeys. Isolated units never use a shell helper.
      '';
    };

    publicDirectory = mkOption {
      type = types.str;
      default = "/var/lib/surmount/onion-public";
      description = "Signed public onion directory root. Not a keystore.";
    };

    privateDirectory = mkOption {
      type = types.str;
      default = "/var/lib/surmount/onion-private";
      description = "Restricted onion metadata root. Not a keystore.";
    };

    directorySigningKeyPath = mkOption {
      type = types.str;
      default = "/var/lib/surmount/secrets/arti-directory/signing.key";
      description = "Host path of this node's directory-signing secret. Never in git.";
    };

    directorySigningKeyId = mkOption {
      type = types.str;
      default = "";
      description = "Public key id for directory signatures. Not the secret.";
    };

    trustedDirectoryKeys = mkOption {
      type = types.attrsOf types.str;
      default = { };
      description = "node name -> base64 Ed25519 public directory-signing key.";
    };

    services = mkOption {
      type = types.attrsOf serviceType;
      default = { };
      description = ''
        Isolated onion services. Catalog fills mkDefault entries when this
        option exists. Linux user is arti-<name>; name is lowercase
        [a-z0-9-], starts with a letter, at most 24 characters.
      '';
    };

    multiBackend.enable = mkOption {
      type = types.bool;
      default = false;
      description = "Optional shared-onion frontend. Off. Not on the critical path.";
    };
  };

  config = mkMerge [
    (mkIf (cfg.enable && hs.enable && !isolated.enable) {
      assertions = [
        {
          assertion = !hs.startDaemon || pkg != null;
          message = ''
            surmount.artiHiddenService.startDaemon is true but no Arti package is
            available (pkgs.arti missing and surmount.artiHiddenService.package
            is null). Add an overlay package or set package explicitly.
          '';
        }
        {
          assertion = !hs.startDaemon || onionServiceCapable;
          message = ''
            surmount.artiHiddenService.startDaemon is true but the selected arti
            package is not marked onion-service capable (packageIsOnionServiceCapable
            is false and package lacks passthru.surmountOnionServiceCapable).
            Stock nixpkgs arti builds client features only (no onion-service-service).
            A process that stays active is not proof an onion is published.
            Happy path: leave package null so the module uses pkgs.artiOnionService
            from the Surmount overlay, or set package = pkgs.artiOnionService.
            For a non-Surmount binary, set packageIsOnionServiceCapable = true only
            when that binary was built with onion-service-service (footgun if lied).
            Or leave startDaemon false.
          '';
        }
        {
          assertion = !(hs.startDaemon && hs.pow.enable) || packageClaimsHsPowFull;
          message = ''
            surmount.artiHiddenService.pow.enable is true but the selected arti
            package does not claim hs-pow-full (passthru.surmountHsPowFull).
            Arti refuses enable_pow = true when built without the hs-pow-full
            cargo feature. Happy path: leave package null so the module uses
            pkgs.artiOnionService, or set pow.enable = false for a package built
            without hs-pow-full.
          '';
        }
        {
          assertion = hostPaths.strictHostPath hs.onionServiceStateDir;
          message = ''
            surmount.artiHiddenService.onionServiceStateDir must be a strict
            absolute host path for HS identity (deploy secrets). Never a path
            inside the public repository.
          '';
        }
        {
          assertion = hostPaths.strictHostPath hs.stateDir;
          message = "surmount.artiHiddenService.stateDir must be a strict absolute host path.";
        }
        {
          assertion = hs.backendUnixSocket == null || hostPaths.strictHostPath hs.backendUnixSocket;
          message = "surmount.artiHiddenService.backendUnixSocket must be a strict absolute path when set.";
        }
        {
          assertion = backendAddressOk;
          message = ''
            surmount.artiHiddenService.backendAddress must be host:port or
            [ipv6]:port (simple charset) when set. Example: 127.0.0.1:8090.
          '';
        }
        {
          assertion =
            !(
              lib.hasInfix "BEGIN" hs.onionServiceStateDir
              || lib.hasInfix "PRIVATE KEY" hs.onionServiceStateDir
              || lib.hasInfix "BEGIN" hs.stateDir
            );
          message = ''
            artiHiddenService paths must not embed key material. Use host
            directory paths only (e.g. /run/surmount-secrets/arti/onion-service).
          '';
        }
        {
          assertion = builtins.match "[A-Za-z0-9][A-Za-z0-9_-]*" hs.nickname != null;
          message = ''
            surmount.artiHiddenService.nickname must be a simple Arti HS nickname
            (start with alphanumeric; then alphanumeric, underscore, or hyphen).
          '';
        }
        {
          assertion = lib.length publicOnionNicknameList == lib.length (unique publicOnionNicknameList);
          message = ''
            surmount.artiHiddenService public HTTP onion nicknames must be unique
            (two Hosts must not share an Arti nickname).
          '';
        }
        {
          assertion = lib.all (
            n: builtins.match "[A-Za-z0-9][A-Za-z0-9_-]*" n != null
          ) publicOnionNicknameList;
          message = ''
            Each per-site Arti onion nickname must be a simple Arti HS nickname
            (start with alphanumeric; then alphanumeric, underscore, or hyphen).
          '';
        }
      ];

      warnings =
        optional
          (ui.enable && ui.listenMode == "https" && !ui.allowCleartextHttpsEscape && proxiesToManagementUiTcp)
          ''
            surmount.artiHiddenService reverse-proxies cleartext TCP to the management
            UI primary listen (${derivedUiTcp}), but managementUi.listenMode is
            "https" (TLS). Arti will not speak TLS to that backend. Happy path:
            leave backendAddress/backendUnixSocket null so the module auto-binds
            a loopback cleartext API (localCleartextListen) and points Arti there,
            or set an explicit plain-HTTP backendAddress/UDS, or use
            listenMode=http for the local target. Do not invent TLS-on-onion.
          '';

      users.groups.arti = {
        gid = 992;
      };
      users.users.arti = {
        isSystemUser = true;
        uid = 994;
        group = "arti";
        home = hs.stateDir;
        createHome = false;
        description = "Surmount Arti onion hidden service (shared migration daemon)";
      };

      environment.etc."surmount/arti.toml".text = artiConfigText;
      environment.etc."surmount/onion-site-nicknames.json".text = publicOnionNicknamesJson;
      environment.etc."surmount/arti-backend-target".text = ''
        nickname=${hs.nickname}
        backend=${proxyTarget}
        onionServiceStateDir=${hs.onionServiceStateDir}
        stateDir=${hs.stateDir}
        startDaemon=${if hs.startDaemon then "true" else "false"}
        acceptIncompleteOnionConfig=${if hs.acceptIncompleteOnionConfig then "true" else "false"}
        onionServiceCapable=${if onionServiceCapable then "true" else "false"}
        packageIsOnionServiceCapable=${if hs.packageIsOnionServiceCapable then "true" else "false"}
        packageClaimsOnionServiceCapable=${if packageClaimsOnionServiceCapable then "true" else "false"}
        publishStalwartAdmin=${if hs.publishStalwartAdmin then "true" else "false"}
        publishStalwartJmap=${if hs.publishStalwartJmap then "true" else "false"}
        package=${if pkg != null then pkg.pname or "arti" else "missing"}
        configKind=management-publish
        enablePow=${if hs.pow.enable then "true" else "false"}
        powRendQueueDepth=${toString hs.pow.rendQueueDepth}
        introRateLimit=${toString hs.introRateLimit.perSecond},${toString hs.introRateLimit.burst}
        vanguardsMode=${hs.vanguards.mode}
        packageClaimsHsPowFull=${if packageClaimsHsPowFull then "true" else "false"}
        publicOnionSiteCount=${toString (lib.length publicOnionSites)}
        publishedHostnamesDir=${publishedHostnamesDir}
      '';

      systemd.tmpfiles.rules = [
        "d ${hs.stateDir} 0750 arti arti -"
        "d ${hs.stateDir}/cache 0750 arti arti -"
        "d ${publishedHostnamesDir} 0750 arti arti -"
        "Z /var/lib/surmount/secrets/arti 0750 arti arti -"
        "Z ${hs.stateDir} 0750 arti arti -"
        "Z ${hs.onionServiceStateDir} 0750 arti arti -"
      ];

      systemd.services = {
        surmount-arti-hidden-service = mkIf hs.startDaemon {
          description = "Surmount Arti onion hidden service";
          wantedBy = [ "multi-user.target" ];
          after = [
            "systemd-tmpfiles-setup.service"
            "network-online.target"
          ];
          wants = [ "network-online.target" ];
          restartTriggers = [ config.environment.etc."surmount/arti.toml".source ];
          unitConfig = {
            ConditionPathIsDirectory = hs.onionServiceStateDir;
            StartLimitIntervalSec = 300;
            StartLimitBurst = 5;
          };
          serviceConfig = {
            Type = "simple";
            User = "arti";
            Group = "arti";
            ExecStart = "${artiBin} proxy -c /etc/surmount/arti.toml";
            Restart = "on-failure";
            RestartSec = "5s";
            Nice = -18;
            SyslogIdentifier = "surmount-arti-hidden-service";
            StandardOutput = "journal";
            StandardError = "journal";
            Environment = [ "SURMOUNT_ARTI_REQUIRE_EXISTING_IDENTITY=1" ];
            ReadWritePaths = [
              hs.stateDir
              hs.onionServiceStateDir
            ];
            NoNewPrivileges = true;
            PrivateTmp = true;
            ProtectSystem = "strict";
            ProtectHome = true;
            RestrictAddressFamilies = [
              "AF_INET"
              "AF_INET6"
              "AF_UNIX"
            ];
            SystemCallArchitectures = "native";
          };
        };

        surmount-arti-status = {
          description = "Surmount Arti onion address status";
          wantedBy = [ "multi-user.target" ];
          after = [
            "systemd-tmpfiles-setup.service"
          ]
          ++ optionals hs.startDaemon [ "surmount-arti-hidden-service.service" ];
          serviceConfig = {
            Type = "oneshot";
            User = "arti";
            Group = "arti";
            ExecStart = "${artiBin} hss -c /etc/surmount/arti.toml --nickname ${hs.nickname} onion-address --generate no";
            StandardOutput = "journal";
            StandardError = "journal";
            SyslogIdentifier = "surmount-arti-status";
          };
        };
      }
      // legacyPublishUnits;
    })

    (mkIf isolated.enable {
      assertions = [
        {
          assertion = !isolated.startDaemons || pkg != null;
          message = ''
            surmount.arti.startDaemons is true but no Arti package is available.
            Set surmount.arti.package or provide pkgs.artiOnionService.
          '';
        }
        {
          assertion = !isolated.startDaemons || onionServiceCapable;
          message = ''
            surmount.arti.startDaemons is true but the selected arti package is
            not marked onion-service capable.
          '';
        }
        {
          assertion = !powNeedsClaim || packageClaimsHsPowFull;
          message = ''
            An isolated onion has pow.enable but the selected arti package does
            not claim hs-pow-full.
          '';
        }
        {
          assertion = restrictedEnabled == { } || packageClaimsRestrictedDiscovery || !isolated.startDaemons;
          message = ''
            A restricted-discovery onion is enabled but the selected arti
            package lacks passthru.surmountRestrictedDiscovery.
          '';
        }
        {
          assertion = !isolated.startDaemons || onionKeysPkg != null;
          message = ''
            surmount.arti.startDaemons is true but surmount-onion-keys is
            missing. Isolated ExecStart is that binary's run command, not a
            shell helper, so a missing identity fails the unit without minting
            a key.
          '';
        }
        {
          assertion = nameCharsetOk;
          message = ''
            Each isolated Arti service name must be lowercase [a-z0-9-], start
            with a letter, and be at most 24 characters (Linux user arti-<name>).
          '';
        }
        {
          assertion = uniqueIndexes;
          message = "surmount.arti.services indexes must be unique in 1..200.";
        }
        {
          assertion = uniqueNicknames;
          message = "surmount.arti.services nicknames must be unique.";
        }
        {
          assertion = lib.all uniquePortsInService enabledList;
          message = "Each isolated Arti service must declare unique listener ports.";
        }
        {
          assertion = restrictedClientsOk;
          message = ''
            Restricted-discovery onions (management-admin, replication, probes)
            require a non-empty authorizedClients map of descriptor:x25519 keys.
            Empty client lists fail evaluation. Never fall back to public discovery.
          '';
        }
        {
          assertion = expectedOnionOk;
          message = ''
            identity.mode existing and migrate-local require identity.expectedOnion
            when startDaemons is true. systemd never generates a missing identity.
          '';
        }
        {
          assertion = artiHardening.durableIdentityPathOk isolated.publicDirectory;
          message = "surmount.arti.publicDirectory must be a durable host path, not /run.";
        }
        {
          assertion = artiHardening.durableIdentityPathOk isolated.privateDirectory;
          message = "surmount.arti.privateDirectory must be a durable host path, not /run.";
        }
        {
          assertion = artiHardening.durableIdentityPathOk isolated.directorySigningKeyPath;
          message = "Directory-signing key path must be durable (not /run) and a host path.";
        }
        {
          assertion = lib.all (
            n: artiHardening.durableIdentityPathOk (artiHardening.isolatedPaths n).stateDir
          ) enabledNames;
          message = "Isolated Arti state directories must be durable host paths, not /run.";
        }
        {
          assertion = builtins.match "[A-Za-z0-9][A-Za-z0-9_-]*" hs.nickname != null;
          message = ''
            surmount.artiHiddenService.nickname must be a simple Arti HS nickname
            (start with alphanumeric; then alphanumeric, underscore, or hyphen).
          '';
        }
      ];

      users.users = isolatedUsers;
      users.groups = isolatedGroups;

      environment.etc = isolatedEtcFiles // {
        "surmount/arti-backend-target".text = isolatedBackendTarget;
        "surmount/onion-site-nicknames.json".text = publicOnionNicknamesJson;
      };

      systemd.tmpfiles.rules = isolatedTmpfiles;

      systemd.services = isolatedUnits // clientUnits // directoryUnit;

      systemd.timers = directoryTimer;

      networking.nftables.enable = mkDefault true;
      networking.nftables.tables.surmount-arti-hs = mkIf (enabledServices != { }) {
        family = "inet";
        content = artiHardening.nftablesOutputContent enabledServices;
      };
    })
  ];
}
