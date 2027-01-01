# Grok OSS session bus relay: the surmount-1 side of the elephant webhook.
#
# grok-oss on horizon runs `ssh surmount-1 surmount-bus-ingest` as the
# nixbuilder user (existing key) and writes one JSON event per line.
# surmount-bus-ingest validates each line and hands it to surmount-bus-relay
# over /run/surmount-bus-relay/ingest.sock. The socket unit makes that
# socket root:surmount-bus-ingest 0660, and nixbuilder is the only member
# of surmount-bus-ingest. The live datastore is PostgreSQL in the shared
# `surmount` database (schema `bus`: seen, events, dead, dynamic_routes),
# not a second engine and not Stalwart's data directory. Residual
# filesystem import of /var/lib/surmount-bus-relay/{queue,seen,dead} is
# not the live store. The relay dedupes on dedupe_key for 7 days, routes
# by session_id then session_title (then the optional Chief of Staff
# fallback, else log and drop), and POSTs the raw event with HMAC-SHA256
# (X-Grok-Oss-Signature, default LoadCredential webhook-key) for
# receivers that have not upgraded, plus per-host Ed25519. Horizon runs
# no daemon and holds no webhook or Ed25519 key.
#
# HMAC default: systemd LoadCredential webhook-key from the host-local
# file, root:root 0400, never in git or /nix/store. Place it with
# `surmount-bus-relay init-key --path`. Per-host Ed25519 is
# /var/lib/surmount/secrets/surmount-bus-relay.ed25519, generated on that
# host, never copied; place it with
# `surmount-bus-relay init-ed25519 --path`. No systemd oneshot writes
# HMAC or Ed25519 on enable. Per-route HMAC secrets are set through the
# admin socket (`route set-secret` / `--secret-stdin`), never argv and
# never dynamic-routes.json. systemd-tmpfiles creates /var/lib/surmount
# 0755 and /var/lib/surmount/secrets 0700 when enable is true
# (secrets.nix tmpfiles are 0755 and gated on surmount.enable, so they
# are not reused). Keys reach the relay only through systemd
# LoadCredential. They are listed in surmount.secrets.requiredHostPaths,
# and activation plus ExecStartPre run `surmount-bus-relay check-key-file`
# on each path, which fails closed on a missing file or a wrong owner,
# group, or mode. Dry-run uses bus_relay_key_preflight (and
# activation_secrets_preflight) with the same fail-closed gate for both
# the HMAC and Ed25519 key files on surmount-2 and mail-vps. Rotation:
# `surmount-bus-relay rotate-key` (docs/bus-relay.md).
#
# Routes hold webhook URLs, not secrets. Default off. Enable from private
# host-local after the key files are on the host.

