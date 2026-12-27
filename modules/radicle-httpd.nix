# Surmount radicle-httpd (default off).
#
# Unix socket /run/surmount-radicle-httpd/http.sock. User
# surmount-radicle-httpd. Read-only access to public repository data
# under /var/lib/surmount-heartwood/storage. Do not grant keys/ or
# node/. Public search SQL always filters visibility = 'public'.
# searchBackend is postgresql-fts only (generated tsvector, GIN).
#
# Package pins: nix/packages/radicle-httpd.nix (L2-REG enrolls
# pkgs.surmount-radicle-httpd). Git is pkgs.surmount-git (2.54+).
# T12 web onion publishes port 80 to this socket. Independent of
# surmount.enable.

{
  config,
  lib,
  pkgs,
  ...
}:
let
  inherit (lib)
    mkEnableOption
    mkIf
    mkMerge
    mkOption
    types
    literalExpression
    hasPrefix
    ;

  httpd = config.surmount.radicleHttpd;
  hostPaths = import ./lib/host-paths.nix { inherit lib; };

  user = "surmount-radicle-httpd";
  group = "surmount-radicle-httpd";
  storageGroup = "surmount-heartwood";

  defaultSocket = "/run/surmount-radicle-httpd/http.sock";
  defaultStorageDir = "/var/lib/surmount-heartwood/storage";
  defaultDatabaseEnv = "/var/lib/surmount/secrets/radicle-httpd/database.env";

  publicSearchSqlText = builtins.readFile ../crates/radicle-httpd-search/src/public_search.sql;

  httpdBin = "${httpd.package}/bin/radicle-httpd";

  databaseEnvInStore =
    hasPrefix "/nix/store/" httpd.databaseUrlEnvFile
    || hasPrefix "${builtins.storeDir}/" httpd.databaseUrlEnvFile;

  storageDirInStore =
    hasPrefix "/nix/store/" httpd.storageDir
    || hasPrefix "${builtins.storeDir}/" httpd.storageDir;

  hardening = {
    ProtectSystem = "strict";
    PrivateTmp = true;
    NoNewPrivileges = true;
    RestrictAddressFamilies = [ "AF_UNIX" ];
    ProtectHome = true;
    ProtectKernelTunables = true;
    ProtectControlGroups = true;
    MemoryDenyWriteExecute = true;
    RestrictSUIDSGID = true;
    LockPersonality = true;
    UMask = "0077";
  };
