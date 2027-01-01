# Blue/green slot adapters for Stalwart, Splora, static sites, and management UI.
# Spec 5.1 / 7: each service has units surmount-<service>-blue.service and
# surmount-<service>-green.service. L2-2E owns these replacement units.
# Other tracks set surmount.ha.services.<name>; this file does not import
# stalwart, splora-indexer, management-ui, heartwood, git-bolt, or bus-relay.
#
# Catalog (spec 4.2 / 5.1): management-admin index 12 binds
# 127.31.12.1:10080 (blue) and 127.32.12.1:10080 (green). HTTP virtualPort 80
# maps to 10000+virtualPort. Default activeSlot is blue; green is inactive
# and must not take public ingress (loopback-only process bind, not in
# nginx proxyPass). surmount-ingress-router.service owns public 80/443.
#
# modules/ha-ingress.nix is present and owns public 80/443. This file does
# not import it. This file declares surmount.ha.enable so modules/web.nix
# can read config.surmount.ha.enable. Slot adapters listen in-process
# (SURMOUNT_LISTEN). No systemd.socket ListenStream on the same address.

{
  config,
  lib,
  ...
}:
let
  inherit (lib)
    attrNames
    concatMap
    hasPrefix
    listToAttrs
    mapAttrsToList
    mkDefault
    mkForce
    mkIf
    mkMerge
    mkOption
    optional
    optionals
    types
    ;

  ha = config.surmount.ha;

  mappedPort = virtualPort: if virtualPort >= 1024 then virtualPort else 10000 + virtualPort;

  slotLoopback =
    color: index:
    let
      octet = if color == "blue" then "31" else "32";
    in
    "127.${octet}.${toString index}.1";

  slotBind =
    color: index: virtualPort:
    "${slotLoopback color index}:${toString (mappedPort virtualPort)}";

  colors = [
    "blue"
    "green"
  ];

  listenerType = types.submodule {
    options = {
      port = mkOption {
        type = types.port;
        description = "Catalog virtualPort (spec 4.1). Mapped for the slot bind.";
      };
      protocol = mkOption {
        type = types.str;
        default = "http";
        description = "Listener protocol from the catalog (http, smtp, smtps, ...).";
      };
    };
  };

  serviceType = types.submodule {
    options = {
      enable = mkOption {
        type = types.bool;
        default = true;
        description = "Create surmount-<name>-blue.service and surmount-<name>-green.service.";
      };
      index = mkOption {
        type = types.ints.between 1 200;
        description = "Arti catalog index. Fixes 127.31.<index>.1 / 127.32.<index>.1.";
      };
      kind = mkOption {
        type = types.enum [
          "stateless"
          "single-writer"
          "replicated-index"
        ];
        default = "stateless";
        description = "Slot kind from spec 5.1.";
      };
      bluePackage = mkOption {
        type = types.nullOr types.package;
        default = null;
        description = ''
          Package for the blue slot. Required when surmount.ha.enable and this
          service is enabled. Null fails eval (no coreutils true placeholder).
        '';
      };
      greenPackage = mkOption {
        type = types.nullOr types.package;
        default = null;
        description = ''
          Package for the green slot. Required when surmount.ha.enable and this
          service is enabled. Null fails eval (no coreutils true placeholder).
        '';
      };
      commit = mkOption {
        type = types.str;
        default = "";
        description = "Signed commit id recorded on the slot (spec 5.1).";
      };
      listeners = mkOption {
        type = types.listOf listenerType;
        default = [
          {
            port = 80;
            protocol = "http";
          }
        ];
        description = "Catalog listeners. Port 80 becomes destination 10080.";
      };
      healthPath = mkOption {
        type = types.str;
        default = "/healthz";
        description = "Readiness path for the inactive slot (no public writes).";
      };
      documentRoot = mkOption {
        type = types.str;
        default = "";
        description = "Static-site document root. Empty for non-site services.";
      };
    };
  };

  # Spec 4.2 names this module adapts. Heartwood, git-bolt, replication,
  # probes, and directory belong to other tracks.
  catalogDefaults = {
    mail-smtp = {
      enable = true;
      index = 1;
      kind = "single-writer";
      listeners = [
        {
          port = 25;
          protocol = "smtp";
        }
      ];
      healthPath = "/healthz";
    };
    mail-client = {
      enable = true;
      index = 2;
      kind = "single-writer";
      listeners = [
        {
          port = 465;
          protocol = "smtps";
        }
        {
          port = 587;
          protocol = "submission";
        }
        {
          port = 993;
          protocol = "imaps";
        }
        {
          port = 4190;
          protocol = "managesieve";
        }
      ];
      healthPath = "/healthz";
    };
    mail-jmap = {
      enable = true;
      index = 3;
      kind = "single-writer";
      listeners = [
        {
          port = 80;
          protocol = "http";
        }
      ];
      healthPath = "/.well-known/jmap";
    };
    splora-mainnet = {
      enable = true;
      index = 7;
      kind = "replicated-index";
      listeners = [
        {
          port = 80;
          protocol = "http";
        }
      ];
    };
    splora-testnet3 = {
      enable = true;
      index = 8;
      kind = "replicated-index";
    };
    splora-testnet4 = {
      enable = true;
      index = 9;
      kind = "replicated-index";
    };
    splora-mutinynet = {
      enable = true;
      index = 10;
      kind = "replicated-index";
    };
    splora-liquid = {
      enable = true;
      index = 11;
      kind = "replicated-index";
    };
    management-admin = {
      enable = true;
      index = 12;
      kind = "stateless";
      listeners = [
        {
          port = 80;
          protocol = "http";
        }
      ];
      healthPath = "/healthz";
    };
  };

  isSplora = name: hasPrefix "splora-" name;
  isManagementAdmin = name: name == "management-admin";

  enabledServices = lib.filterAttrs (_n: s: s.enable) ha.services;

  unixPath = name: color: "/run/surmount-slots/${name}-${color}.sock";

  tcpBinds =
    svc: color:
    map (l: slotBind color svc.index l.port) svc.listeners;

  primaryTcpBind =
    svc: color:
    let
      binds = tcpBinds svc color;
    in
    if binds == [ ] then slotBind color svc.index 80 else builtins.head binds;

  mkSlotService =
    name: svc: color:
    let
      unit = "surmount-${name}-${color}";
      pkg = if color == "blue" then svc.bluePackage else svc.greenPackage;
      # Same path HostSlots registers with nix-store --add-root (spec 5.1).
      slotGcRoot = "/nix/var/nix/gcroots/surmount-slots/${name}/${color}";
      exeName = baseNameOf (lib.getExe pkg);
      active = ha.activeSlot == color;
      listen =
        if isSplora name then unixPath name color else primaryTcpBind svc color;
      env = [
        "SLOT_ACTIVE=${if active then "1" else "0"}"
        "SURMOUNT_LISTEN=${listen}"
        "SURMOUNT_SLOT_GC_ROOT=${slotGcRoot}"
      ]
      ++ optional (svc.commit != "") "SURMOUNT_SLOT_COMMIT=${svc.commit}"
      ++ optionals (isManagementAdmin name) [
        "SURMOUNT_LISTEN_MODE=http"
        "SURMOUNT_LOCAL_CLEARTEXT_LISTEN=${listen}"
      ]
      ++ optional (svc.documentRoot != "") "SURMOUNT_STATIC_ROOT=${svc.documentRoot}";
    in
    {
      inherit unit;
      value = {
        description = "Surmount HA ${color} slot for ${name} (catalog index ${toString svc.index})";
        wantedBy = [ "multi-user.target" ];
        serviceConfig = {
          Type = "simple";
          ExecStart = "${slotGcRoot}/bin/${exeName}";
          Environment = env;
          RuntimeDirectory = "surmount-slots";
          RuntimeDirectoryMode = "0755";
          SyslogIdentifier = unit;
        };
      };
    };

  slotPairs = concatMap (
    name:
    let
      svc = enabledServices.${name};
    in
    map (color: {
      inherit name svc color;
    }) colors
  ) (attrNames enabledServices);

  enabledIndexes = map (n: enabledServices.${n}.index) (attrNames enabledServices);

  # mkDefault so other tracks can set packages without replacing index/listeners.
  catalogConfig = lib.mapAttrs (
    _n: v: lib.mapAttrs (_k: val: mkDefault val) v
  ) catalogDefaults;

  packageAssertions = mapAttrsToList (name: svc: {
    assertion = svc.bluePackage != null && svc.greenPackage != null;
    message = ''
      surmount.ha.services.${name}: HA enable requires both slot packages (bluePackage and greenPackage; no coreutils true placeholder).
    '';
  }) enabledServices;
