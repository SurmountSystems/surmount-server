# nixos-unstable nixos/modules/module-list.nix always imports
# services/audio/toothspin.nix (host nixpkgs store
# /nix/store/qirj7djbjyllw5lnpn3xl1wy15lmyrvp-source, module-list.nix
# line 486). That file assigns hardware.bluetooth inside
# lib.mkIf config.services.toothspin.enable (toothspin.nix lines 59-77).
# The option still has to exist for the definition to type-check when
# enable is false.
#
# hosts/mail-vps/configuration.nix already drops
# services/hardware/bluetooth.nix (no Bluetooth radio; that module
# evaluated python3). Do not restore it. Do not set
# hardware.bluetooth.enable true. This host does not run ToothSpin.
{
  disabledModules = [
    "services/audio/toothspin.nix"
  ];
}
