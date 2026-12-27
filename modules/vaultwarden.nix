# Surmount domain C: Vaultwarden human / org password vault.
#
# Wraps stock nixpkgs services.vaultwarden. Default remains disabled.
# When surmount.vaultwarden.enable is true, require PostgreSQL (T2 owns
# the database; configurePostgres stays false). DATABASE_URL comes from
# a host EnvironmentFile only and never from services.vaultwarden.config
# (that file is stored in the Nix store). Per-host token signing keys:
# each host keeps its own rsa_key; never copy rsa_key between hosts;
# publish both public keys on both hosts. User vault contents stay
# client-side encrypted.
#
# Not: deploy-secret activation feed for other units; Bitwarden Secrets
# Manager API (VW is password-manager API only; Q-SEC-SM-* stay open);
# nginx product edge; public open registration.
#
# Data path (stateVersion >= 24.11): /var/lib/vaultwarden (stock StateDirectory).
# Admin token example path (comments only): /var/lib/surmount/secrets/vaultwarden/admin.env
# Database URL example path (comments only): /var/lib/surmount/secrets/vaultwarden/database.env
# Per-host rsa_key example: /var/lib/surmount/secrets/vaultwarden/surmount-1/rsa_key
# Install material with nix run .#secrets-install-host (domain B). See docs/SECRETS.md.
# Package pin: nix/packages/vaultwarden.nix (L2-REG enrolls; dbBackend postgresql).

{
  config,
  lib,
  ...
}:
let
  cfg = config.surmount;
  vw = cfg.vaultwarden;
  hostPaths = import ./lib/host-paths.nix { inherit lib; };
  inherit (lib)
    mkIf
    mkOption
    types
    ;

  vwOn = cfg.enable && vw.enable;

  # Stock data dir for stateVersion >= 24.11 (host channel 26.05).
  dataDir = "/var/lib/vaultwarden";
  sharedRsaKey = "${dataDir}/rsa_key";
  sharedRsaKeyPem = "${dataDir}/rsa_key.pem";

  # Stock nixpkgs writes services.vaultwarden.config to a world-readable store
  # EnvironmentFile (vaultwarden.env). Secret-bearing keys must never land there;
  # use host environmentFile (adminTokenEnvFile / databaseUrlEnvFile) only.
  forbiddenStoreConfigKeys = [
    "ADMIN_TOKEN"
    "SMTP_PASSWORD"
    "DATABASE_URL"
    "YUBICO_SECRET_KEY"
    "HIBP_API_KEY"
    "PUSH_INSTALLATION_KEY"
    "SSO_CLIENT_SECRET"
  ];

  extraConfigKeys = builtins.attrNames vw.extraConfig;
  forbiddenInExtraConfig = builtins.filter (
    k: builtins.elem k forbiddenStoreConfigKeys
  ) extraConfigKeys;

  # Final stock config after merge (includes host mkForce / other modules).
  finalVwConfig = config.services.vaultwarden.config or { };
  forbiddenInFinal = builtins.filter (
    k: finalVwConfig ? ${k} && finalVwConfig.${k} != null
  ) forbiddenStoreConfigKeys;

  # Private listen default: only 127.0.0.1 / ::1 unless operator opts out.
  rocketIsLoopback = vw.rocketAddress == "127.0.0.1" || vw.rocketAddress == "::1";
  rocketListenOk = rocketIsLoopback || vw.allowNonLoopbackListen;

  privateKeyInStore = lib.hasPrefix "/nix/store/" vw.tokenSigningPrivateKeyPath;
  privateKeyIsShared =
    vw.tokenSigningPrivateKeyPath == sharedRsaKey
    || vw.tokenSigningPrivateKeyPath == sharedRsaKeyPem
    || lib.hasPrefix (sharedRsaKey + ".") vw.tokenSigningPrivateKeyPath;

  pubKeysJson = builtins.toJSON vw.tokenSigningPublicKeys;
  pubKeysBlob = lib.toLower pubKeysJson;
  pubKeysLookPrivate =
    lib.hasInfix "begin private" pubKeysBlob || lib.hasInfix "private key" pubKeysBlob;

  envFiles = [ vw.adminTokenEnvFile ] ++ lib.optional (vw.databaseUrlEnvFile != "") vw.databaseUrlEnvFile;

  conditionPaths =
    [ vw.adminTokenEnvFile ]
    ++ lib.optional (vw.databaseUrlEnvFile != "") vw.databaseUrlEnvFile
    ++ lib.optional (vw.tokenSigningPrivateKeyPath != "") vw.tokenSigningPrivateKeyPath;

  tokenEnv = lib.optionalAttrs (vw.tokenSigningPrivateKeyPath != "") {
    RSA_KEY_FILENAME = vw.tokenSigningPrivateKeyPath;
  }
  // lib.optionalAttrs (vw.tokenSigningKeyId != "") {
    SURMOUNT_TOKEN_KEY_ID = vw.tokenSigningKeyId;
  }
  // {
    SURMOUNT_CARBONADO_ROOT = "/var/lib/vaultwarden/carbonado";
    SURMOUNT_CARBONADO_MASTER_FILE = "/var/lib/vaultwarden/carbonado-master";
  };
