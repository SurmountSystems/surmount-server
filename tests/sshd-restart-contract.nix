# Targeted sshd restart contract (not the 14-minute module-eval suite).
# Impure flake pin so nix-instantiate --eval --strict --builders '' --impure
# can eval this file. Named contract: a switch must not stop sshd
# (stopIfChanged false) and must restart sshd when the unit changes
# (restartIfChanged true). The comment must not say restart is skipped.
# Never embeds host SKUs, addresses, RAM, or guest disk sizes.
let
  flake = builtins.getFlake (toString ./..);
  system = builtins.currentSystem;
  inherit (flake.inputs.nixpkgs) lib;
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;
  netText = builtins.readFile ../modules/networking.nix;

  evalNetworking =
    extra:
    lib.nixosSystem {
      inherit system;
      modules = [
        ../modules/options.nix
        ../modules/networking.nix
        {
          system.stateVersion = "26.05";
          networking.hostName = "sshd-restart-eval";
          fileSystems."/" = {
            device = "nodev";
            fsType = "ext4";
          };
          boot.loader.grub.enable = false;
          services.openssh.enable = extra.openssh or true;
          surmount.enable = extra.enable or true;
        }
      ];
    };

  failedAssertions = e: builtins.filter (a: !a.assertion) e.config.assertions;
  sshd = e: e.config.systemd.services.sshd;

  t-sshd-restart-if-changed =
    let
      e = evalNetworking { };
    in
    assert failedAssertions e == [ ];
    assert lib.assertMsg (
      (sshd e).stopIfChanged == false
    ) "sshd.stopIfChanged must stay false; a switch must not stop sshd";
    assert lib.assertMsg (
      (sshd e).restartIfChanged == true
    ) "sshd.restartIfChanged must be true so a unit change restarts sshd";
    "t-sshd-restart-if-changed-ok";

  t-sshd-restart-source =
    assert lib.assertMsg (hasInfix "systemd.services.sshd.stopIfChanged = false;" netText)
      "modules/networking.nix must set systemd.services.sshd.stopIfChanged = false;";
    assert lib.assertMsg (hasInfix "systemd.services.sshd.restartIfChanged = true;" netText)
      "modules/networking.nix must set systemd.services.sshd.restartIfChanged = true;";
    assert lib.assertMsg (
      !(hasInfix "systemd.services.sshd.restartIfChanged = false;" netText)
    ) "modules/networking.nix must not set systemd.services.sshd.restartIfChanged = false;";
    assert lib.assertMsg (
      !(hasInfix "skips the unit" netText)
    ) "modules/networking.nix comment must not say restart is skipped";
    "t-sshd-restart-source-ok";
in
{
  ok =
    assert t-sshd-restart-if-changed == "t-sshd-restart-if-changed-ok";
    assert t-sshd-restart-source == "t-sshd-restart-source-ok";
    "ok";
}
