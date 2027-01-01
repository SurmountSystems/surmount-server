# Dest-eval: fleet-scanner timer default-off, OnCalendar when enabled,
# no network listener. Fake package stand-in (eval strings only).
# optionalToken-load from dest-eval-contracts. Tokens:
#   fleet-scanner-timer-default-off
#   fleet-scanner-timer-oncalendar-when-enabled
#   fleet-scanner-timer-no-network-listener
#   fleet-scanner-package-attr-present (omitted until CLI overlay exists)
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 build .#checks.x86_64-linux.dest-eval-contracts
#
# Instantiate only. Do not nix build the crate. Do not just deploy.
{
  flake ? builtins.getFlake (toString ./..),
  pkgs ? flake.inputs.nixpkgs.legacyPackages.x86_64-linux,
  lib ? flake.inputs.nixpkgs.lib,
  ...
}:
let
  fakePkg = pkgs.writeText "fleet-scanner-fake" "";
  moduleText = builtins.readFile ../modules/fleet-scanner.nix;
  defaultText = builtins.readFile ../modules/default.nix;
  packagePath = ../nix/packages/fleet-scanner.nix;

  asList =
    v:
    if v == null then
      [ ]
    else if builtins.isList v then
      v
    else
      [ v ];

  evalFleetAt =
    {
      surmountEnable ? true,
      fleetScanner ? { },
    }:
    lib.nixosSystem {
      system = "x86_64-linux";
      modules = [
        ../modules/options.nix
        ../modules/fleet-scanner.nix
        {
          system.stateVersion = "26.05";
          networking.hostName = "fleet-scanner-timer-eval";
          fileSystems."/" = {
            device = "nodev";
            fsType = "ext4";
          };
          boot.loader.grub.enable = false;
          surmount = {
            enable = surmountEnable;
            fleetScanner = fleetScanner;
          };
        }
      ];
    };

  failedMessages = e: map (a: a.message) (builtins.filter (a: !a.assertion) e.config.assertions);

  timerPresent = e: e.config.systemd.timers ? surmount-fleet-scanner;
  servicePresent = e: e.config.systemd.services ? surmount-fleet-scanner;
  socketPresent = e: e.config.systemd.sockets ? surmount-fleet-scanner;

  off = evalFleetAt { };
  on = evalFleetAt {
    fleetScanner = {
      enable = true;
      package = fakePkg;
    };
  };

  svc = on.config.systemd.services.surmount-fleet-scanner;
  sc = svc.serviceConfig;
  timer = on.config.systemd.timers.surmount-fleet-scanner;
  fam = asList (sc.RestrictAddressFamilies or [ ]);
  execStart = toString (sc.ExecStart or "");

  familiesHasInet =
    builtins.any (f: f == "AF_INET" || f == "AF_INET6") fam
    || lib.hasInfix "AF_INET" (toString fam);

  packageAttrPresent = (pkgs ? fleet-scanner) || builtins.pathExists packagePath;

  fleet-scanner-timer-default-off =
    if failedMessages off != [ ] then
      throw "fleet-scanner-timer-default-off: default-off eval must have no failed assertions"
    else if off.config.surmount.fleetScanner.enable != false then
      throw "fleet-scanner-timer-default-off: surmount.fleetScanner.enable must default false"
    else if timerPresent off then
      throw "fleet-scanner-timer-default-off: timer must be absent when enable is false"
    else if servicePresent off then
      throw "fleet-scanner-timer-default-off: oneshot must be absent when enable is false"
    else if socketPresent off then
      throw "fleet-scanner-timer-default-off: no socket unit when enable is false"
    else if !(lib.hasInfix "./fleet-scanner.nix" defaultText) then
      throw "fleet-scanner-timer-default-off: modules/default.nix must import ./fleet-scanner.nix"
    else
      "fleet-scanner-timer-default-off";

  fleet-scanner-timer-oncalendar-when-enabled =
    if failedMessages on != [ ] then
      throw "fleet-scanner-timer-oncalendar-when-enabled: enable-true eval must have no failed assertions"
    else if !(timerPresent on) then
      throw "fleet-scanner-timer-oncalendar-when-enabled: systemd.timers.surmount-fleet-scanner must exist"
    else if !(servicePresent on) then
      throw "fleet-scanner-timer-oncalendar-when-enabled: systemd.services.surmount-fleet-scanner must exist"
    else if (sc.Type or null) != "oneshot" then
      throw "fleet-scanner-timer-oncalendar-when-enabled: Type must be oneshot"
    else if (timer.timerConfig.OnCalendar or "") == "" then
      throw "fleet-scanner-timer-oncalendar-when-enabled: OnCalendar must be set"
    else if (timer.timerConfig.OnCalendar or null) != on.config.surmount.fleetScanner.onCalendar then
      throw "fleet-scanner-timer-oncalendar-when-enabled: OnCalendar must match surmount.fleetScanner.onCalendar"
    else if !(builtins.elem "timers.target" (timer.wantedBy or [ ])) then
      throw "fleet-scanner-timer-oncalendar-when-enabled: timer must be wantedBy timers.target"
    else if !(lib.hasInfix "/bin/fleet-scanner" execStart) then
      throw "fleet-scanner-timer-oncalendar-when-enabled: ExecStart must be bin/fleet-scanner"
    else if !(lib.hasInfix "OnCalendar" moduleText) then
      throw "fleet-scanner-timer-oncalendar-when-enabled: module must set OnCalendar"
    else
      "fleet-scanner-timer-oncalendar-when-enabled";

  fleet-scanner-timer-no-network-listener =
    if socketPresent on then
      throw "fleet-scanner-timer-no-network-listener: systemd.sockets.surmount-fleet-scanner must not exist"
    else if socketPresent off then
      throw "fleet-scanner-timer-no-network-listener: no socket unit when default-off"
    else if sc ? ListenStream then
      throw "fleet-scanner-timer-no-network-listener: service must not set ListenStream"
    else if (svc.serviceConfig.ListenStream or null) != null then
      throw "fleet-scanner-timer-no-network-listener: ListenStream must be absent"
    else if familiesHasInet then
      throw "fleet-scanner-timer-no-network-listener: RestrictAddressFamilies must not include AF_INET or AF_INET6"
    else if (sc.PrivateNetwork or false) != true then
      throw "fleet-scanner-timer-no-network-listener: PrivateNetwork must be true"
    else if !(lib.hasInfix "MUST NOT open a network listener" moduleText) then
      throw "fleet-scanner-timer-no-network-listener: module must state no network listener"
    else
      "fleet-scanner-timer-no-network-listener";

  tokens = [
    fleet-scanner-timer-default-off
    fleet-scanner-timer-oncalendar-when-enabled
    fleet-scanner-timer-no-network-listener
  ]
  ++ lib.optional packageAttrPresent "fleet-scanner-package-attr-present";
in
{
  ok = tokens;
}
