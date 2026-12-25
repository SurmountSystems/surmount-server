# Hardened NixOS base + remote Nix builder for surmount-2.
# Private addressing, disk UUIDs, and SSH public keys live in the gitignored
# ./host-local-surmount-2/ overlay.

{
  config,
  lib,
  pkgs,
  ...
}:
{
  imports = [
    ../../nix/mail-vps-disable-toothspin.nix
    ../../nix/mail-vps-disable-home-assistant.nix
    ../../nix/mail-vps-disable-cinnamon.nix
    ../../nix/headless-hermetic.nix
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
      package = pkgs.lzbt-systemd;
    };
    # Lanzaboote's lzbt reads ${systemd.package}/lib/systemd/boot/efi/systemd-bootx64.efi
    # and installs it as the UEFI boot loader. The mail-host systemd overlay builds
    # systemd with -Dbootloader=disabled (bootloader=enabled needs pyelftools, and
    # Python is refused), so that file is absent and the live switch failed on
    # 2026-12-20. Keep PID 1 as the overlay systemd and add only the upstream
    # systemd-boot binary, taken from the cache.nixos.org build of upstream
    # systemd 262.2 (same version), pinned by NAR hash.
    systemd.package =
      let
        upstreamSystemdNar = pkgs.fetchurl {
          url = "https://cache.nixos.org/nar/0r5h1g7zm0kaymd4rc60vkyd7i1j9hzdpvw0dzp7c5ysgq009y02.nar.zst";
          hash = "sha256-PxsNrPZh8alKSIIS9eYzq7ynLm60RKBGxEYGyBS0Iq0=";
        };
        systemdBootEfi =
          pkgs.runCommand "surmount-2-systemd-bootx64-262.2.efi" { nativeBuildInputs = [ pkgs.zstd ]; }
            ''
              zstd -d -c ${upstreamSystemdNar} | ${pkgs.nix}/bin/nix-store --restore unpacked
              efi=unpacked/lib/systemd/boot/efi/systemd-bootx64.efi
              if [ ! -s "$efi" ]; then
                echo "systemd-bootx64.efi missing or empty in the upstream systemd NAR" >&2
                exit 1
              fi
              if [ "$(sha256sum "$efi" | cut -d' ' -f1)" != "08bceec2669ed307c471642dcb03fd36774724f950e1409c0dc59e8020c46e91" ]; then
                echo "systemd-bootx64.efi hash mismatch" >&2
                exit 1
              fi
              cp "$efi" "$out"
            '';
        base = pkgs.systemd;
      in
      # overrideAttrs keeps every systemd attribute (outputs, version,
      # passthru) and installs the boot loader file into the package's own
      # output, so references inside it point at this package.
      (base.overrideAttrs (old: {
        postInstall = (old.postInstall or "") + ''
          mkdir -p "$out/lib/systemd/boot/efi"
          cp ${systemdBootEfi} "$out/lib/systemd/boot/efi/systemd-bootx64.efi"
        '';
      }));

    # The overlay systemd is built with -Dbootloader=disabled, so it does not
    # ship example/systemd/system/systemd-boot-random-seed.service. Lanzaboote
    # still enables that unit, and NixOS then writes only its [Unit] and
    # environment lines. systemd refused to start it on 2026-12-20 ("Service
    # has no ExecStart=, ExecStop=, or SuccessAction=") and the switch rolled
    # back. Supply the upstream unit body here; bootctl is in the systemd
    # package's bin.
    systemd.services.systemd-boot-random-seed = {
      description = "Update Boot Loader Random Seed";
      documentation = [
        "man:systemd-boot-random-seed.service(8)"
        "man:random(4)"
      ];
      unitConfig = {
        DefaultDependencies = false;
        Conflicts = "shutdown.target";
      };
      after = [
        "local-fs.target"
        "systemd-random-seed.service"
      ];
      before = [
        "sysinit.target"
        "shutdown.target"
      ];
      unitConfig.ConditionVirtualization = "!container";
      serviceConfig = {
        Type = "oneshot";
        RemainAfterExit = true;
        ExecStart = "${config.systemd.package}/bin/bootctl --graceful random-seed";
      };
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

    # Leftover: dest host-local still binds /nix from /mnt/hdd/nix until Hunter
    # lands a dedicated UUID. That UUID does not exist until Hunter formats.
    assertions =
      lib.optionals (config.fileSystems ? "/nix") [
        {
          assertion = config.fileSystems."/nix".neededForBoot;
          message = "surmount-2 fileSystems.\"/nix\".neededForBoot must be true when fileSystems.\"/nix\" is set.";
        }
        {
          assertion = config.fileSystems."/nix".fsType == "ext4";
          message = "surmount-2 fileSystems.\"/nix\".fsType must be ext4 when fileSystems.\"/nix\" is set.";
        }
        {
          assertion = config.fileSystems."/nix".device != (config.fileSystems."/mnt/hdd".device or "");
          message = "surmount-2 fileSystems.\"/nix\".device must not equal fileSystems.\"/mnt/hdd\".device when fileSystems.\"/nix\" is set.";
        }
        {
          assertion = config.fileSystems."/nix".device != (config.fileSystems."/".device or "");
          message = "surmount-2 fileSystems.\"/nix\".device must not equal fileSystems.\"/\".device when fileSystems.\"/nix\" is set.";
        }
        {
          assertion = !(lib.elem "bind" (config.fileSystems."/nix".options or [ ]));
          message = "surmount-2 fileSystems.\"/nix\".options must not include bind when fileSystems.\"/nix\" is set.";
        }
        {
          assertion = !(lib.elem "/mnt/hdd" (config.fileSystems."/nix".depends or [ ]));
          message = "surmount-2 fileSystems.\"/nix\".depends must not contain \"/mnt/hdd\" when fileSystems.\"/nix\" is set.";
        }
      ]
      ++ lib.optionals (config.fileSystems ? "/home") [
        {
          assertion = lib.elem "/mnt/surmount-home" (config.fileSystems."/home".depends or [ ]);
          message = "surmount-2 fileSystems.\"/home\".depends must contain \"/mnt/surmount-home\" when fileSystems.\"/home\" is set.";
        }
        {
          assertion = !(config.fileSystems."/home".neededForBoot or false);
          message = "surmount-2 fileSystems.\"/home\".neededForBoot must be false when fileSystems.\"/home\" is set.";
        }
        {
          assertion = lib.elem "bind" (config.fileSystems."/home".options or [ ]);
          message = "surmount-2 fileSystems.\"/home\".options must include bind when fileSystems.\"/home\" is set.";
        }
        {
          assertion = config.fileSystems."/home".device == "/mnt/surmount-home/home";
          message = "surmount-2 fileSystems.\"/home\".device must be /mnt/surmount-home/home when fileSystems.\"/home\" is set.";
        }
      ]
      ++ lib.optionals (config.fileSystems ? "/var") [
        {
          assertion = lib.elem "/mnt/surmount-var" (config.fileSystems."/var".depends or [ ]);
          message = "surmount-2 fileSystems.\"/var\".depends must contain \"/mnt/surmount-var\" when fileSystems.\"/var\" is set.";
        }
        {
          assertion = config.fileSystems."/var".neededForBoot;
          message = "surmount-2 fileSystems.\"/var\".neededForBoot must be true when fileSystems.\"/var\" is set.";
        }
        {
          assertion = lib.elem "bind" (config.fileSystems."/var".options or [ ]);
          message = "surmount-2 fileSystems.\"/var\".options must include bind when fileSystems.\"/var\" is set.";
        }
        {
          assertion = config.fileSystems."/var".device == "/mnt/surmount-var/var";
          message = "surmount-2 fileSystems.\"/var\".device must be /mnt/surmount-var/var when fileSystems.\"/var\" is set.";
        }
      ];

    systemd.services.nix-daemon.environment.TMPDIR = "/nix/tmp";
    systemd.tmpfiles.rules = [ "d /nix/tmp 1777 root root -" ];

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
      mailHostCpu.enable = true;
      mailHostCpu.arch = "x86-64-v4";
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
        maxJobs = lib.mkDefault 80;
        buildCores = lib.mkDefault 80;
        diskGuardPercent = lib.mkDefault 95;
      };
      scram = {
        availFloorGiB = 32;
        logIdle = false;
        pollIntervalSecs = 1;
      };
    };

    # Shell hygiene matching mail-vps (no Python man-page cache).
    programs.fish.enable = true;
    programs.fish.generateCompletions = false;
    programs.fish.package = pkgs.fish.override { usePython = false; };
    programs.fish.interactiveShellInit = "set -g fish_greeting";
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
      rsync
      sbctl
      openssl
      sbsigntool
      # Full Rust 1.100.1 + cargo/linker dev suite so remote builds and tests
      # run on surmount-2's 80 cores instead of horizon's 8-core laptop.
      rustc
      cargo
      clippy
      rustfmt
      cargo-nextest
      cargo-audit
      cargo-deny
      cargo-edit
      cargo-fuzz
      cargo-geiger
      cargo-vet
      cargo-clean-all
      cargo-duplicates
      cargo-binutils
      cargo-llvm-cov
      cargo-machete
      cargo-expand
      cargo-semver-checks
      cargo-outdated
      cargo-bloat
      cargo-watch
      mold
      lld
      clang
      llvm
      pkg-config
      just
      sccache
      mdbook
      wasm-pack
    ];
  };
}
