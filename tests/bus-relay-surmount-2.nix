# Git flake eval of nixosConfigurations.surmount-2: the
# surmount.busRelay.enable option exists and is false without host-local.
# git+file so gitignored host-local is not imported. Never a path: flake
# of this checkout. Does not instantiate the surmount-2 toplevel.
#
#   nix --option builders '' --option max-jobs 0 eval --raw --file tests/bus-relay-surmount-2.nix
#
# Throws until nixosConfigurations.surmount-2 imports modules/bus-relay.nix.
let
  flake = builtins.getFlake "git+file://${toString ./..}";
  host = flake.nixosConfigurations.surmount-2;
  opts = host.options;
  cfg = host.config;
in
if !(opts.surmount ? busRelay) then
  throw "nixosConfigurations.surmount-2 git flake eval: options.surmount.busRelay is missing (import bus-relay into the surmount-2 module list)"
else if !(opts.surmount.busRelay ? enable) then
  throw "nixosConfigurations.surmount-2 git flake eval: options.surmount.busRelay.enable is missing"
else if cfg.surmount.busRelay.enable != false then
  throw "nixosConfigurations.surmount-2 git flake eval: config.surmount.busRelay.enable must be false without host-local"
else
  "bus-relay-surmount-2-ok"
