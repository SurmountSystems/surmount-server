# Per-host DNS-01 TLS, DKIM, and Surmount DNS service.
#
# Each host generates its own keys. Private keys stay on this machine.
# Paths are quoted host strings, never Nix path literals of secret files,
# never git, never /nix/store. No API tokens in this module.
#
# L2-REG imports this file and overlays pkgs.surmount-host-identity.
# 2c-3 owns crates/surmount-ha-dns; this module only starts that binary
# when surmount.haCertificates.dns.enable is true and dns.package is set.

{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.surmount.haCertificates;
  inherit (lib)
    mkEnableOption
    mkIf
    mkMerge
    mkOption
    types
    ;

  hostPaths = import ./lib/host-paths.nix { inherit lib; };

  secretsRoot = cfg.secretsRoot;
  node = cfg.node;

  storePrefix =
    p: lib.hasPrefix "${builtins.storeDir}/" (toString p) || lib.hasPrefix "/nix/store/" (toString p);

  tlsDir = "${secretsRoot}/tls/${node}";
  dkimDir = "${secretsRoot}/dkim/${node}";
  acmeDir = "${secretsRoot}/acme/${node}";
  dnssecDir = "${secretsRoot}/dnssec/${node}";

  edgeKey = "${tlsDir}/edge-key.pem";
  mailKey = "${tlsDir}/mail-key.pem";
  edgeCert = "${tlsDir}/edge-cert.pem";
  mailCert = "${tlsDir}/mail-cert.pem";
  publicJson = "${tlsDir}/public.json";
  acmeAccountKey = "${acmeDir}/account-key.pem";

  pathList = [
    secretsRoot
    tlsDir
    dkimDir
    acmeDir
    dnssecDir
    edgeKey
    mailKey
    edgeCert
    mailCert
    publicJson
    acmeAccountKey
    cfg.dns.controlSocket
  ];

  hookOk = cfg.dns01HookPath == "" || hostPaths.strictHostPath cfg.dns01HookPath;
in
{
  options.surmount.haCertificates = {
    enable = mkEnableOption "Per-host DNS-01 TLS certificates and DKIM selectors";

    node = mkOption {
      type = types.enum [
        "surmount-1"
        "surmount-2"
        "surmount-witness"
      ];
      description = "This machine's HA node id. Keys are generated here and never copied.";
    };

    secretsRoot = mkOption {
      type = types.str;
      default = "/var/lib/surmount/secrets/ha";
      description = ''
        Host-local secret root for TLS, ACME, DKIM, and DNSSEC material.
        Quoted string only. Never a Nix path literal. Never git. Never /nix/store.
      '';
    };

    package = mkOption {
      type = types.package;
      default = pkgs.surmount-host-identity;
      defaultText = lib.literalExpression "pkgs.surmount-host-identity";
      description = "surmount-host-identity package. L2-REG overlays this.";
    };

    dns01HookPath = mkOption {
      type = types.str;
      default = "";
      description = ''
        Optional host path to a DNS-01 hook executable. Not an API token.
        Empty means the crate does not invoke a hook.
      '';
    };

    sharedNames = mkOption {
      type = types.listOf types.str;
      default = [
        "mail.surmount.systems"
        "services.surmount.systems"
        "surmount.systems"
      ];
      description = "Service names every host certificate must cover, plus this node's own name.";
    };

    dns = {
      enable = mkEnableOption "Surmount authoritative DNS service on this host";

      package = mkOption {
        type = types.nullOr types.package;
        default = null;
        description = "surmount-ha-dns package from 2c-3. Required when dns.enable is true.";
      };

      controlSocket = mkOption {
        type = types.str;
        default = "/run/surmount-ha-dns/control.sock";
        description = "Host control socket for epoch-verified DNS updates. Not a TSIG secret.";
      };
    };
  };

  config = mkIf cfg.enable (mkMerge [
    {
      assertions = [
        {
          assertion = hostPaths.strictHostPath secretsRoot;
          message = ''
            surmount.haCertificates.secretsRoot must be a strict absolute host
            path (/[A-Za-z0-9._/-]+, no ".." or "//").
          '';
        }
        {
          assertion = builtins.isString secretsRoot && !(builtins.isPath secretsRoot);
          message = ''
            surmount.haCertificates.secretsRoot must be a quoted string, not a
            Nix path literal. Secret files stay on the host.
          '';
        }
        {
          assertion = !storePrefix secretsRoot;
          message = ''
            surmount.haCertificates.secretsRoot must not be under /nix/store.
            TLS, DKIM, ACME, and DNSSEC private keys are host-local only.
          '';
        }
        {
          assertion = builtins.all (p: builtins.isString p && !storePrefix p) pathList;
          message = ''
            ha-certificates paths must be quoted host strings, not Nix path
            literals and not /nix/store paths.
          '';
        }
        {
          assertion = hookOk;
          message = ''
            surmount.haCertificates.dns01HookPath must be empty or a strict
            absolute host path. Do not put API tokens in this option.
          '';
        }
        {
          assertion = cfg.sharedNames != [ ];
          message = ''
            surmount.haCertificates.sharedNames must list the service names
            on the certificate.
          '';
        }
        {
          assertion = (!cfg.dns.enable) || (cfg.dns.package != null);
          message = ''
            surmount.haCertificates.dns.enable is true but dns.package is null.
            L2-REG must overlay pkgs.surmount-ha-dns (2c-3 crate).
          '';
        }
        {
          assertion = hostPaths.strictHostPath cfg.dns.controlSocket;
          message = ''
            surmount.haCertificates.dns.controlSocket must be a strict absolute
            host path.
          '';
        }
      ];

      systemd.tmpfiles.rules = [
        "d /var/lib/surmount 0755 root root -"
        "d /var/lib/surmount/secrets 0700 root root -"
        "d ${secretsRoot} 0700 root root -"
        "d ${secretsRoot}/tls 0700 root root -"
        "d ${tlsDir} 0700 root root -"
        "d ${secretsRoot}/dkim 0700 root root -"
        "d ${dkimDir} 0700 root root -"
        "d ${secretsRoot}/acme 0700 root root -"
        "d ${acmeDir} 0700 root root -"
        "d ${secretsRoot}/dnssec 0700 root root -"
        "d ${dnssecDir} 0700 root root -"
      ];

      systemd.services.surmount-host-identity = {
        description = "Generate this host's TLS, ACME, and DKIM keys (never copy private keys)";
        wantedBy = [ "multi-user.target" ];
        after = [
          "local-fs.target"
          "systemd-tmpfiles-setup.service"
        ];
        serviceConfig = {
          Type = "oneshot";
          RemainAfterExit = true;
          ExecStart = "${lib.getExe cfg.package} generate --node ${lib.escapeShellArg node} --secrets-root ${lib.escapeShellArg secretsRoot}";
          # Root so mode 0700 secret dirs are writable. The CLI prints public
          # JSON only.
          NoNewPrivileges = true;
          PrivateTmp = true;
          ProtectSystem = "strict";
          ReadWritePaths = [ secretsRoot ];
          ProtectKernelTunables = true;
          ProtectKernelModules = true;
          ProtectControlGroups = true;
          RestrictNamespaces = true;
          LockPersonality = true;
        };
      };
    }

    (mkIf cfg.dns.enable {
      systemd.services.surmount-ha-dns = {
        description = "Surmount authoritative DNS (per-host DNSSEC keys, no shared TSIG)";
        wantedBy = [ "multi-user.target" ];
        after = [
          "local-fs.target"
          "surmount-host-identity.service"
        ];
        requires = [ "surmount-host-identity.service" ];
        serviceConfig = {
          Type = "simple";
          ExecStart = "${lib.getExe cfg.dns.package} --control-sock ${lib.escapeShellArg cfg.dns.controlSocket}";
          NoNewPrivileges = true;
          PrivateTmp = true;
          ProtectSystem = "strict";
          ReadWritePaths = [
            secretsRoot
            "/run/surmount-ha-dns"
          ];
          ProtectKernelTunables = true;
          ProtectKernelModules = true;
          ProtectControlGroups = true;
          RestrictNamespaces = true;
          LockPersonality = true;
        };
      };

      systemd.tmpfiles.rules = [
        "d /run/surmount-ha-dns 0755 root root -"
      ];
    })
  ]);
}