in
{
  options.surmount.vaultwarden = {
    databaseUrlEnvFile = mkOption {
      type = types.str;
      default = "";
      example = "/var/lib/surmount/secrets/vaultwarden/database.env";
      description = ''
        Host path to a systemd EnvironmentFile that sets DATABASE_URL=...
        (KEY=value lines; mode 0600; never in git). Required non-empty when
        enable is true (eval assertion). Never put DATABASE_URL in
        extraConfig or services.vaultwarden.config (store-bound). T2 owns
        PostgreSQL. configurePostgres stays false.
      '';
    };

    tokenSigningKeyId = mkOption {
      type = types.str;
      default = "";
      example = "surmount-1";
      description = ''
        Key ID for this host's Vaultwarden token-signing key (fork env
        SURMOUNT_TOKEN_KEY_ID). Required non-empty when enable is true.
        Each host has its own id. Do not reuse one rsa_key on both hosts.
      '';
    };

    tokenSigningPrivateKeyPath = mkOption {
      type = types.str;
      default = "";
      example = "/var/lib/surmount/secrets/vaultwarden/surmount-1/rsa_key";
      description = ''
        Host path to this machine's token-signing private key (RSA_KEY_FILENAME).
        Required when enable is true. Must not be under /nix/store. Must not
        be ${dataDir}/rsa_key (the shared data-dir key). Never copy rsa_key
        between hosts. Host private keys never move.
      '';
    };

    tokenSigningPublicKeys = mkOption {
      type = types.attrsOf types.str;
      default = { };
      example = {
        surmount-1 = "surmount-1-token-public-placeholder";
        surmount-2 = "surmount-2-token-public-placeholder";
      };
      description = ''
        Public token-signing keys for every host, keyed by tokenSigningKeyId.
        Written to /etc/surmount/vaultwarden-token-public-keys.json (public
        material only). Must include this host's id. Must not contain private
        key PEM. Both hosts get both public keys so tokens verify on failover.
      '';
    };
  };

  config = mkIf vwOn {
    assertions = [
      {
        assertion = vw.adminTokenEnvFile != "";
        message = ''
          surmount.vaultwarden.enable is true but adminTokenEnvFile is empty.
          Point it at a host EnvironmentFile that sets ADMIN_TOKEN=... under
          e.g. /var/lib/surmount/secrets/vaultwarden/admin.env (never in git).
          Install via nix run .#secrets-install-host. See docs/SECRETS.md.
        '';
      }
      {
        assertion = hostPaths.optionalStrictHostPath vw.adminTokenEnvFile;
        message = ''
          surmount.vaultwarden.adminTokenEnvFile must be empty or a strict
          absolute host path (/[A-Za-z0-9._/-]+, no metacharacters).
        '';
      }
      {
        assertion = vw.dbBackend == "postgresql";
        message = ''
          When surmount.vaultwarden.enable is true, dbBackend must be postgresql
          (T2 owns the database; Heartwood spec 7.6 / T10). SQLite and mysql
          are refused after cutover. Got: ${vw.dbBackend}.
        '';
      }
      {
        assertion = !config.services.vaultwarden.configurePostgres;
        message = ''
          surmount.vaultwarden refuses services.vaultwarden.configurePostgres.
          T2 owns PostgreSQL. Supply DATABASE_URL only via databaseUrlEnvFile
          (host EnvironmentFile), never via services.vaultwarden.config.
        '';
      }
      {
        assertion = vw.databaseUrlEnvFile != "";
        message = ''
          surmount.vaultwarden.enable is true but databaseUrlEnvFile is empty.
          Point it at a host EnvironmentFile that sets DATABASE_URL=... under
          e.g. /var/lib/surmount/secrets/vaultwarden/database.env (never in git).
          Never put DATABASE_URL in extraConfig (Nix store).
        '';
      }
      {
        assertion = hostPaths.optionalStrictHostPath vw.databaseUrlEnvFile;
        message = ''
          surmount.vaultwarden.databaseUrlEnvFile must be empty or a strict
          absolute host path (/[A-Za-z0-9._/-]+, no metacharacters).
        '';
      }
      {
        assertion = !(lib.hasPrefix "/nix/store/" vw.databaseUrlEnvFile);
        message = ''
          surmount.vaultwarden.databaseUrlEnvFile must not be under /nix/store.
          DATABASE_URL never belongs in the Nix store.
        '';
      }
      {
        assertion = !config.services.vaultwarden.configureNginx;
        message = ''
          surmount.vaultwarden refuses services.vaultwarden.configureNginx.
          Product edge is Axum-first; nginx is transitional-to-delete. Keep VW
          on loopback and expose later via operator tunnel / onion / future
          edge link only (management UI SURMOUNT_VAULTWARDEN_URL).
        '';
      }
      {
        assertion = forbiddenInExtraConfig == [ ];
        message = ''
          surmount.vaultwarden.extraConfig must not set secret-bearing keys
          (they land in the Nix store vaultwarden.env). Refused: ${lib.concatStringsSep ", " forbiddenInExtraConfig}.
          Put ADMIN_TOKEN / SMTP_PASSWORD / DATABASE_URL / similar only in a host
          EnvironmentFile (adminTokenEnvFile, databaseUrlEnvFile, or
          services.vaultwarden.environmentFile). See docs/SECRETS.md.
        '';
      }
      {
        assertion = forbiddenInFinal == [ ];
        message = ''
          services.vaultwarden.config must not set secret-bearing keys
          (stock module writes them to a world-readable store EnvironmentFile).
          Refused: ${lib.concatStringsSep ", " forbiddenInFinal}.
          Use host EnvironmentFile paths only (never inline secrets in Nix config).
        '';
      }
      {
        assertion = rocketListenOk;
        message = ''
          surmount.vaultwarden.rocketAddress must be loopback (127.0.0.1 or ::1)
          unless allowNonLoopbackListen = true. Got: ${vw.rocketAddress}.
          Private single-VPS default is intentional; public bind is operator
          escape only (tunnel / onion / deliberate exposure).
        '';
      }
      {
        assertion = vw.tokenSigningKeyId != "";
        message = ''
          surmount.vaultwarden.enable is true but tokenSigningKeyId is empty.
          Set a per-host id (for example surmount-1). Never share one rsa_key.
        '';
      }
      {
        assertion = vw.tokenSigningPrivateKeyPath != "";
        message = ''
          surmount.vaultwarden.enable is true but tokenSigningPrivateKeyPath is
          empty. Point it at this host's rsa_key under
          /var/lib/surmount/secrets/vaultwarden/<host>/rsa_key. Never copy
          rsa_key between hosts.
        '';
      }
      {
        assertion = hostPaths.optionalStrictHostPath vw.tokenSigningPrivateKeyPath;
        message = ''
          surmount.vaultwarden.tokenSigningPrivateKeyPath must be empty or a
          strict absolute host path (/[A-Za-z0-9._/-]+, no metacharacters).
        '';
      }
      {
        assertion = !privateKeyInStore;
        message = ''
          surmount.vaultwarden.tokenSigningPrivateKeyPath must not be under
          /nix/store. Host private keys never move into the store.
        '';
      }
      {
        assertion = !privateKeyIsShared;
        message = ''
          surmount.vaultwarden.tokenSigningPrivateKeyPath must not be the shared
          data-dir rsa_key (${sharedRsaKey}). Never copy rsa_key between hosts.
          Each host keeps its own private key under
          /var/lib/surmount/secrets/vaultwarden/<host>/rsa_key.
        '';
      }
      {
        assertion = builtins.hasAttr vw.tokenSigningKeyId vw.tokenSigningPublicKeys;
        message = ''
          surmount.vaultwarden.tokenSigningPublicKeys must include this host's
          tokenSigningKeyId (${vw.tokenSigningKeyId}) so both hosts can verify
          tokens. Publish both public keys on both hosts. Never put private
          keys in this attrset.
        '';
      }
      {
        assertion = !pubKeysLookPrivate;
        message = ''
          surmount.vaultwarden.tokenSigningPublicKeys must not contain private
          key PEM. Publish public keys only. Host private keys stay local.
        '';
      }
    ];

    # PostgreSQL backend; T2 owns the server; private listen; no public signup.
    services.vaultwarden = {
      enable = true;
      dbBackend = vw.dbBackend;
      # EnvironmentFile list: host-only ADMIN_TOKEN and DATABASE_URL.
      environmentFile = envFiles;
      configureNginx = false;
      configurePostgres = lib.mkForce false;
      # Merge order: base // domain // extraConfig // forced private knobs.
      # Force SIGNUPS_ALLOWED false and ROCKET_* from Surmount options after
      # extraConfig so public open registration / world bind cannot slip in
      # via extraConfig without deliberate option + allowNonLoopbackListen.
      # Never set DATABASE_URL here.
      config =
        let
          # When path proxy is on and domain is empty, align DOMAIN with public subpath.
          proxyDomain =
            if cfg.managementUi.vaultwardenProxyEnable && vw.domain == "" then
              let
                p =
                  if lib.hasPrefix "/" cfg.managementUi.vaultwardenProxyPrefix then
                    lib.removeSuffix "/" cfg.managementUi.vaultwardenProxyPrefix
                  else
                    "/${lib.removeSuffix "/" cfg.managementUi.vaultwardenProxyPrefix}";
              in
              "https://${cfg.servicesHostname}${p}"
            else
              "";
          domainValue = if vw.domain != "" then vw.domain else proxyDomain;
        in
        {
          SIGNUPS_VERIFY = false;
          # stdout -> journald (unit StandardOutput). Never LOG_FILE (world-readable
          # store/state risk). Never ADMIN_TOKEN or DATABASE_URL here.
          LOG_LEVEL = "info";
          EXTENDED_LOGGING = true;
        }
        // lib.optionalAttrs (domainValue != "") { DOMAIN = domainValue; }
        // vw.extraConfig
        // {
          SIGNUPS_ALLOWED = false;
          ROCKET_ADDRESS = vw.rocketAddress;
          ROCKET_PORT = vw.rocketPort;
        };
    };

    # Gate unit start on admin token, database URL env, and per-host rsa_key
    # (missing = inactive, not thrash).
    systemd.services.vaultwarden = {
      environment = tokenEnv;
      unitConfig = {
        ConditionPathExists = conditionPaths;
        StartLimitIntervalSec = 300;
        StartLimitBurst = 5;
      };
      serviceConfig = {
        # Align restart with other Surmount units (stock is Restart=always).
        Restart = lib.mkDefault "on-failure";
        RestartSec = lib.mkDefault "5s";
        # LOG_LEVEL stays info. debug and trace can include request secrets.
        # EXTENDED_LOGGING already records URI and status. No LOG_FILE.
        SyslogIdentifier = "vaultwarden";
        StandardOutput = "journal";
        StandardError = "journal";
        LogRateLimitIntervalSec = "30s";
        LogRateLimitBurst = 50000;
      };
    };

    # Public token-signing keys only (never private PEM).
    environment.etc."surmount/vaultwarden-token-public-keys.json".text = pubKeysJson;

    # Document data path for operators (activation does not create secrets).
    environment.etc."surmount/vaultwarden-notes".text = ''
      # Surmount Vaultwarden (domain C human vault) -- generated notes
      # Data directory: ${dataDir}
      # Admin EnvironmentFile: ${vw.adminTokenEnvFile}
      # Database EnvironmentFile: ${vw.databaseUrlEnvFile}
      # Token signing key id: ${vw.tokenSigningKeyId}
      # Token signing private key: ${vw.tokenSigningPrivateKeyPath}
      # Token signing public keys: /etc/surmount/vaultwarden-token-public-keys.json
      # Carbonado root: /var/lib/vaultwarden/carbonado (SURMOUNT_CARBONADO_ROOT)
      # Carbonado master file: /var/lib/vaultwarden/carbonado-master (SURMOUNT_CARBONADO_MASTER_FILE)
      # Never put SURMOUNT_CARBONADO_MASTER hex in this module or the Nix store.
      # Rocket: ${vw.rocketAddress}:${toString vw.rocketPort}
      # Signups: disabled (SIGNUPS_ALLOWED=false)
      # Backend: postgresql (T2 owns the database; configurePostgres stays false)
      # Never put ADMIN_TOKEN, DATABASE_URL, or vault items in the public git tree.
      # Never put secret keys in surmount.vaultwarden.extraConfig (store-bound).
      # Never copy rsa_key between hosts. Host private keys never move.
      # Backup: include ${dataDir} in restic paths when live (docs/OPS.md).
      # Not Bitwarden Secrets Manager; not deploy-secret activation for other units.
    '';
  };
}
