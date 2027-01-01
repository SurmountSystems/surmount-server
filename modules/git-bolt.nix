# Surmount Git Bolt verifier (default off).
#
# Bin: surmount-git-bolt-verifier (not surmount-git-bolt). systemd
# unit, runtime user, and RuntimeDirectory are surmount-git-bolt.
# Write socket: /run/surmount-git-bolt/verify.sock mode 0660.
# T4 calls this socket. Fail closed if the verifier is unavailable
# (socket missing, connect fails, or receipt is not a success). Read
# socket /run/surmount-git-bolt/read.sock is GET/HEAD only. T4 must
# not use the read socket for the ref gate. Import mode is off on
# the service. SO_PEERCRED on verify.sock.
# Receipt key: host-local receiptKeyFile (default
# /var/lib/surmount-git-bolt/receipt.key). systemd Environment
# SURMOUNT_GIT_BOLT_RECEIPT_KEY_FILE is that path, never key bytes.
#
# Package pins: nix/packages/git-bolt.nix (L2-REG enrolls
# pkgs.surmount-git-bolt-verifier and pkgs.surmount-git).
# Docs: docs/GIT-BOLT.md.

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
    ;

  gb = config.surmount.gitBolt;

  user = "surmount-git-bolt";
  group = "surmount-git-bolt";
  heartwoodGroup = "surmount-heartwood";

  verifySocket = "/run/surmount-git-bolt/verify.sock";
  readSocket = "/run/surmount-git-bolt/read.sock";
  minGitVersion = "2.54";

  verifierBin = "${gb.package}/bin/surmount-git-bolt-verifier";

  stateDirInStore = lib.hasPrefix "/nix/store/" gb.stateDir;

  generatedConfig = {
    bin = "surmount-git-bolt-verifier";
    verify_socket = gb.verifySocket;
    verify_socket_mode = "0660";
    read_socket = gb.readSocket;
    read_socket_mode = "0660";
    fail_closed = true;
    unavailable_policy = gb.unavailablePolicy;
    import_mode = false;
    strict = true;
    git_min_version = minGitVersion;
    carbonado_namespace = "gitbolt";
    quarantine_root = "${gb.stateDir}/quarantine";
    runtime_directory = "surmount-git-bolt";
    peercred = {
      verify_uids = [
        user
        "surmount-heartwood"
        "root"
      ];
    };
    read_api = {
      methods = [
        "GET"
        "HEAD"
      ];
      other_methods = 405;
      never_writes = true;
      never_verifies = true;
    };
    postgresql = {
      schema = "gitbolt";
      sync_commit = true;
    };
    unavailable = [
      "socket_missing"
      "connect_fails"
      "receipt_not_success"
    ];
    no_fallback = [
      "skip"
      "sqlite"
      "local-json"
      "plaintext"
      "async-commit"
    ];
    receipt_key_file = gb.receiptKeyFile;
  };

  configFile = pkgs.writeText "surmount-git-bolt-config.json" (builtins.toJSON generatedConfig);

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

  tmpfilesRules = [
    "d ${gb.stateDir}/quarantine 0700 ${user} ${group} - -"
  ];
