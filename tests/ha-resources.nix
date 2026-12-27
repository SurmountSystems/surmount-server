# Dest-eval contracts for modules/ha-resources.nix plus dest wiring in
# modules/remote-builder.nix and modules/lake.nix (L2-2B / 2b-2).
# Named dest dest-eval tokens:
#   dest_cpu_quota_and_affinity_applied
#   dest_iouring_sqpoll_and_idle_poll_applied
#   dest_memory_high_and_swap_disabled
#   dest_lake_mounts_and_scheduler
#
# Spec 5.3: production AllowedCPUs=0-15, CPUWeight=10000, MemoryMin=16G,
# MemoryLow=32G, IOWeight=10000. Builder AllowedCPUs=16-79, CPUWeight=20,
# CPUQuota=6400%, IOWeight=20. Builder MemoryMax from totalMemoryMiB
# leaving 32 GiB plus overhead. Do not put Lake work on /dev/shm.
#
# Call from flake (L2-REG dest-eval-contracts):
#   import ./tests/ha-resources.nix { inherit pkgs lib; }
# Returns { ok = [ "dest_..." ... ]; } or throws on a failed assert.
#
# Standalone:
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --impure --raw --file tests/ha-resources.nix
#
# Does not import flake.nix or tests/module-eval.nix.