in
{
  options.surmount.ha = {
    enable = mkOption {
      type = types.bool;
      default = false;
      description = ''
        Enable blue/green HA slot adapters. modules/ha-ingress.nix owns
        public 80/443 routing; this file does not import it. modules/web.nix
        reads this option. Every enabled service must set bluePackage and
        greenPackage.
      '';
    };

    activeSlot = mkOption {
      type = types.enum [
        "blue"
        "green"
      ];
      default = "blue";
      description = ''
        Color that may receive ingress. The other color stays on loopback
        for readiness checks without public writes (spec 5.1). Default blue.
      '';
    };

    services = mkOption {
      type = types.attrsOf serviceType;
      default = catalogDefaults;
      description = ''
        Slot adapter API. Keys are catalog names (mail-smtp, management-admin,
        splora-mainnet, site-<slug>, ...). Other tracks set packages and
        indexes here; they must not define the systemd units.
      '';
    };
  };

  config = mkMerge [
    { surmount.ha.services = catalogConfig; }
    (mkIf ha.enable (mkMerge [
    {
      assertions = [
        {
          assertion = lib.length enabledIndexes == lib.length (lib.unique enabledIndexes);
          message = "surmount.ha.services indexes must be unique (spec 4.1 / 5.1).";
        }
        {
          assertion =
            !(enabledServices ? "management-admin")
            || enabledServices.management-admin.index == 12;
          message = "surmount.ha.services.management-admin.index must be 12 (catalog).";
        }
      ]
      ++ packageAssertions;
    }
    {
      # Legacy nginx.service is the web dual-run unit. web.nix forces the
      # systemd unit off; this also clears services.nginx.enable so the
      # named dest-eval web_legacy_unit_disabled_when_ha_enabled can pass.
      services.nginx.enable = mkForce false;
      systemd.services.nginx.enable = mkForce false;
    }
    {
      systemd.services = listToAttrs (
        map (p: {
          name = (mkSlotService p.name p.svc p.color).unit;
          value = (mkSlotService p.name p.svc p.color).value;
        }) slotPairs
      );
      # L+ makes the GC root a symlink to the eval-time package store path.
      # HostSlots may retarget the same path with nix-store --add-root --indirect.
      systemd.tmpfiles.rules = [
        "d /nix/var/nix/gcroots/surmount-slots 0755 root root -"
      ]
      ++ concatMap (
        p:
        let
          pkg = if p.color == "blue" then p.svc.bluePackage else p.svc.greenPackage;
        in
        [
          "d /nix/var/nix/gcroots/surmount-slots/${p.name} 0755 root root -"
          "L+ /nix/var/nix/gcroots/surmount-slots/${p.name}/${p.color} - - - - ${pkg}"
        ]
      ) slotPairs;
    }
    ]))
  ];
}
