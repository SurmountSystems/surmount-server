# nixos-unstable nixos/modules/module-list.nix always imports
# services/home-automation/home-assistant.nix. That file assigns
# hardware.bluetooth.enable inside mkIf cfg.enable (home-assistant.nix
# config block). The option still has to exist for the definition to
# type-check when enable is false.
#
# hosts/mail-vps/configuration.nix already drops
# services/hardware/bluetooth.nix (no Bluetooth radio; that module
# evaluated python3). Do not restore it. Do not set
# hardware.bluetooth.enable true. This host does not run Home Assistant.
{
  disabledModules = [
    "services/home-automation/home-assistant.nix"
  ];
}
