# Dest-eval: enable-true bus-relay overlay has generatedConfig
# dynamic_url_prefixes and surmount-bus-relay-admin.socket named fd.
# optionalToken-load from dest-eval-contracts. Token:
# bus-relay-admin-socket-ok
# Does not instantiate dest system.build.toplevel. Fake package stand-in.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 build .#checks.x86_64-linux.dest-eval-contracts
#
# Instantiate only. Do not just deploy.
{
  flake ? builtins.getFlake (toString ./..),
  ...
}:
let
  inherit (flake.inputs.nixpkgs) lib;
  pkgs = flake.inputs.nixpkgs.legacyPackages.x86_64-linux;
  sops-nix = flake.inputs.sops-nix;
  fakeRelay = pkgs.writeText "surmount-bus-relay-fake" "";
  cursorPrefix = "https://api2.cursor.sh/automations/webhook/";

  eval = lib.nixosSystem {
    system = "x86_64-linux";
    modules = [
      sops-nix.nixosModules.sops
      ../modules/options.nix
      ../modules/secrets.nix
      ../modules/bus-relay.nix
      {
        system.stateVersion = "26.05";
        networking.hostName = "bus-relay-admin-socket-dest-eval";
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
        surmount.enable = true;
        surmount.busRelay = {
          enable = true;
          package = fakeRelay;
        };
      }
    ];
  };

  cfg = eval.config;
  json = builtins.toJSON cfg.surmount.busRelay.generatedConfig;
  admin = cfg.systemd.sockets.surmount-bus-relay-admin or { };
  ac = admin.socketConfig or { };
in
if !(lib.hasInfix "dynamic_url_prefixes" json) then
  throw "bus-relay-admin-socket-dest-eval: generatedConfig toJSON must include dynamic_url_prefixes"
else if
  (cfg.surmount.busRelay.generatedConfig.dynamic_url_prefixes or null) != [ cursorPrefix ]
then
  throw "bus-relay-admin-socket-dest-eval: dynamic_url_prefixes default must be the Cursor prefix"
else if !(cfg.systemd.sockets ? surmount-bus-relay-admin) then
  throw "bus-relay-admin-socket-dest-eval: surmount-bus-relay-admin.socket must exist"
else if (ac.FileDescriptorName or null) != "admin" then
  throw "bus-relay-admin-socket-dest-eval: FileDescriptorName must be admin"
else if (ac.ListenStream or null) != "/run/surmount-bus-relay/admin.sock" then
  throw "bus-relay-admin-socket-dest-eval: ListenStream must be /run/surmount-bus-relay/admin.sock"
else if (ac.SocketUser or null) != "root" then
  throw "bus-relay-admin-socket-dest-eval: SocketUser must be root"
else if (ac.SocketGroup or null) != "surmount-bus-ingest" then
  throw "bus-relay-admin-socket-dest-eval: SocketGroup must be surmount-bus-ingest"
else if (ac.SocketMode or null) != "0660" then
  throw "bus-relay-admin-socket-dest-eval: SocketMode must be 0660"
else
  "bus-relay-admin-socket-ok"
