# Hardened NixOS base + remote Nix builder for surmount-2.
# Private addressing, disk UUIDs, and SSH public keys live in the gitignored
# ./host-local-surmount-2/ overlay.

{
  config,
  lib,
  pkgs,
  ...
}:
let
  # Replacement for nixos/modules/system/activation/pre-switch-check.nix
  # without writeShellApplication (which pulls shellcheck/Haskell).
  preSwitchCheckScript = lib.concatLines (
    lib.mapAttrsToList (name: text: ''
      # pre-switch check ${name}
      set +e
      (
        set -eu
        ${text}
      )
      _rc=$?
      set -e
      if [ "$_rc" -ne 0 ]; then
        echo "Pre-switch check '${name}' failed" >&2
        exit 1
      fi
    '') config.system.preSwitchChecks
  );
in
{
  imports = [
    ../../nix/mail-vps-disable-toothspin.nix
    ../../nix/mail-vps-disable-home-assistant.nix
    ../../nix/mail-vps-disable-cinnamon.nix
  ];

  disabledModules = [
    "services/hardware/bluetooth.nix"
    "services/torrent/transmission.nix"
    "services/networking/harmonia.nix"
    "services/web-apps/mattermost.nix"
    "services/networking/pdns-recursor.nix"
    "services/monitoring/prometheus/xmpp-alerts.nix"
    "services/desktop-managers/gnome.nix"
    "services/desktop-managers/cosmic.nix"
    "services/desktop-managers/budgie.nix"
    "services/desktop-managers/pantheon.nix"
    "services/desktop-managers/lomiri.nix"
    "services/x11/desktop-managers/cinnamon.nix"
    "hardware/xpadneo.nix"
    "hardware/facter/bluetooth.nix"
    "programs/gpaste.nix"
    "programs/wayland/noctalia.nix"
    "services/x11/display-managers/lightdm-greeters/lomiri.nix"
    "services/x11/desktop-managers/phosh.nix"
    "services/desktop-managers/phosh.nix"
    "services/networking/ncdns.nix"
    "system/boot/systemd/tpm2.nix"
    "system/boot/kexec.nix"
    "system/activation/pre-switch-check.nix"
  ];

  options.system.preSwitchChecks = lib.mkOption {
    default = { };
    type = lib.types.attrsOf lib.types.str;
    description = ''
      Shell fragments run before a switch to this system. A failing
      fragment aborts the switch.
    '';
  };

  options.system.preSwitchChecksScript = lib.mkOption {
    type = lib.types.pathInStore;
    internal = true;
    readOnly = true;
    default = lib.getExe (pkgs.writeShellScriptBin "pre-switch-checks" preSwitchCheckScript);
  };

  config = {

    networking.hostName = lib.mkDefault "surmount-2";
    system.stateVersion = "26.05";

    time.timeZone = "America/Denver";
    i18n.defaultLocale = "en_US.UTF-8";

    # Preserve SHC's lanzaboote UEFI boot chain (/var/lib/sbctl) and serial console.
    # No systemd.debug-shell=1.
    boot.loader.systemd-boot.enable = lib.mkForce false;
    boot.loader.efi.canTouchEfiVariables = true;
    boot.lanzaboote = {
      enable = true;
      pkiBundle = "/var/lib/sbctl";
      allowUnsigned = false;
      autoGenerateKeys.enable = false;
      autoEnrollKeys.enable = false;
    };
    boot.kernelParams = [
      "console=tty0"
      "console=ttyS1,115200n8"
      "page_alloc.shuffle=1"
    ];
    boot.initrd.availableKernelModules = [
      "ahci"
      "sd_mod"
      "nvme"
      "virtio_pci"
      "virtio_blk"
      "virtio_scsi"
    ];

    # Fallback root/ESP mounts for pure flake eval when host-local-surmount-2 is absent.
    fileSystems."/" = lib.mkDefault {
      device = "/dev/disk/by-partlabel/disk-system-root";
      fsType = "ext4";
    };
    fileSystems."/boot" = lib.mkDefault {
      device = "/dev/disk/by-partlabel/disk-system-ESP";
      fsType = "vfat";
      options = [ "umask=0077" ];
    };
    swapDevices = lib.mkDefault [ ];

    # Static scripted networking is provided by host-local-surmount-2/network.nix.
    networking.useDHCP = lib.mkDefault false;
    services.resolved = {
      enable = true;
      settings.Resolve = {
        DNSOverTLS = "opportunistic";
        FallbackDNS = [ ];
      };
    };

    # Firewall: SSH (TCP 22) only. Eternal Terminal is disabled on this base profile.
    networking.firewall = {
      enable = true;
      logRefusedConnections = true;
      allowedTCPPorts = [ 22 ];
    };
    systemd.services.firewall.serviceConfig = {
      SyslogIdentifier = "firewall";
      LogRateLimitIntervalSec = "30s";
      LogRateLimitBurst = 50000;
    };

    # Keep sshd and eno1 addressing alive across nixos-rebuild / deploy-rs switches.
    systemd.services.sshd.stopIfChanged = false;
    systemd.services.sshd.restartIfChanged = true;
    systemd.services.network-addresses-eno1 = lib.mkIf (config.networking.interfaces ? eno1) {
      stopIfChanged = false;
      restartIfChanged = false;
    };

    # Declarative users; disable root password login.
    users.mutableUsers = lib.mkDefault (config.users.users.root.openssh.authorizedKeys.keys == [ ]);
    users.users.root.hashedPassword = "!";

    # Base Surmount hardening, logging, and remote Nix builder (no mail/web/splora).
    surmount = {
      enable = true;
      # x86-64-v3 source builds, same as mail-vps.
      mailHostCpu.enable = true;
      # No management UI on this base host. Left at its default (true),
      # remote-builder would define an empty surmount-management-ui unit.
      managementUi.enable = false;
      hardening = {
        enable = true;
        allowPasswordAuth = false;
        qemuGuestAgent.enable = false;
        eternalTerminal.enable = false;
      };
      logging.enable = true;
      remoteBuilder = {
        enable = true;
        memoryMax = lib.mkDefault "384G";
        cpuQuota = lib.mkDefault "auto";
        maxJobs = lib.mkDefault 40;
        buildCores = lib.mkDefault 40;
        diskGuardPercent = lib.mkDefault 95;
      };
    };

    # Shell hygiene matching mail-vps (no Python man-page cache).
    programs.fish.enable = true;
    programs.fish.generateCompletions = false;
    programs.fish.package = pkgs.fish.override { usePython = false; };
    users.users.root.shell = config.programs.fish.package;

    documentation.nixos.enable = false;
    documentation.man.cache.enable = false;
    documentation.man.cache.generateAtRuntime = false;
    fonts.fontconfig.enable = false;

    nix.settings = {
      experimental-features = [
        "nix-command"
        "flakes"
      ];
      trusted-users = lib.mkForce [ "root" ];
      extra-trusted-users = lib.mkForce [ ];
      # Merges with surmount-remote and gccarch-x86-64-v3 from modules/remote-builder.nix.
      extra-system-features = [ "gccarch-x86-64-v4" ];
      substituters = [ "https://cache.nixos.org" ];
      trusted-public-keys = [
        "cache.nixos.org-1:6NCHdD59X431o0gWypbMrAURkbJ16ZPMQFGspcDShjY="
        "surmount-builder-1:2wSqYlhUy5k5Sd7qixG6sHxkOt6CU3IIL8Ty3ZKC01I="
      ];
    };

    nixpkgs.config.allowUnfree = false;

    environment.systemPackages = with pkgs; [
      vim
      curl
      dig
      tcpdump
      (git.override {
        pythonSupport = false;
        rustSupport = false;
      })
      tokei
      fio
      sysstat
      ripgrep
      sbctl
      openssl
      sbsigntool
    ];
  };
}
