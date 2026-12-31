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
    ../../nix/shared-host-base.nix
    # dest-only: recovery L2 owns nix/surmount-2-nixos-modules.nix, which
    # currently omits this module. Do not import ../modules (mail stack).
    ../../modules/eternal-terminal.nix
  ];

  # Shared disabledModules live in nix/shared-host-base.nix.
  # dest-only: drop the pre-switch-check (shared module does not).
  disabledModules = [
    "system/activation/pre-switch-check.nix"
  ];

  config = {

    networking.hostName = lib.mkDefault "surmount-2";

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

    # SER-46: targeted Linux 6.18.71 for CVE-2026-157840 (ConfusedTCP).
    # Pinned nixpkgs ships linux_6_18 = 6.18.67; do not bump flake.lock for this.
    # linuxPackages.kernel is the mainline.nix package. Its .override accepts
    # argsOverride, which mainline.nix merges after it sets src, version and
    # modDirVersion, so buildLinux runs again with 6.18.71 and regenerates
    # configurePhase, preUnpack, postInstall and stripExclude with
    # lib/modules/6.18.71. overrideAttrs only renamed the derivation and left
    # modDirVersion 6.18.67 baked into those phases, which failed the build.
    # The Surmount linuxPackages overlay (CONFIG_RUST unset, bpf_doc.py
    # postPatch) is kept because it wraps the kernel with overrideAttrs.
    boot.kernelPackages =
      let
        kernel = pkgs.linuxPackages.kernel.override (prevArgs: {
          argsOverride = (prevArgs.argsOverride or { }) // {
            version = "6.18.71";
            modDirVersion = "6.18.71";
            src = pkgs.fetchurl {
              url = "https://cdn.kernel.org/pub/linux/kernel/v6.x/linux-6.18.71.tar.xz";
              hash = "sha256-0RyBFHxixeeUl6WyHFPhV8x2/8p2i2d/UthDNmSJZTY=";
            };
          };
        });
      in
      pkgs.linuxPackages.extend (_final: _prev: { kernel = kernel; });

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

    # Firewall: SSH (TCP 22). Eternal Terminal (TCP 2022) is opened by
    # modules/eternal-terminal.nix when hardening.eternalTerminal.enable.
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
        eternalTerminal.enable = true;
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
        watchDisks = [
          "/mnt/hdd"
          "/nix"
          "/"
          "/tmp"
        ];
        diskCeilingPct = 90;
      };
    };

    environment.systemPackages = with pkgs; [
      rsync
      sbctl
      openssl
      sbsigntool
      # Full Rust 1.101.0 + cargo/linker dev suite so remote builds and tests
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