{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.surmount;
  br = cfg.busRelay;
  relay = config.surmount.busRelay;
  inherit (lib)
    mkIf
    mkMerge
    mkOption
    types
    literalExpression
    ;

  hostPaths = import ./lib/host-paths.nix { inherit lib; };

  user = "surmount-bus-relay";
  ingestGroup = "surmount-bus-ingest";
  socketPath = "/run/surmount-bus-relay/ingest.sock";
  adminSocketPath = "/run/surmount-bus-relay/admin.sock";
  stateDirName = "surmount-bus-relay";
  credentialName = "webhook-key";
  ed25519CredentialName = "ed25519-key";
  relayBin = "${br.package}/bin/surmount-bus-relay";
  defaultDynamicRouteUrlPrefixes = [ "https://api2.cursor.sh/automations/webhook/" ];
  defaultPostgresTables = {
    seen = "bus.seen";
    events = "bus.events";
    dead = "bus.dead";
    dynamic_routes = "bus.dynamic_routes";
  };

  routeIsValid =
    r: (r.sessionId == null) != (r.sessionTitle == null) && lib.hasPrefix "https://" r.url;
  urlIsValid = url: lib.hasPrefix "https://" url && builtins.match ".*[[:space:]].*" url == null;
  keyInStore =
    lib.hasPrefix "${builtins.storeDir}/" br.keyFile || lib.hasPrefix "/nix/store/" br.keyFile;
  ed25519InStore =
    lib.hasPrefix "${builtins.storeDir}/" br.ed25519KeyFile
    || lib.hasPrefix "/nix/store/" br.ed25519KeyFile;

  # Plain JSON for `surmount-bus-relay serve --config`. No secret material:
  # HMAC and Ed25519 are named by credential, never inlined. Per-route
  # secrets are not in this file.
  generatedConfig = {
    routes = map (r: {
      session_id = r.sessionId;
      session_title = r.sessionTitle;
      inherit (r) url;
    }) br.routes;
    fallback_url = br.fallbackUrl;
    # Residual import path for old filesystem queue/seen/dead. Not the live store.
    state_dir = "/var/lib/${stateDirName}";
    key_credential = credentialName;
    ed25519_credential = ed25519CredentialName;
    datastore = "postgresql";
    postgres = {
      socket = br.postgresSocket;
      database = br.postgresDatabase;
      schema = br.postgresSchema;
      tables = defaultPostgresTables;
    };
    max_retry_ms = br.maxRetrySeconds * 1000;
    retry_base_ms = br.retryBaseSeconds * 1000;
    retry_cap_ms = br.retryCapSeconds * 1000;
    max_parallel_deliveries = br.maxParallelDeliveries;
    request_timeout_ms = br.requestTimeoutSeconds * 1000;
    dynamic_url_prefixes = br.dynamicRouteUrlPrefixes;
  };
  configFile = pkgs.writeText "surmount-bus-relay.json" (builtins.toJSON generatedConfig);

  # Strict charset (asserted below), so the path needs no quoting.
  keyCheck = "${relayBin} check-key-file --path ${br.keyFile}";
  ed25519Check = "${relayBin} check-key-file --path ${br.ed25519KeyFile}";

  routeType = types.submodule {
    options = {
      sessionId = mkOption {
        type = types.nullOr types.str;
        default = null;
        description = "Exact grok-oss session_id. Checked before every sessionTitle route.";
      };
      sessionTitle = mkOption {
        type = types.nullOr types.str;
        default = null;
        description = "Exact grok-oss session_title.";
      };
      url = mkOption {
        type = types.str;
        description = "Elephant webhook URL (https only). Not a secret.";
      };
    };
  };
in
{
  options.surmount.busRelay = {
    enable = mkOption {
      type = types.bool;
      default = false;
      description = ''
        Run surmount-bus-relay (socket-activated, PostgreSQL live store) and
        install surmount-bus-ingest for the ingest user. Fails closed at
        activation until keyFile and ed25519KeyFile exist as root:root 0400.
        Place HMAC with `surmount-bus-relay init-key --path`. Place Ed25519
        with `surmount-bus-relay init-ed25519 --path`. No systemd oneshot
        writes HMAC or Ed25519. Default false. Enable from private host-local
        after placing both keys on that host.
      '';
    };

    package = mkOption {
      type = types.package;
      default = pkgs.surmount-bus-relay;
      defaultText = literalExpression "pkgs.surmount-bus-relay";
      description = "Package with bin/surmount-bus-relay and bin/surmount-bus-ingest.";
    };

    keyFile = mkOption {
      type = types.str;
      default = "${cfg.secrets.durableMaterialDir}/surmount-bus-relay.webhook.sec";
      defaultText = literalExpression ''"''${config.surmount.secrets.durableMaterialDir}/surmount-bus-relay.webhook.sec"'';
      description = ''
        Host-local signing key file, root:root 0400. A string, never a Nix
        path (a path literal would be copied into /nix/store). Strict
        charset /[A-Za-z0-9._/-]+. Store paths are refused at eval time.
        Delivered to the unit only through LoadCredential webhook-key
        (the default HMAC credential for receivers that have not upgraded).
      '';
    };

    ed25519KeyFile = mkOption {
      type = types.str;
      default = "${cfg.secrets.durableMaterialDir}/surmount-bus-relay.ed25519";
      defaultText = literalExpression ''"''${config.surmount.secrets.durableMaterialDir}/surmount-bus-relay.ed25519"'';
      description = ''
        Per-host Ed25519 signing key, root:root 0400. Generate it on that
        host with `surmount-bus-relay init-ed25519 --path`. Never copy it
        between hosts. A string, never a Nix path. Store paths are refused
        at eval time. Delivered only through LoadCredential ed25519-key.
      '';
    };

    postgresSocket = mkOption {
      type = types.str;
      default = "/run/postgresql";
      description = ''
        PostgreSQL Unix socket directory for the live bus datastore (peer
        auth). Strict host path. Not a password and not a second engine.
      '';
    };

    postgresDatabase = mkOption {
      type = types.str;
      default = "surmount";
      description = "Shared Surmount PostgreSQL database. Schema bus holds the live relay tables.";
    };

    postgresSchema = mkOption {
      type = types.str;
      default = "bus";
      description = "Schema for bus.seen, bus.events, bus.dead, and bus.dynamic_routes.";
    };

    ingestUser = mkOption {
      type = types.str;
      default = cfg.remoteBuilder.user;
      defaultText = literalExpression "config.surmount.remoteBuilder.user";
      description = ''
        The ssh user grok-oss uses (nixbuilder). It becomes the only member of
        the surmount-bus-ingest group, which alone may write the ingest socket.
      '';
    };

    routes = mkOption {
      type = types.listOf routeType;
      default = [
        {
          sessionTitle = "Server";
          url = "https://api2.cursor.sh/automations/webhook/e9753a0d-5379-53f3-a042-7c8c74757959";
        }
      ];
      description = ''
        Routing table. Each route sets exactly one of sessionId or
        sessionTitle. session_id matches win over session_title matches.
        URLs are not secrets.
      '';
    };

    fallbackUrl = mkOption {
      type = types.nullOr types.str;
      default = null;
      description = ''
        Optional Chief of Staff webhook for events no route matches. Null
        means log and drop.
      '';
    };

    dynamicRouteUrlPrefixes = mkOption {
      type = types.listOf types.str;
      default = defaultDynamicRouteUrlPrefixes;
      description = ''
        Allowed URL prefixes for self-serve dynamic webhook routes
        (https:// only). Each prefix must start with https:// and have
        no whitespace. Empty or http:// prefixes are refused at eval.
      '';
    };

    maxRetrySeconds = mkOption {
      type = types.ints.positive;
      default = 86400;
      description = "Retry with exponential backoff for this long (24 h), then log the event dead.";
    };

    retryBaseSeconds = mkOption {
      type = types.ints.positive;
      default = 5;
      description = "First retry delay; doubles per attempt up to retryCapSeconds.";
    };

    retryCapSeconds = mkOption {
      type = types.ints.positive;
      default = 3600;
      description = "Longest delay between attempts.";
    };

    maxParallelDeliveries = mkOption {
      type = types.ints.positive;
      default = 8;
      description = "Concurrent webhook POSTs (tokio tasks behind a semaphore).";
    };

    requestTimeoutSeconds = mkOption {
      type = types.ints.positive;
      default = 30;
      description = "Per-attempt HTTP timeout.";
    };

    generatedConfig = mkOption {
      type = types.attrs;
      internal = true;
      readOnly = true;
      description = "The relay JSON config as a Nix value (read by tests/bus-relay-module.nix).";
    };
  };

  config = mkMerge [
    { surmount.busRelay.generatedConfig = generatedConfig; }

    (mkIf relay.enable {
      assertions = [
        {
          assertion = hostPaths.strictHostPath br.keyFile;
          message = ''
            surmount.busRelay.keyFile must be a strict absolute host path
            (charset /[A-Za-z0-9._/-]+, no ".." or "//").
          '';
        }
        {
          assertion = !keyInStore;
          message = ''
            surmount.busRelay.keyFile must not be a /nix/store path: the
            webhook signing key is host-local only (never in git or the store).
          '';
        }
        {
          assertion = hostPaths.strictHostPath br.ed25519KeyFile;
          message = ''
            surmount.busRelay.ed25519KeyFile must be a strict absolute host path
            (charset /[A-Za-z0-9._/-]+, no ".." or "//").
          '';
        }
        {
          assertion = !ed25519InStore;
          message = ''
            surmount.busRelay.ed25519KeyFile must not be a /nix/store path: the
            per-host Ed25519 key is generated on that host and never copied.
          '';
        }
        {
          assertion = hostPaths.strictHostPath br.postgresSocket;
          message = ''
            surmount.busRelay.postgresSocket must be a strict absolute host path
            (charset /[A-Za-z0-9._/-]+, no ".." or "//").
          '';
        }
        {
          assertion =
            builtins.match "[A-Za-z_][A-Za-z0-9_]*" br.postgresDatabase != null
            && builtins.match "[A-Za-z_][A-Za-z0-9_]*" br.postgresSchema != null;
          message = ''
            surmount.busRelay.postgresDatabase and postgresSchema must be
            PostgreSQL identifiers ([A-Za-z_][A-Za-z0-9_]*).
          '';
        }
        {
          assertion = builtins.all routeIsValid br.routes && builtins.all (r: urlIsValid r.url) br.routes;
          message = ''
            surmount.busRelay.routes: each route sets exactly one of sessionId
            or sessionTitle, and its url is https:// with no whitespace.
          '';
        }
        {
          assertion = br.fallbackUrl == null || urlIsValid br.fallbackUrl;
          message = "surmount.busRelay.fallbackUrl must be null or an https:// URL with no whitespace.";
        }
        {
          assertion = br.dynamicRouteUrlPrefixes != [ ] && builtins.all urlIsValid br.dynamicRouteUrlPrefixes;
          message = ''
            surmount.busRelay.dynamicRouteUrlPrefixes must be a non-empty list of
            https:// prefixes with no whitespace. Empty or http:// prefix refused.
          '';
        }
        {
          assertion = config.users.users ? ${br.ingestUser};
          message = ''
            surmount.busRelay.ingestUser (${br.ingestUser}) must be a declared
            user. Enable surmount.remoteBuilder (nixbuilder) or set ingestUser.
          '';
        }
        {
          assertion = br.ingestUser != "root" && br.ingestUser != user;
          message = "surmount.busRelay.ingestUser must be neither root nor the relay user.";
        }
        {
          assertion = br.retryCapSeconds >= br.retryBaseSeconds;
          message = "surmount.busRelay.retryCapSeconds must be at least retryBaseSeconds.";
        }
      ];

      # Existence gate shared with every other deploy secret (checked when
      # surmount.secrets.requireDeployMaterial is true).
      surmount.secrets.requiredHostPaths = [
        {
          path = br.keyFile;
          kind = "file";
        }
        {
          path = br.ed25519KeyFile;
          kind = "file";
        }
      ];

      # Parent dirs only. HMAC is placed with
      # `surmount-bus-relay init-key --path`. Ed25519 is placed with
      # `surmount-bus-relay init-ed25519 --path`. No systemd oneshot writes
      # HMAC or Ed25519. check-key-file and bus_relay_key_preflight stay
      # fail-closed until each file exists root:root 0400.
      systemd.tmpfiles.rules = [
        "d /var/lib/surmount 0755 root root - -"
        "d /var/lib/surmount/secrets 0700 root root - -"
      ];

      users.groups.${user} = { };
      users.groups.${ingestGroup}.members = [ br.ingestUser ];
      users.users.${user} = {
        isSystemUser = true;
        group = user;
        description = "Surmount bus relay (elephant webhook delivery)";
        home = "/var/empty";
        createHome = false;
        shell = "/run/current-system/sw/bin/nologin";
      };

      # surmount-bus-ingest on the ingest user's ssh PATH; root runs
      # check-key-file, init-key, init-ed25519, and rotate-key from the
      # same package. init-ed25519 writes the host Ed25519 seed as
      # root:root 0400.
      environment.systemPackages = [ br.package ];

      # Fail closed on every switch: missing key or wrong owner, group, mode.
      system.activationScripts.surmountBusRelayKey = {
        deps = [ "specialfs" ];
        text = keyCheck;
      };
      system.activationScripts.surmountBusRelayEd25519 = {
        deps = [ "specialfs" ];
        text = ed25519Check;
      };

      systemd.sockets.${user} = {
        description = "Surmount bus relay ingest socket (surmount-bus-ingest group only)";
        wantedBy = [ "sockets.target" ];
        socketConfig = {
          ListenStream = socketPath;
          SocketUser = "root";
          SocketGroup = ingestGroup;
          SocketMode = "0660";
          FileDescriptorName = "ingest";
          RuntimeDirectory = stateDirName;
          DirectoryMode = "0755";
          RemoveOnStop = true;
        };
      };

      systemd.sockets."${user}-admin" = {
        description = "Surmount bus relay admin socket (surmount-bus-ingest group only)";
        wantedBy = [ "sockets.target" ];
        socketConfig = {
          ListenStream = adminSocketPath;
          SocketUser = "root";
          SocketGroup = ingestGroup;
          SocketMode = "0660";
          FileDescriptorName = "admin";
          Service = "${user}.service";
          RuntimeDirectory = stateDirName;
          DirectoryMode = "0755";
          RemoveOnStop = true;
        };
      };

      systemd.services.${user} = {
        description = "Surmount bus relay: durable queue and signed elephant webhook delivery";
        # Started at boot too, so queued retries resume without waiting for
        # the next ingest connection.
        wantedBy = [ "multi-user.target" ];
        requires = [
          "${user}.socket"
          "${user}-admin.socket"
        ];
        wants = [
          "network-online.target"
          "postgresql.service"
        ];
        after = [
          "${user}.socket"
          "${user}-admin.socket"
          "network-online.target"
          "postgresql.service"
        ];
        serviceConfig = {
          Type = "simple";
          User = user;
          Group = user;
          # "+" runs the gate as root: the service user cannot read a 0400
          # root file, and the gate must see the real owner and mode.
          # webhook-key stays the default HMAC credential (first).
          ExecStartPre = [
            "+${keyCheck}"
            "+${ed25519Check}"
          ];
          ExecStart = "${relayBin} serve --config ${configFile}";
          LoadCredential = [
            "${credentialName}:${br.keyFile}"
            "${ed25519CredentialName}:${br.ed25519KeyFile}"
          ];
          StateDirectory = stateDirName;
          StateDirectoryMode = "0700";
          Restart = "on-failure";
          RestartSec = "5s";
          LimitNOFILE = 1024;
          UMask = "0077";

          NoNewPrivileges = true;
          PrivateTmp = true;
          PrivateDevices = true;
          DevicePolicy = "closed";
          ProtectSystem = "strict";
          ProtectHome = true;
          ProtectKernelTunables = true;
          ProtectKernelModules = true;
          ProtectKernelLogs = true;
          ProtectControlGroups = true;
          ProtectClock = true;
          ProtectHostname = true;
          ProtectProc = "invisible";
          ProcSubset = "pid";
          CapabilityBoundingSet = [ "" ];
          AmbientCapabilities = [ "" ];
          RestrictNamespaces = true;
          RestrictRealtime = true;
          RestrictSUIDSGID = true;
          LockPersonality = true;
          MemoryDenyWriteExecute = true;
          SystemCallArchitectures = "native";
          SystemCallFilter = [ "@system-service" ];
          SystemCallErrorNumber = "EPERM";
          RestrictAddressFamilies = [
            "AF_UNIX"
            "AF_INET"
            "AF_INET6"
          ];

          # One line per delivery attempt; never keys, bodies, or URLs.
          SyslogIdentifier = user;
          StandardOutput = "journal";
          StandardError = "journal";
          LogRateLimitIntervalSec = "30s";
          LogRateLimitBurst = 50000;
        };
      };
    })
  ];
}
