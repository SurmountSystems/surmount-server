# Dest (surmount-2) production vs builder resource reservation.
# Spec 5.3. Options live under surmount.ha.resources only.
# remote-builder.nix and lake.nix own builder and Lake units; they apply
# dest affinity, quota, memory, and disk guards when this enable is true.
# This module owns the production slice, loop mount, io_uring, budget
# assertions, and mkForce overlays so builder saturation cannot eat
# production CPU, memory, or disk.

{
  config,
  lib,
  ...
}:
let
  inherit (lib) mkEnableOption mkForce mkIf mkMerge mkOption types;
  cfg = config.surmount;
  res = cfg.ha.resources;
  rb = cfg.remoteBuilder;
  lake = cfg.lake;
  productionReserveMiB = 32 * 1024;
  overheadMiB = 4 * 1024;
  builderBudgetMiB =
    if res.totalMemoryMiB == null then
      0
    else
      res.totalMemoryMiB - productionReserveMiB - overheadMiB;
  builderMemoryMax = "${toString builderBudgetMiB}M";
  productionCpus = "0-15";
  builderCpus = "16-79";
  builderCpuQuota = "6400%";
  ioUringGid = 241;
  productionMount = "/srv/surmount-production";
  productionImage = "/srv/surmount-production.img";
  lakeBindSrc = "${productionMount}/lake";
  userSliceName = "user-${toString rb.uid}";
  admissionUsedPercent = 100 - res.admissionMinFreePercent;
  nixMinFreeBytes = res.nixMinFreeGiB * 1024 * 1024 * 1024;
  builderLimits = {
    AllowedCPUs = mkForce builderCpus;
    CPUQuota = mkForce builderCpuQuota;
    CPUWeight = mkForce 20;
    IOWeight = mkForce 20;
    MemoryMax = mkForce builderMemoryMax;
    MemoryHigh = mkForce builderMemoryMax;
    MemorySwapMax = mkForce 0;
  };