in
{
  options.surmount.radicleHttpd = {
    enable = mkEnableOption ''
      radicle-httpd read-only web and search. Default off. Independent
      of surmount.enable. Listen is unix socket
      /run/surmount-radicle-httpd/http.sock. Search is postgresql-fts
    '';

    package = mkOption {
      type = types.package;
      default = pkgs.writeText "surmount-radicle-httpd-unwired" "";
      defaultText = literalExpression "pkgs.surmount-radicle-httpd";
      description = ''
        Package with bin/radicle-httpd. L2-REG enrolls
        pkgs.surmount-radicle-httpd from nix/packages/radicle-httpd.nix.
      '';
    };

    git = mkOption {
      type = types.package;
      default = pkgs.writeText "surmount-git-unwired" "";
      defaultText = literalExpression "pkgs.surmount-git";
      description = ''
        Git on PATH for radicle-httpd. T5 / L2-REG enrolls
        pkgs.surmount-git (2.54+). Heartwood, radicle-httpd, Git Bolt,
        and backup checks use the same Git package.
      '';
    };

    socket = mkOption {
      type = types.str;
      readOnly = true;
      default = defaultSocket;
      description = ''
        Listen unix socket. Product path is
        /run/surmount-radicle-httpd/http.sock. T12 heartwood-web onion
        publishes port 80 here. Not keys/ or node/.
      '';
    };

    storageDir = mkOption {
      type = types.str;
      default = defaultStorageDir;
      description = ''
        Read-only public repository tree. Product path is
        /var/lib/surmount-heartwood/storage. The unit must not bind
        keys/ or node/.
      '';
    };

    databaseUrlEnvFile = mkOption {
      type = types.str;
      default = defaultDatabaseEnv;
      description = ''
        Host EnvironmentFile that sets DATABASE_URL for PostgreSQL 18.
        Never a /nix/store path. Default
        /var/lib/surmount/secrets/radicle-httpd/database.env.
      '';
    };

    searchBackend = mkOption {
      type = types.enum [ "postgresql-fts" ];
      default = "postgresql-fts";
      description = ''
        Search backend. postgresql-fts only. Generated tsvector columns
        and GIN indexes. Public queries use visibility = 'public'.
      '';
    };

    generatedSearchSql = mkOption {
      type = types.str;
      internal = true;
      readOnly = true;
      description = ''
        Public FTS query from crates/radicle-httpd-search. Always
        includes visibility = 'public' and websearch_to_tsquery.
      '';
    };
  };

  config = mkMerge [
    {
      surmount.radicleHttpd.generatedSearchSql = publicSearchSqlText;

      assertions = [
        {
          assertion = !httpd.enable || !databaseEnvInStore;
          message = "surmount.radicleHttpd.databaseUrlEnvFile must not be a /nix/store path.";
        }
        {
          assertion = !httpd.enable || hostPaths.strictHostPath httpd.databaseUrlEnvFile;
          message = ''
            surmount.radicleHttpd.databaseUrlEnvFile must be a strict
            absolute host path, never a /nix/store path.
          '';
        }
        {
          assertion = !httpd.enable || !storageDirInStore;
          message = "surmount.radicleHttpd.storageDir must not be a /nix/store path.";
        }
        {
          assertion = !httpd.enable || hostPaths.strictHostPath httpd.storageDir;
          message = "surmount.radicleHttpd.storageDir must be a strict absolute host path.";
        }
        {
          assertion = !httpd.enable || httpd.searchBackend == "postgresql-fts";
          message = "surmount.radicleHttpd.searchBackend must be postgresql-fts.";
        }
        {
          assertion = !httpd.enable || httpd.socket == defaultSocket;
          message = "surmount.radicleHttpd.socket must be ${defaultSocket}";
        }
        {
          assertion =
            !httpd.enable || lib.hasInfix "visibility = 'public'" httpd.generatedSearchSql;
          message = "generatedSearchSql must filter visibility = 'public'";
        }
      ];
    }

    (mkIf httpd.enable {
      surmount.secrets.requiredHostPaths = [
        {
          path = httpd.databaseUrlEnvFile;
          kind = "file";
        }
      ];

      users.groups.${group} = { };
      users.groups.${storageGroup} = { };

      users.users.${user} = {
        isSystemUser = true;
        group = group;
        extraGroups = [ storageGroup ];
        description = "Surmount radicle-httpd (read-only public repos, postgresql-fts)";
      };

      environment.systemPackages = [
        httpd.package
        httpd.git
      ];

      systemd.sockets.surmount-radicle-httpd = {
        description = "Surmount radicle-httpd listen socket";
        wantedBy = [ "sockets.target" ];
        socketConfig = {
          ListenStream = httpd.socket;
          SocketUser = user;
          SocketGroup = group;
          SocketMode = "0660";
          RuntimeDirectory = "surmount-radicle-httpd";
          DirectoryMode = "0750";
          RemoveOnStop = true;
        };
      };

      systemd.services.surmount-radicle-httpd = {
        description = "Surmount radicle-httpd (postgresql-fts)";
        wantedBy = [ "multi-user.target" ];
        requires = [ "surmount-radicle-httpd.socket" ];
        after = [ "surmount-radicle-httpd.socket" ];
        environment = {
          PATH = "${httpd.git}/bin:/run/current-system/sw/bin";
          RADICLE_HTTPD_SEARCH_BACKEND = httpd.searchBackend;
        };
        serviceConfig = hardening
        // {
          Type = "simple";
          User = user;
          Group = group;
          ExecStart = "${httpdBin} --listen unix:${httpd.socket}";
          Restart = "on-failure";
          RestartSec = "5s";
          RuntimeDirectory = "surmount-radicle-httpd";
          RuntimeDirectoryMode = "0750";
          ConfigurationDirectory = "surmount-radicle-httpd";
          EnvironmentFile = [ httpd.databaseUrlEnvFile ];
          ReadOnlyPaths = [ httpd.storageDir ];
        };
      };
    })
  ];
}
