# nixos-unstable moved Cinnamon to services/desktop-managers/cinnamon.nix.
# That file assigns hardware.bluetooth.enable inside mkIf. The option
# still has to exist for the definition to type-check when enable is false.
#
# hosts/mail-vps/configuration.nix already drops
# services/hardware/bluetooth.nix (no Bluetooth radio; that module
# evaluated python3). It still disables the old
# services/x11/desktop-managers/cinnamon.nix path. The new path stays
# loaded unless this file is imported. Do not restore bluetooth.nix.
# Do not set hardware.bluetooth.enable true. This host does not run
# Cinnamon.
{
  disabledModules = [
    "services/desktop-managers/cinnamon.nix"
  ];
}