let
  call =
    {
      pkgs,
      lib,
    }:
    let
      # Eval fixture for reservation arithmetic. Not a published guest size.
      evalBudgetMiB = 65536;
      productionReserveMiB = 32 * 1024;
      overheadMiB = 4 * 1024;
      expectBuilderMiB = evalBudgetMiB - productionReserveMiB - overheadMiB;
      expectBuilderMemoryMax = "${toString expectBuilderMiB}M";
      lakeWorkDir = "/var/lib/surmount-lake";
      productionMount = "/srv/surmount-production";
      lakeBindSrc = "${productionMount}/lake";
      builderUid = 1987;
      userSliceName = "user-${toString builderUid}";
      ioUringGid = 241;

      asStr =
        v:
        if v == null then
          ""
        else if builtins.isList v then
          lib.concatMapStringsSep " " (x: if builtins.isString x then x else toString x) v
        else
          toString v;

      hasOpt =
        hay: needle:
        let
          h = asStr hay;
        in
        h != "" && lib.hasInfix needle h;

      evalDest =
        extraSurmount:
        lib.nixosSystem {
          system = pkgs.stdenv.hostPlatform.system;
          modules = [
            ../modules/options.nix
            ../modules/ha-resources.nix
            ../modules/remote-builder.nix
            ../modules/lake.nix
            ../modules/scram.nix
            ../modules/swapfile.nix
            {
              nixpkgs.overlays = [
                (_final: prev: {
                  surmount-niced-builder = prev.writeShellScriptBin "surmount-niced-builder" "exit 0";
                  surmount-scram = prev.writeShellScriptBin "surmount-scram" "exit 0";
                })
              ];
              system.stateVersion = "26.05";
              networking.hostName = "surmount-2";
              fileSystems."/" = {
                device = "nodev";
                fsType = "ext4";
              };
              boot.loader.grub.enable = false;
              surmount = {
                enable = true;
                scram.availFloorGiB = 32;
                remoteBuilder.enable = true;
                lake.enable = true;
                lake.package = pkgs.writeShellScriptBin "lake" "exit 0";
                lake.workDir = lakeWorkDir;
                ha.resources.enable = true;
                ha.resources.totalMemoryMiB = evalBudgetMiB;
              }
              // extraSurmount;
            }
          ];
        };

      e = evalDest { };
      failed = builtins.filter (a: !a.assertion) e.config.assertions;
      daemon = (e.config.systemd.services.nix-daemon or { }).serviceConfig or { };
      builderSlice = e.config.systemd.slices.surmount-builder.sliceConfig or { };
      userSlice = e.config.systemd.slices.${userSliceName}.sliceConfig or { };
      productionSlice = e.config.systemd.slices.surmount-production.sliceConfig or { };
      lakeSvc = (e.config.systemd.services.surmount-lake or { }).serviceConfig or { };
      lakeSlice = e.config.systemd.slices.surmount-lake.sliceConfig or { };
      sysctl = e.config.boot.kernel.sysctl or { };
      udevRules = e.config.services.udev.extraRules or "";
      lakeFs = e.config.fileSystems.${lakeWorkDir} or { };
      prodFs = e.config.fileSystems.${productionMount} or { };
      scramStart = asStr (
        (e.config.systemd.services.surmount-scram or { }).serviceConfig.ExecStart or null
      );
      ioGroup = e.config.users.groups.surmount-iouring or { };

      dest_cpu_quota_and_affinity_applied =
        if failed != [ ] then
          throw "dest_cpu_quota_and_affinity_applied: dest HA resources eval has failed assertions"
        else if asStr (productionSlice.AllowedCPUs or null) != "0-15" then
          throw "dest_cpu_quota_and_affinity_applied: surmount-production.slice AllowedCPUs must be 0-15"
        else if asStr (productionSlice.CPUWeight or null) != "10000" then
          throw "dest_cpu_quota_and_affinity_applied: surmount-production.slice CPUWeight must be 10000"
        else if asStr (productionSlice.IOWeight or null) != "10000" then
          throw "dest_cpu_quota_and_affinity_applied: surmount-production.slice IOWeight must be 10000"
        else if asStr (builderSlice.AllowedCPUs or null) != "16-79" then
          throw "dest_cpu_quota_and_affinity_applied: surmount-builder.slice AllowedCPUs must be 16-79"
        else if asStr (builderSlice.CPUQuota or null) != "6400%" then
          throw "dest_cpu_quota_and_affinity_applied: surmount-builder.slice CPUQuota must be 6400%"
        else if asStr (builderSlice.CPUWeight or null) != "20" then
          throw "dest_cpu_quota_and_affinity_applied: surmount-builder.slice CPUWeight must be 20"
        else if asStr (builderSlice.IOWeight or null) != "20" then
          throw "dest_cpu_quota_and_affinity_applied: surmount-builder.slice IOWeight must be 20"
        else if asStr (daemon.AllowedCPUs or null) != "16-79" then
          throw "dest_cpu_quota_and_affinity_applied: nix-daemon AllowedCPUs must be 16-79"
        else if asStr (daemon.CPUQuota or null) != "6400%" then
          throw "dest_cpu_quota_and_affinity_applied: nix-daemon CPUQuota must be 6400%"
        else if asStr (daemon.Slice or null) != "surmount-builder.slice" then
          throw "dest_cpu_quota_and_affinity_applied: nix-daemon must run in surmount-builder.slice"
        else if asStr (userSlice.AllowedCPUs or null) != "16-79" then
          throw "dest_cpu_quota_and_affinity_applied: nixbuilder user slice AllowedCPUs must be 16-79"
        else if asStr (userSlice.CPUQuota or null) != "6400%" then
          throw "dest_cpu_quota_and_affinity_applied: nixbuilder user slice CPUQuota must be 6400%"
        else
          "dest_cpu_quota_and_affinity_applied";

      dest_iouring_sqpoll_and_idle_poll_applied =
        if asStr (sysctl."kernel.io_uring_disabled" or null) != "0" then
          throw "dest_iouring_sqpoll_and_idle_poll_applied: kernel.io_uring_disabled must be 0"
        else if asStr (sysctl."kernel.io_uring_group" or null) != toString ioUringGid then
          throw "dest_iouring_sqpoll_and_idle_poll_applied: kernel.io_uring_group must be the surmount-iouring gid (SQPOLL without CAP_SYS_NICE)"
        else if (ioGroup.gid or null) != ioUringGid then
          throw "dest_iouring_sqpoll_and_idle_poll_applied: users.groups.surmount-iouring.gid must match kernel.io_uring_group"
        else if asStr (sysctl."net.core.busy_poll" or null) != "50" then
          throw "dest_iouring_sqpoll_and_idle_poll_applied: net.core.busy_poll must be 50 (idle poll)"
        else if asStr (sysctl."net.core.busy_read" or null) != "50" then
          throw "dest_iouring_sqpoll_and_idle_poll_applied: net.core.busy_read must be 50 (idle poll)"
        else
          "dest_iouring_sqpoll_and_idle_poll_applied";

      dest_memory_high_and_swap_disabled =
        if asStr (productionSlice.MemoryMin or null) != "16G" then
          throw "dest_memory_high_and_swap_disabled: surmount-production.slice MemoryMin must be 16G"
        else if asStr (productionSlice.MemoryLow or null) != "32G" then
          throw "dest_memory_high_and_swap_disabled: surmount-production.slice MemoryLow must be 32G"
        else if asStr (productionSlice.MemoryHigh or null) != "32G" then
          throw "dest_memory_high_and_swap_disabled: surmount-production.slice MemoryHigh must be 32G"
        else if asStr (productionSlice.MemorySwapMax or null) != "0" then
          throw "dest_memory_high_and_swap_disabled: surmount-production.slice MemorySwapMax must be 0"
        else if asStr (builderSlice.MemoryMax or null) != expectBuilderMemoryMax then
          throw "dest_memory_high_and_swap_disabled: builder MemoryMax must leave 32 GiB plus overhead"
        else if asStr (builderSlice.MemoryHigh or null) != expectBuilderMemoryMax then
          throw "dest_memory_high_and_swap_disabled: builder MemoryHigh must be applied"
        else if asStr (builderSlice.MemorySwapMax or null) != "0" then
          throw "dest_memory_high_and_swap_disabled: builder MemorySwapMax must be 0"
        else if asStr (daemon.MemoryHigh or null) != expectBuilderMemoryMax then
          throw "dest_memory_high_and_swap_disabled: nix-daemon MemoryHigh must be applied"
        else if asStr (daemon.MemorySwapMax or null) != "0" then
          throw "dest_memory_high_and_swap_disabled: nix-daemon MemorySwapMax must be 0"
        else if e.config.swapDevices != [ ] then
          throw "dest_memory_high_and_swap_disabled: swapDevices must be empty"
        else if (e.config.zramSwap.enable or true) then
          throw "dest_memory_high_and_swap_disabled: zramSwap.enable must be false"
        else if asStr (sysctl."vm.swappiness" or null) != "0" then
          throw "dest_memory_high_and_swap_disabled: vm.swappiness must be 0"
        else if e.config.surmount.scram.availFloorGiB != 32 then
          throw "dest_memory_high_and_swap_disabled: scram availFloorGiB must stay 32"
        else if !(hasOpt scramStart "--watch") then
          throw "dest_memory_high_and_swap_disabled: scram ExecStart must keep --watch"
        else if !(hasOpt scramStart "--avail-floor-gib 32") then
          throw "dest_memory_high_and_swap_disabled: scram ExecStart must keep --avail-floor-gib 32"
        else
          "dest_memory_high_and_swap_disabled";

      dest_lake_mounts_and_scheduler =
        if !(e.config.systemd.services ? surmount-lake) then
          throw "dest_lake_mounts_and_scheduler: surmount-lake must exist when lake.enable is true"
        else if lib.hasInfix "/dev/shm" lakeWorkDir then
          throw "dest_lake_mounts_and_scheduler: lake workDir must not be /dev/shm"
        else if (lakeFs.fsType or "") != "none" then
          throw "dest_lake_mounts_and_scheduler: ${lakeWorkDir} must be a bind mount (fsType none)"
        else if (lakeFs.device or "") != lakeBindSrc then
          throw "dest_lake_mounts_and_scheduler: ${lakeWorkDir} must bind ${lakeBindSrc}"
        else if !(lib.elem "bind" (lakeFs.options or [ ])) then
          throw "dest_lake_mounts_and_scheduler: ${lakeWorkDir} mount options must include bind"
        else if lib.hasInfix "/dev/shm" (lakeFs.device or "") then
          throw "dest_lake_mounts_and_scheduler: lake bind source must not be /dev/shm"
        else if (prodFs.device or "") != "${productionMount}.img" then
          throw "dest_lake_mounts_and_scheduler: ${productionMount} must use ${productionMount}.img"
        else if asStr (lakeSvc.IOSchedulingClass or null) != "idle" then
          throw "dest_lake_mounts_and_scheduler: surmount-lake IOSchedulingClass must be idle"
        else if asStr (lakeSvc.IOWeight or null) != "20" then
          throw "dest_lake_mounts_and_scheduler: surmount-lake IOWeight must be 20"
        else if asStr (lakeSvc.AllowedCPUs or null) != "16-79" then
          throw "dest_lake_mounts_and_scheduler: surmount-lake AllowedCPUs must be 16-79"
        else if asStr (lakeSlice.AllowedCPUs or null) != "16-79" then
          throw "dest_lake_mounts_and_scheduler: surmount-lake slice AllowedCPUs must be 16-79"
        else if !(lib.hasInfix "queue/scheduler" udevRules) then
          throw "dest_lake_mounts_and_scheduler: udev extraRules must set queue/scheduler"
        else if !(lib.hasInfix "none" udevRules) then
          throw "dest_lake_mounts_and_scheduler: udev extraRules must use scheduler none"
        else if !(lib.hasInfix "nvme" udevRules) then
          throw "dest_lake_mounts_and_scheduler: udev extraRules must match nvme block devices"
        else
          "dest_lake_mounts_and_scheduler";

      results = [
        dest_cpu_quota_and_affinity_applied
        dest_iouring_sqpoll_and_idle_poll_applied
        dest_memory_high_and_swap_disabled
        dest_lake_mounts_and_scheduler
      ];
    in
    {
      inherit results;
      ok = results;
    };
in
{
  __functor = _: call;
  __toString =
    _:
    let
      flake = builtins.getFlake (toString ./..);
      system = "x86_64-linux";
      pkgs = flake.inputs.nixpkgs.legacyPackages.${system};
      inherit (flake.inputs.nixpkgs) lib;
    in
    builtins.concatStringsSep "\n" (call { inherit pkgs lib; }).ok;
}
