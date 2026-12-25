# Dest-only Nix store signing (surmount-builder-2).
# Imported only from nix/surmount-2-nixos-modules.nix. Not mail-vps.
# Secret path is a quoted host string. A Nix path literal would copy the
# key into /nix/store. Do not list it in surmount.secrets.requiredHostPaths:
# the oneshot mints the key on first switch.

{
  config,
  lib,
  pkgs,
  ...
}:
let
  hostPaths = import ./lib/host-paths.nix { inherit lib; };

  secretPath = "/var/lib/surmount/secrets/surmount-builder-2.sec";
  publicPath = "/var/lib/surmount/secrets/surmount-builder-2.pub";
  unitName = "surmount-nix-store-signing-key";

  storePrefix =
    p: lib.hasPrefix "${builtins.storeDir}/" (toString p) || lib.hasPrefix "/nix/store/" (toString p);

  secretEntries =
    let
      skf = config.nix.settings.secret-key-files or [ ];
    in
    if builtins.isList skf then skf else [ skf ];
in
{
  assertions = [
    {
      assertion = hostPaths.strictHostPath secretPath && hostPaths.strictHostPath publicPath;
      message = ''
        dest Nix store signing key paths must be strict absolute host paths
        (charset /[A-Za-z0-9._/-]+, no ".." or "//").
      '';
    }
    {
      assertion = builtins.isString secretPath && !(builtins.isPath secretPath);
      message = ''
        dest Nix store signing secret path must be a quoted string, not a Nix
        path literal.
      '';
    }
    {
      assertion = !storePrefix secretPath && !storePrefix publicPath;
      message = ''
        dest Nix store signing key paths must not be /nix/store paths: the
        key is host-local only (never in git or the store).
      '';
    }
    {
      assertion = builtins.all (
        p: builtins.isString p && !(builtins.isPath p) && !storePrefix p
      ) secretEntries;
      message = ''
        nix.settings.secret-key-files entries must be quoted host path strings,
        not Nix path literals and not /nix/store paths.
      '';
    }
  ];

  environment.systemPackages = [ pkgs.surmount-nix-store-key ];

  # mkAfter so dest 0700 wins over secrets.nix 0755 on the same directory.
  systemd.tmpfiles.rules = lib.mkAfter [
    "d /var/lib/surmount 0755 root root -"
    "d /var/lib/surmount/secrets 0700 root root -"
  ];

  nix.settings.secret-key-files = [ "/var/lib/surmount/secrets/surmount-builder-2.sec" ];

  systemd.services.${unitName} = {
    description = "Ensure dest Nix store signing key exists";
    wantedBy = [ "multi-user.target" ];
    after = [
      "local-fs.target"
      "systemd-tmpfiles-setup.service"
    ];
    before = [
      "nix-daemon.service"
      "nix-daemon.socket"
    ];
    path = [
      pkgs.nix
      pkgs.coreutils
    ];
    unitConfig = {
      DefaultDependencies = false;
    };
    serviceConfig = {
      Type = "oneshot";
      RemainAfterExit = true;
      ExecStart = "${lib.getExe pkgs.surmount-nix-store-key} ensure --name surmount-builder-2 --secret ${secretPath} --public ${publicPath}";
    };
  };

  systemd.services.nix-daemon = {
    after = [ "${unitName}.service" ];
    requires = [ "${unitName}.service" ];
  };

  systemd.sockets.nix-daemon = {
    after = [ "${unitName}.service" ];
  };
}
