# Eval-only contracts for radicle-httpd PostgreSQL FTS search (spec 5.4 Search
# and 5.6 SEARCH row). Named dest dest-eval tokens:
#   heartwood_search_hides_private_rows
#   heartwood_search_no_meilisearch
#   heartwood_search_pg_fts
#   heartwood_httpd_socket_and_user
# Dest cargo named test heartwood_search_hides_private_rows lives in
# crates/radicle-httpd-search (real PostgreSQL 18).
#
# Call from flake (T13):
#   import ./tests/radicle-httpd-search.nix { inherit pkgs lib; }
# Returns { ok = [ "heartwood_..." ... ]; } or throws on a failed assert.
#
# Dest t4:
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --impure --expr '
#     let
#       flake = builtins.getFlake "git+file:///home/nixbuilder/surmount-server-dest-parallel";
#       pkgs = flake.inputs.nixpkgs.legacyPackages.x86_64-linux;
#       inherit (flake.inputs.nixpkgs) lib;
#     in builtins.concatStringsSep "\n"
#       ((import /home/nixbuilder/surmount-server-dest-parallel/t4/tests/radicle-httpd-search.nix)
#         { inherit pkgs lib; }).ok
#   '
#
# No cargo. No Python. Package is a writeText stand-in (eval strings only).
# SurmountSystems/radicle-explorer is MISSING on this machine; skip explorer
# edits. Instantiate only. Do not just deploy.