in
{
  options.surmount.gitBolt = {
    enable = mkEnableOption ''
      Git Bolt verifier (surmount-git-bolt-verifier). Default off.
      Independent of surmount.enable. T4 calls
      /run/surmount-git-bolt/verify.sock and fails closed if the
      verifier is unavailable
    '';

    package = mkOption {
      type = types.package;
      default = pkgs.writeText "surmount-git-bolt-verifier-unwired" "";
      defaultText = literalExpression "pkgs.surmount-git-bolt-verifier";
      description = ''
        Package with bin/surmount-git-bolt-verifier. L2-REG enrolls
        pkgs.surmount-git-bolt-verifier from nix/packages/git-bolt.nix.
        Do not enroll a bin named surmount-git-bolt.
      '';
    };

    git = mkOption {
      type = types.package;
      default = pkgs.writeText "surmount-git-unwired" "";
      defaultText = literalExpression "pkgs.surmount-git";
      description = ''
        Git on PATH for the verifier. L2-REG enrolls pkgs.surmount-git
        (2.54+). Heartwood, radicle-httpd, Git Bolt, and backup checks
        use the same Git package. git_closure_at_least_2_54.
      '';
    };

    stateDir = mkOption {
      type = types.str;
      default = "/var/lib/surmount-git-bolt";
      description = "State directory. Quarantine lives under stateDir/quarantine.";
    };

    receiptKeyFile = mkOption {
      type = types.str;
      default = "/var/lib/surmount-git-bolt/receipt.key";
      description = ''
        Host-local receipt signing key path. Never put key bytes in
        this module, in git, or in /nix/store. systemd sets
        SURMOUNT_GIT_BOLT_RECEIPT_KEY_FILE to this path (not the
        key). File stays on the host; StateDirectory is
        surmount-git-bolt.
      '';
    };

    verifySocket = mkOption {
      type = types.str;
      readOnly = true;
      default = verifySocket;
      description = ''
        Write/verification Unix socket. T4 calls this socket. Product
        path is /run/surmount-git-bolt/verify.sock. Not an onion target.
      '';
    };

    readSocket = mkOption {
      type = types.str;
      readOnly = true;
      default = readSocket;
      description = ''
        Read-only API Unix socket. GET/HEAD only. T12 may publish this
        socket. T4 must not use it for the ref gate.
      '';
    };

    unavailablePolicy = mkOption {
      type = types.enum [ "fail-closed" ];
      default = "fail-closed";
      description = ''
        If the verifier socket is missing, connect fails, or the receipt
        is not a success, T4 and this module refuse the write. skip and
        open are not accepted.
      '';
    };

    generatedConfig = mkOption {
      type = types.attrs;
      internal = true;
      readOnly = true;
      description = "Public Git Bolt verifier config (host-local receipt key path only; no key bytes).";
    };
  };

  config = mkMerge [
    {
      surmount.gitBolt.generatedConfig = generatedConfig;

      assertions = [
        {
          assertion = !gb.enable || !stateDirInStore;
          message = "surmount.gitBolt.stateDir must not be a /nix/store path.";
        }
        {
          assertion = !gb.enable || lib.versionAtLeast (gb.git.version or "0") minGitVersion;
          message = "git_closure_at_least_2_54: Git must be at least ${minGitVersion}";
        }
        {
          assertion = !gb.enable || gb.verifySocket == verifySocket;
          message = "surmount.gitBolt.verifySocket must be ${verifySocket}";
        }
        {
          assertion = !gb.enable || gb.unavailablePolicy == "fail-closed";
          message = "surmount.gitBolt.unavailablePolicy must be fail-closed";
        }
        {
          assertion = !gb.enable || generatedConfig.fail_closed;
          message = "Git Bolt must fail closed if the verifier is unavailable";
        }
        {
          assertion = !gb.enable || generatedConfig.import_mode == false;
          message = "Git Bolt import mode is disabled on the normal service";
        }
        {
          assertion =
            !gb.enable
            || (
              lib.hasPrefix "/" gb.receiptKeyFile
              && !(lib.hasPrefix "/nix/store/" gb.receiptKeyFile)
            );
          message = "surmount.gitBolt.receiptKeyFile must be an absolute host-local path, not a /nix/store path.";
        }
      ];
    }

    (mkIf gb.enable {
      users.groups.${group} = { };
      users.groups.${heartwoodGroup} = { };

      users.users.${user} = {
        isSystemUser = true;
        group = group;
        description = "Surmount Git Bolt verifier";
      };

      environment.systemPackages = [ gb.package ];

      systemd.tmpfiles.rules = tmpfilesRules;

      systemd.sockets.surmount-git-bolt = {
        description = "Surmount Git Bolt verify socket";
        wantedBy = [ "sockets.target" ];
        socketConfig = {
          ListenStream = gb.verifySocket;
          SocketUser = user;
          SocketGroup = heartwoodGroup;
          SocketMode = "0660";
          RuntimeDirectory = "surmount-git-bolt";
          DirectoryMode = "0750";
          RemoveOnStop = true;
        };
      };

      systemd.sockets.surmount-git-bolt-read = {
        description = "Surmount Git Bolt read-only API socket";
        wantedBy = [ "sockets.target" ];
        socketConfig = {
          ListenStream = gb.readSocket;
          SocketUser = user;
          SocketGroup = group;
          SocketMode = "0660";
          RuntimeDirectory = "surmount-git-bolt";
          DirectoryMode = "0750";
          RemoveOnStop = true;
        };
      };

      systemd.services.surmount-git-bolt = {
        description = "Surmount Git Bolt verifier (surmount-git-bolt-verifier)";
        wantedBy = [ "multi-user.target" ];
        requires = [ "surmount-git-bolt.socket" ];
        after = [ "surmount-git-bolt.socket" ];
        environment = {
          PATH = "${gb.git}/bin:/run/current-system/sw/bin";
          SURMOUNT_GIT_BOLT_RECEIPT_KEY_FILE = gb.receiptKeyFile;
        };
        serviceConfig = hardening
        // {
          Type = "simple";
          User = user;
          Group = group;
          ExecStartPre = "${pkgs.coreutils}/bin/test -x ${verifierBin}";
          ExecStart = "${verifierBin} --config ${configFile}";
          Restart = "on-failure";
          RestartSec = "5s";
          RuntimeDirectory = "surmount-git-bolt";
          RuntimeDirectoryMode = "0750";
          ConfigurationDirectory = "surmount-git-bolt";
        }
        // lib.optionalAttrs (gb.stateDir == "/var/lib/surmount-git-bolt") {
          StateDirectory = "surmount-git-bolt";
          StateDirectoryMode = "0700";
        };
      };

      systemd.services.surmount-git-bolt-read = {
        description = "Surmount Git Bolt read-only API";
        wantedBy = [ "multi-user.target" ];
        requires = [ "surmount-git-bolt-read.socket" ];
        after = [ "surmount-git-bolt-read.socket" ];
        environment = {
          PATH = "${gb.git}/bin:/run/current-system/sw/bin";
          SURMOUNT_GIT_BOLT_RECEIPT_KEY_FILE = gb.receiptKeyFile;
        };
        serviceConfig = hardening
        // {
          Type = "simple";
          User = user;
          Group = group;
          ExecStartPre = "${pkgs.coreutils}/bin/test -x ${verifierBin}";
          ExecStart = "${verifierBin} --config ${configFile} --read-only";
          Restart = "on-failure";
          RestartSec = "5s";
          RuntimeDirectory = "surmount-git-bolt";
          RuntimeDirectoryMode = "0750";
          ConfigurationDirectory = "surmount-git-bolt";
        }
        // lib.optionalAttrs (gb.stateDir == "/var/lib/surmount-git-bolt") {
          StateDirectory = "surmount-git-bolt";
          StateDirectoryMode = "0700";
        };
      };
    })
  ];
}