in
{
  options.surmount.ha.resources = {
    enable = mkEnableOption ''
      Reserve production CPU, memory, and I/O on dest (surmount-2).
      Builder scopes stay on the remaining cores. Default off.
    '';

    totalMemoryMiB = mkOption {
      type = types.nullOr types.ints.positive;
      default = null;
      description = ''
        Memory budget in MiB used to size the builder MemoryMax so
        production keeps 32 GiB plus system overhead. Required when
        enable is true. Host-local sets this. Not a published SKU.
      '';
    };

    productionImageSizeGiB = mkOption {
      type = types.ints.positive;
      default = 300;
      description = ''
        Declared dest production image size in GiB (spec 5.3). The
        loop mount is /srv/surmount-production.img. This module does
        not create or format the image. Provision is operator-owned.
        Tests may scale fake I/O.
      '';
    };

    admissionMinFreePercent = mkOption {
      type = types.ints.between 1 100;
      default = 15;
      description = ''
        Stop admitting new builder jobs at or below this free-space
        percent on the production mount. niced-builder refuses when
        used-percent is at least 100 minus this value.
      '';
    };

    nixMinFreeGiB = mkOption {
      type = types.ints.positive;
      default = 100;
      description = ''
        Refuse dest deploy and Nix store fill when /nix has less than
        this many GiB free (spec 5.3). Applied as nix.settings.min-free.
      '';
    };
  };

  config = mkIf (cfg.enable && res.enable) (mkMerge [
    {
      assertions = [
        {
          assertion = config.networking.hostName == "surmount-2";
          message = "surmount.ha.resources.enable is dest-only (networking.hostName must be surmount-2).";
        }
        {
          assertion = res.totalMemoryMiB != null;
          message = "surmount.ha.resources.totalMemoryMiB must be set when surmount.ha.resources.enable is true (host-local budget; not a published SKU).";
        }
        {
          assertion = builderBudgetMiB > 0;
          message = "surmount.ha.resources.totalMemoryMiB must leave a positive builder budget after 32 GiB production plus 4 GiB overhead.";
        }
        {
          assertion = res.productionImageSizeGiB == 300;
          message = "surmount.ha.resources.productionImageSizeGiB must stay 300 (spec 5.3). This module does not create the image.";
        }
        {
          assertion = res.admissionMinFreePercent == 15;
          message = "surmount.ha.resources.admissionMinFreePercent must stay 15 (stop builder admission below 15 percent free).";
        }
        {
          assertion = res.nixMinFreeGiB == 100;
          message = "surmount.ha.resources.nixMinFreeGiB must stay 100 (refuse deploy when /nix has less than 100 GiB free).";
        }
        {
          assertion = !(lib.hasInfix "/dev/shm" productionMount);
          message = "dest production mount must not be /dev/shm.";
        }
        {
          assertion = !(lib.hasInfix "/dev/shm" productionImage);
          message = "dest production image path must not be /dev/shm.";
        }
      ];

      users.groups.surmount-iouring.gid = ioUringGid;

      boot.kernel.sysctl = {
        "kernel.io_uring_disabled" = 0;
        "kernel.io_uring_group" = ioUringGid;
        "net.core.busy_poll" = 50;
        "net.core.busy_read" = 50;
        "vm.swappiness" = mkForce 0;
      };

      zramSwap.enable = false;
      swapDevices = mkForce [ ];

      # Pin builder option values that remote-builder.nix already reads
      # (niced-builder env, MemoryMax, CPUQuota, disk guard).
      surmount.remoteBuilder.memoryMax = mkForce builderMemoryMax;
      surmount.remoteBuilder.cpuQuota = mkForce builderCpuQuota;
      surmount.remoteBuilder.diskGuardPercent = mkForce admissionUsedPercent;
      surmount.remoteBuilder.diskGuardPath = mkForce productionMount;

      nix.settings.min-free = mkForce nixMinFreeBytes;

      systemd.slices.surmount-production = {
        description = "Surmount dest production reservation (ingress, mail, HA)";
        sliceConfig = {
          MemoryAccounting = true;
          CPUAccounting = true;
          IOAccounting = true;
          AllowedCPUs = productionCpus;
          CPUWeight = 10000;
          IOWeight = 10000;
          MemoryMin = "16G";
          MemoryLow = "32G";
          MemoryHigh = "32G";
          MemorySwapMax = 0;
        };
      };

      systemd.slices.surmount-builder.sliceConfig = builderLimits;

      systemd.slices.${userSliceName}.sliceConfig = {
        AllowedCPUs = mkForce builderCpus;
        CPUQuota = mkForce builderCpuQuota;
        CPUWeight = mkForce 20;
        IOWeight = mkForce 20;
        MemoryMax = mkForce builderMemoryMax;
        MemoryHigh = mkForce builderMemoryMax;
        MemorySwapMax = mkForce 0;
      };

      systemd.services.nix-daemon.serviceConfig = {
        Slice = mkForce "surmount-builder.slice";
        AllowedCPUs = mkForce builderCpus;
        CPUQuota = mkForce builderCpuQuota;
        CPUWeight = mkForce 20;
        IOWeight = mkForce 20;
        MemoryMax = mkForce builderMemoryMax;
        MemoryHigh = mkForce builderMemoryMax;
        MemorySwapMax = mkForce 0;
      };

      # Loop mount only. Do not fallocate or format a 300 GiB image here.
      fileSystems.${productionMount} = {
        device = productionImage;
        fsType = "ext4";
        options = [
          "loop"
          "noatime"
        ];
      };

      services.udev.extraRules = ''
        ACTION=="add|change", SUBSYSTEM=="block", KERNEL=="nvme*", ATTR{queue/scheduler}="none"
      '';
    }
    (mkIf rb.enable {
      users.users.${rb.user}.extraGroups = [ "surmount-iouring" ];
    })
    (mkIf lake.enable {
      assertions = [
        {
          assertion = !(lib.hasInfix "/dev/shm" lake.workDir);
          message = "surmount.lake.workDir must not be /dev/shm when dest HA resources are enabled.";
        }
        {
          assertion = !(lib.hasInfix "/dev/shm" lakeBindSrc);
          message = "dest Lake bind source must not be /dev/shm.";
        }
      ];

      systemd.slices.surmount-lake.sliceConfig = {
        AllowedCPUs = mkForce builderCpus;
        CPUWeight = mkForce 20;
        IOWeight = mkForce 20;
      };

      systemd.services.surmount-lake.serviceConfig = {
        AllowedCPUs = mkForce builderCpus;
        IOSchedulingClass = mkForce "idle";
        IOWeight = mkForce 20;
      };

      fileSystems.${lake.workDir} = {
        device = lakeBindSrc;
        fsType = "none";
        options = [ "bind" ];
        depends = [ productionMount ];
      };
    })
  ]);
}