let
  call =
    {
      pkgs,
      lib,
    }:
    let
      modulePath = ../modules/radicle-httpd.nix;
      packagePath = ../nix/packages/radicle-httpd.nix;
      schemaPath = ../crates/radicle-httpd-search/src/schema.sql;
      searchPath = ../crates/radicle-httpd-search/src/public_search.sql;
      crateLibPath = ../crates/radicle-httpd-search/src/lib.rs;
      explorerCandidates = [
        ../forks/radicle-explorer
        /home/hunter/Projects/surmount/forks/radicle-explorer
        /home/hunter/Projects/surmount/radicle-explorer
      ];
      explorerPresent = lib.any builtins.pathExists explorerCandidates;

      missingBits =
        (if builtins.pathExists modulePath then [ ] else [ "missing-module" ])
        ++ (if builtins.pathExists packagePath then [ ] else [ "missing-package" ])
        ++ (if builtins.pathExists schemaPath then [ ] else [ "missing-schema" ])
        ++ (if builtins.pathExists searchPath then [ ] else [ "missing-search-sql" ])
        ++ (if builtins.pathExists crateLibPath then [ ] else [ "missing-crate-lib" ]);

      missingMsg = lib.concatStringsSep " " missingBits;

      # Named dest RED when product files are not on disk yet.
      _requireFiles =
        if missingBits == [ ] then
          true
        else
          throw "heartwood_search_hides_private_rows RED: ${missingMsg}";

      moduleText = builtins.readFile modulePath;
      packageText = builtins.readFile packagePath;
      schemaSql = builtins.readFile schemaPath;
      searchSql = builtins.readFile searchPath;
      crateLib = builtins.readFile crateLibPath;
      productText = moduleText + packageText + schemaSql + searchSql + crateLib;

      fakePkg = pkgs.writeText "surmount-radicle-httpd-fake" "";
      defaultSocket = "/run/surmount-radicle-httpd/http.sock";
      defaultDatabaseEnv = "/var/lib/surmount/secrets/radicle-httpd/database.env";
      storeDatabaseEnv = "/nix/store/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-radicle-httpd.env";
      storageDir = "/var/lib/surmount-heartwood/storage";
      keysDir = "/var/lib/surmount-heartwood/keys";
      nodeDir = "/var/lib/surmount-heartwood/node";
      httpdUser = "surmount-radicle-httpd";

      hasInfixCI =
        needle: haystack:
        lib.hasInfix (lib.toLower needle) (lib.toLower haystack);

      evalHttpdAt =
        {
          surmountEnable ? true,
          radicleHttpd ? { },
        }:
        lib.nixosSystem {
          system = "x86_64-linux";
          modules = [
            ../modules/options.nix
            ../modules/radicle-httpd.nix
            {
              system.stateVersion = "26.05";
              networking.hostName = "radicle-httpd-eval";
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
              surmount = {
                enable = surmountEnable;
                radicleHttpd = {
                  package = fakePkg;
                  databaseUrlEnvFile = defaultDatabaseEnv;
                }
                // radicleHttpd;
              };
            }
          ];
        };

      evalHttpd = radicleHttpd: evalHttpdAt { inherit radicleHttpd; };

      failedMessages =
        e: map (a: a.message) (builtins.filter (a: !a.assertion) e.config.assertions);
      refusedWith = e: needle: builtins.any (m: lib.hasInfix needle m) (failedMessages e);

      execStartOf =
        u:
        let
          v = u.serviceConfig.ExecStart or "";
        in
        if builtins.isList v then map toString v else [ (toString v) ];

      envOf =
        u:
        let
          sc = u.serviceConfig.Environment or [ ];
          scList = if builtins.isList sc then sc else [ sc ];
          envAttrs = u.environment or { };
          fromAttrs = lib.mapAttrsToList (k: v: "${k}=${toString v}") envAttrs;
        in
        scList ++ fromAttrs;

      envFilesOf =
        u:
        let
          v = u.serviceConfig.EnvironmentFile or [ ];
        in
        if builtins.isList v then v else [ v ];

      pathList =
        v:
        if builtins.isList v then
          v
        else if v == null then
          [ ]
        else
          [ v ];

      off = evalHttpd { };
      on = evalHttpd { enable = true; };
      independent = evalHttpdAt {
        surmountEnable = false;
        radicleHttpd = {
          enable = true;
        };
      };
      storeUrl = evalHttpd {
        enable = true;
        databaseUrlEnvFile = storeDatabaseEnv;
      };
      meiliBackend = builtins.tryEval (
        (evalHttpd {
          enable = true;
          searchBackend = "meilisearch";
        }).config.surmount.radicleHttpd.searchBackend
      );

      unitPresent = e: e.config.systemd.services ? surmount-radicle-httpd;
      socketPresent = e: e.config.systemd.sockets ? surmount-radicle-httpd;
      svc = on.config.systemd.services.surmount-radicle-httpd;
      sc = svc.serviceConfig;
      sock = on.config.systemd.sockets.surmount-radicle-httpd;
      liveUser = on.config.users.users.${httpdUser};
      cfg = on.config.surmount.radicleHttpd;
      argv = lib.concatStringsSep " " (execStartOf svc);
      envBlob = lib.concatStringsSep "\n" (map toString (envOf svc));
      files = map toString (envFilesOf svc);
      rw = map toString (pathList (sc.ReadWritePaths or [ ]));
      ro = map toString (pathList (sc.ReadOnlyPaths or [ ]));
      bindPaths = map toString (pathList (sc.BindPaths or [ ]));
      bindRo = map toString (pathList (sc.BindReadOnlyPaths or [ ]));
      allPaths = lib.concatStringsSep " " (rw ++ ro ++ bindPaths ++ bindRo ++ [ argv ]);

      publicSearchSql = cfg.generatedSearchSql;

      heartwood_search_hides_private_rows =
        assert _requireFiles;
        assert lib.hasInfix "visibility = 'public'" searchSql;
        assert lib.hasInfix "visibility = 'public'" publicSearchSql;
        assert lib.hasInfix "visibility = 'public'" moduleText;
        assert lib.hasInfix "rid" (lib.toLower schemaSql);
        assert lib.hasInfix "visibility" (lib.toLower schemaSql);
        assert !(lib.hasInfix "visibility = 'private'" searchSql);
        assert lib.hasInfix "websearch_to_tsquery" searchSql;
        assert lib.hasInfix "websearch_to_tsquery" publicSearchSql;
        "heartwood_search_hides_private_rows";

      heartwood_search_no_meilisearch =
        assert _requireFiles;
        assert !(hasInfixCI "meilisearch" productText);
        assert !(hasInfixCI "meili" packageText);
        assert !(hasInfixCI "meili" moduleText);
        assert cfg.searchBackend == "postgresql-fts";
        assert !(meiliBackend.success);
        assert !(lib.hasInfix "python3" (lib.toLower productText));
        assert explorerPresent == false;
        "heartwood_search_no_meilisearch";

      heartwood_search_pg_fts =
        assert _requireFiles;
        assert lib.hasInfix "tsvector" schemaSql;
        assert lib.hasInfix "GENERATED ALWAYS AS" schemaSql;
        assert lib.hasInfix "USING GIN" (lib.toUpper schemaSql + schemaSql);
        assert lib.hasInfix "GIN" schemaSql;
        assert lib.hasInfix "repository" schemaSql;
        assert lib.hasInfix "issue" schemaSql;
        assert lib.hasInfix "patch" schemaSql;
        assert lib.hasInfix "readme" schemaSql;
        assert lib.hasInfix "postgresql-fts" packageText;
        assert lib.hasInfix "1.101.0" packageText;
        assert lib.hasInfix "wrapRustcWith" packageText;
        assert lib.hasInfix "L2-REG" packageText;
        assert lib.hasInfix "4b1b4b043a7089aac1fe08bc88142228fb48b7e9" packageText;
        "heartwood_search_pg_fts";

      heartwood_httpd_socket_and_user =
        assert _requireFiles;
        assert !(unitPresent off);
        assert !(socketPresent off);
        assert off.config.surmount.radicleHttpd.enable == false;
        assert unitPresent on;
        assert socketPresent on;
        assert unitPresent independent;
        assert liveUser.isSystemUser;
        assert liveUser.group == httpdUser;
        assert sock.socketConfig.ListenStream == defaultSocket;
        assert sock.socketConfig.SocketUser == httpdUser;
        assert sock.socketConfig.SocketMode == "0660";
        assert sc.User == httpdUser;
        assert sc.ProtectSystem == "strict";
        assert sc.PrivateTmp == true;
        assert sc.NoNewPrivileges == true;
        assert lib.hasInfix "radicle-httpd" argv;
        assert lib.hasInfix defaultSocket argv || sock.socketConfig.ListenStream == defaultSocket;
        assert builtins.elem defaultDatabaseEnv files;
        assert refusedWith storeUrl "/nix/store";
        assert !(lib.hasInfix keysDir allPaths);
        assert !(lib.hasInfix nodeDir allPaths);
        assert builtins.any (p: lib.hasInfix "storage" p) (ro ++ bindRo ++ rw);
        assert lib.hasInfix storageDir (lib.concatStringsSep " " (ro ++ bindRo ++ [ moduleText ]));
        "heartwood_httpd_socket_and_user";

      results = [
        heartwood_search_hides_private_rows
        heartwood_search_no_meilisearch
        heartwood_search_pg_fts
        heartwood_httpd_socket_and_user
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
