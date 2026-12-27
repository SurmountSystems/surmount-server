# Per-host key provisioning (default off). CLI surmount-host-keys:
# ensure, show-public, rotate-online. Each host generates its own
# keys. Private keys stay on this machine. Never git, never
# /nix/store, never copied to horizon or the peer.
#
# L2-REG enrolls pkgs.surmount-host-keys. This module does not edit
# crates. ensure never overwrites existing keys.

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

  hk = config.surmount.hostKeys;
  hostPaths = import ./lib/host-paths.nix { inherit lib; };

  storePrefix =
    p: lib.hasPrefix "${builtins.storeDir}/" (toString p) || lib.hasPrefix "/nix/store/" (toString p);

  keyDirInStore = storePrefix hk.keyDir;

  hostKeysBin = "${hk.package}/bin/surmount-host-keys";

  algorithms = [
    {
      name = "identity";
      alg = "ed25519";
      purpose = "online-requests";
    }
    {
      name = "manifest";
      alg = "slh-dsa-sha2-128s";
      purpose = "durable-manifests";
    }
    {
      name = "object-kem";
      alg = "ml-kem-768";
      purpose = "object-wrap";
    }
    {
      name = "object-x25519";
      alg = "x25519";
      purpose = "object-wrap";
    }
    {
      name = "tls-interlink";
      alg = "tls";
      purpose = "interlink";
    }
  ];

  generatedConfig = {
    key_dir = hk.keyDir;
    never_overwrite = true;
    refuse_store = true;
    refuse_symlinks = true;
    public_only_show = true;
    dir_mode = "0700";
    file_mode = "0400";
    commands = [
      "ensure"
      "show-public"
      "rotate-online"
    ];
    inherit algorithms;
    never_copy_between_hosts = true;
    never_print_private = true;
  };

  configFile = pkgs.writeText "surmount-host-keys.json" (builtins.toJSON generatedConfig);
in
{
  options.surmount.hostKeys = {
    enable = mkEnableOption ''
      Host-local key provisioning via surmount-host-keys. Default off.
      Independent of surmount.enable. Private keys stay on this machine
    '';

    package = mkOption {
      type = types.package;
      default = pkgs.writeText "surmount-host-keys-unwired" "";
      defaultText = literalExpression "pkgs.surmount-host-keys";
      description = ''
        Package with bin/surmount-host-keys. L2-REG enrolls
        pkgs.surmount-host-keys from nix/packages/surmount-host-keys.nix.
      '';
    };

    keyDir = mkOption {
      type = types.str;
      default = "/var/lib/surmount/secrets/host-keys";
      description = "Host-local key directory. 0700. Never a /nix/store path.";
    };

    generatedConfig = mkOption {
      type = types.attrs;
      internal = true;
      readOnly = true;
      description = "Public host-keys config (no private key bytes).";
    };
  };

  config = mkMerge [
    {
      surmount.hostKeys.generatedConfig = generatedConfig;

      assertions = [
        {
          assertion = !hk.enable || !keyDirInStore;
          message = "surmount.hostKeys.keyDir must not be under /nix/store. Host private keys never move.";
        }
        {
          assertion = !hk.enable || hostPaths.strictHostPath hk.keyDir;
          message = "surmount.hostKeys.keyDir must be a strict absolute host path.";
        }
        {
          assertion = !hk.enable || generatedConfig.never_overwrite;
          message = "surmount-host-keys ensure must never overwrite existing keys.";
        }
        {
          assertion = !hk.enable || generatedConfig.public_only_show;
          message = "surmount-host-keys show-public must print public material only.";
        }
      ];
    }

    (mkIf hk.enable {
      environment.systemPackages = [ hk.package ];

      environment.etc."surmount/host-keys.json".source = configFile;

      surmount.secrets.requiredHostPaths = [
        {
          path = hk.keyDir;
          kind = "directory";
        }
      ];

      systemd.tmpfiles.rules = [
        "d /var/lib/surmount 0755 root root - -"
        "d /var/lib/surmount/secrets 0700 root root - -"
        "d ${hk.keyDir} 0700 root root - -"
      ];

      systemd.services.surmount-host-keys-ensure = {
        description = "Surmount host-keys ensure (idempotent, never overwrite)";
        wantedBy = [ "multi-user.target" ];
        before = [
          "surmount-pg-ha.service"
          "surmount-interlink.service"
        ];
        serviceConfig = {
          Type = "oneshot";
          RemainAfterExit = true;
          User = "root";
          UMask = "0077";
          ExecStart = "${hostKeysBin} ensure --config ${configFile}";
        };
      };
    })
  ];
}
