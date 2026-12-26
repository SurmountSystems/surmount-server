# Shared NixOS base for dest (surmount-2) and mail-vps.
# Host-specific boot, networking, users, and surmount.* stay in each host file.
# dest keeps the NixOS activation pre-switch check in its own disabledModules.
{
  config,
  lib,
  pkgs,
  ...
}:
{
  imports = [
    ./mail-vps-disable-toothspin.nix
    ./mail-vps-disable-home-assistant.nix
    ./mail-vps-disable-cinnamon.nix
    ./headless-hermetic.nix
  ];

  # Always-imported modules that evaluate python3 or assign
  # hardware.bluetooth. Do not restore bluetooth.nix.
  disabledModules = [
    "services/hardware/bluetooth.nix" # No Bluetooth radio. hardware.bluetooth.enable is not set true.
    "services/torrent/transmission.nix" # No BitTorrent client. services.transmission.enable is not set true.
    "services/networking/harmonia.nix" # No Nix binary cache. services.harmonia.cache.enable is not set true.
    "services/web-apps/mattermost.nix" # No chat server. services.mattermost.enable is not set true.
    "services/networking/pdns-recursor.nix" # DNS client only. services.pdns-recursor.enable is not set true.
    "services/monitoring/prometheus/xmpp-alerts.nix" # No Alertmanager XMPP hook. services.prometheus.xmpp-alerts.enable is not set true.
    "services/desktop-managers/gnome.nix" # No GNOME desktop. services.desktopManager.gnome.enable is not set true.
    "services/desktop-managers/cosmic.nix" # No COSMIC desktop. services.desktopManager.cosmic.enable is not set true.
    "services/desktop-managers/budgie.nix" # No Budgie desktop. services.desktopManager.budgie.enable is not set true.
    "services/desktop-managers/pantheon.nix" # No Pantheon desktop. services.desktopManager.pantheon.enable is not set true.
    "services/desktop-managers/lomiri.nix" # No Lomiri shell. services.desktopManager.lomiri.enable is not set true.
    "services/x11/desktop-managers/cinnamon.nix" # No Cinnamon desktop. services.xserver.desktopManager.cinnamon.enable is not set true.
    "hardware/xpadneo.nix" # No Xbox controller. hardware.xpadneo.enable is not set true.
    "hardware/facter/bluetooth.nix" # No Facter Bluetooth probe. hardware.facter.detected.bluetooth.enable is not set true.
    "programs/gpaste.nix" # No clipboard manager. programs.gpaste.enable is not set true.
    "programs/wayland/noctalia.nix" # No Wayland shell. programs.noctalia.enable is not set true.
    "services/x11/display-managers/lightdm-greeters/lomiri.nix" # No LightDM. services.xserver.displayManager.lightdm.greeters.lomiri.enable is not set true.
    # nixos-26.05 still imports this path. Disabling only the 26.11 path
    # leaves this file loaded, and it assigns services.gnome.core-os-services
    # after gnome.nix (which declares that option) is dropped.
    "services/x11/desktop-managers/phosh.nix" # No phone shell. services.xserver.desktopManager.phosh.enable is not set true.
    "services/desktop-managers/phosh.nix" # No phone shell. services.desktopManager.phosh.enable is not set true. The module moved out of services/x11 on release-26.11 and assigns services.gnome.core-os-services.
    "services/networking/ncdns.nix" # No Namecoin DNS bridge. services.ncdns.enable is not set true.
    "system/boot/systemd/tpm2.nix" # No TPM2 measured boot. systemd.tpm2.enable is not set true.
    "system/boot/kexec.nix" # No kexec reboot. boot.kexec.enable is not set true, and the default evaluates pkgs.kexec-tools.
  ];

  # New installs track the flake host channel (nixos-unstable). stateVersion stays 26.05.
  # Do not change stateVersion on a live box without reading NixOS release notes.
  system.stateVersion = "26.05";

  time.timeZone = "America/Denver";
  i18n.defaultLocale = "en_US.UTF-8";

  # Fish 4 is the Rust rewrite. usePython stays off so the host
  # closure does not gain a Python build for man pages.
  programs.fish.enable = true;
  programs.fish.generateCompletions = false;
  programs.fish.package = pkgs.fish.override { usePython = false; };
  programs.fish.interactiveShellInit = "set -g fish_greeting";
  users.users.root.shell = config.programs.fish.package;

  # fish.nix mkDefault-true for man cache when fish is enabled. That starts
  # mandb over every system package and reaches python3. Completions are off.
  # A plain false beats fish's mkDefault. Do not rebind python3.
  documentation.man.cache.enable = false;
  documentation.man.cache.generateAtRuntime = false;

  # nixos-render-docs is a Python application. These hosts do not
  # install the NixOS HTML manual or the configuration man page that
  # renderer builds.
  documentation.nixos.enable = false;

  # Fontconfig 2.17.1 configure probes Python.
  fonts.fontconfig.enable = false;

  nix.settings = {
    experimental-features = [
      "nix-command"
      "flakes"
    ];
    # Root only. No @wheel and no extra-trusted-users (nixbuilder is an
    # untrusted builder). mkForce replaces the NixOS default list
    # instead of merging with it. modules/hardening.nix asserts this.
    trusted-users = lib.mkForce [ "root" ];
    # host-local still sets extra-trusted-users = [ "nixbuilder" ].
    # mkForce empties it here so host-local cannot widen daemon trust.
    extra-trusted-users = lib.mkForce [ ];
    substituters = [
      "https://cache.nixos.org"
    ];
    trusted-public-keys = [
      "cache.nixos.org-1:6NCHdD59X431o0gWypbMrAURkbJ16ZPMQFGspcDShjY="
      "surmount-builder-1:2wSqYlhUy5k5Sd7qixG6sHxkOt6CU3IIL8Ty3ZKC01I="
    ];
  };

  nixpkgs.config.allowUnfree = false;

  environment.systemPackages = with pkgs; [
    # This nixpkgs vim is the small editor. It does not take an
    # interpreter-feature argument. vim-full is the package that
    # defaults that feature on, and these hosts do not install it.
    vim
    curl
    dig
    tcpdump
    # nixos-26.05 git defaults pythonSupport to true, which installs
    # the interpreter. rustSupport pulls cargo, and cargo's build
    # input is that same interpreter. Both flags stay off.
    (git.override {
      pythonSupport = false;
      rustSupport = false;
    })
    tokei
    fio
    sysstat
    ripgrep
  ];
}
