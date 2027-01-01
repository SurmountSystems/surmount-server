# ssh-ng remote builder with a hard memory cap on the real rustc cgroup.
# Untrusted ssh-ng stdio forwards builds to system nix-daemon. Cap and nice
# nix-daemon.service, not only the nixbuilder user slice.
# Niceness is not a memory cap. SHC ticket 261 (closed 2026-08-18): guest
# RAM exhaustion triggered a Proxmox OOM-shutdown. Cap this path only.
# Mail, management-ui, sshd, Arti, and networking stay unstarved.
# Optional Lake is modules/lake.nix (default off). This module still
# refuses a surmount-lake unit unless surmount.lake.enable is true.
# Dest HA (surmount.ha.resources.enable) pins this builder to leftover
# cores, memory, and disk so builder saturation cannot eat production.

{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.surmount;
  rb = cfg.remoteBuilder;
  inherit (lib) mkIf;
  # Optional dest HA overlay. Default.nix may not import ha-resources.nix
  # yet; attrByPath keeps mail-vps eval working without that option set.
  destHa = lib.attrByPath [ "ha" "resources" "enable" ] false cfg;
  totalMemoryMiB = lib.attrByPath [ "ha" "resources" "totalMemoryMiB" ] null cfg;
  # Spec 5.3 dest reservation. Same arithmetic as modules/ha-resources.nix.
  productionReserveMiB = 32 * 1024;
  overheadMiB = 4 * 1024;
  builderBudgetMiB =
    if totalMemoryMiB == null then
      0
    else
      totalMemoryMiB - productionReserveMiB - overheadMiB;
  destMemoryMax = "${toString builderBudgetMiB}M";
  destCpus = "16-79";
  destCpuQuota = "6400%";
  destAdmissionUsedPercent = 85;
  destProductionMount = "/srv/surmount-production";
  destNixMinFreeBytes = 100 * 1024 * 1024 * 1024;
  # dest (surmount-2) advertises v3 and v4 so it can build mail-vps v3
  # and dest v4. Mail-vps stays v3-only. Dest daemon jobs are 80.
  isDest = config.networking.hostName == "surmount-2";
  sliceName = "surmount-builder";
  userSliceName = "user-${toString rb.uid}";
  helperEtc = "surmount/niced-builder";
  helperPath = "/etc/${helperEtc}";
  nixDaemon = "${pkgs.nix}/bin/nix-daemon";
  cpuQuotaAuto = rb.cpuQuota == "auto" || rb.cpuQuota == "";
  sliceCpu =
    if destHa then
      { CPUQuota = destCpuQuota; }
    else if !cpuQuotaAuto then
      { CPUQuota = rb.cpuQuota; }
    else if rb.onlineCpus != null then
      { CPUQuota = "${toString (95 * rb.onlineCpus)}%"; }
    else
      { };
  effectiveMemoryMax = if destHa then destMemoryMax else rb.memoryMax;
  effectiveCpuQuotaEnv = if destHa then destCpuQuota else rb.cpuQuota;
  effectiveDiskGuardPercent = if destHa then destAdmissionUsedPercent else rb.diskGuardPercent;
  effectiveDiskGuardPath = if destHa then destProductionMount else rb.diskGuardPath;
  destUnitExtra = lib.optionalAttrs destHa {
    AllowedCPUs = destCpus;
    CPUWeight = 20;
    IOWeight = 20;
    MemoryHigh = destMemoryMax;
    MemorySwapMax = 0;
  };
  destDaemonExtra =
    destUnitExtra
    // lib.optionalAttrs destHa {
      Slice = "${sliceName}.slice";
    };
  commonEnv = ''
    export SURMOUNT_BUILDER_MEMORY_MAX=${lib.escapeShellArg effectiveMemoryMax}
    export SURMOUNT_BUILDER_CPU_QUOTA=${lib.escapeShellArg effectiveCpuQuotaEnv}
    export SURMOUNT_BUILDER_DISK_GUARD_PERCENT=${toString effectiveDiskGuardPercent}
    export SURMOUNT_BUILDER_DISK_GUARD_PATH=${lib.escapeShellArg effectiveDiskGuardPath}
    export SURMOUNT_BUILDER_SLICE=${sliceName}.slice
  '';
  # nixbuilder login profile only. Not nix-daemon Environment and not the
  # sandbox PATH (derivations keep their own stdenv). pkgs.gcc is wrapCC
  # (bin/cc, bin/c++). clang-unwrapped, not pkgs.clang, because the wrapped
  # clang also ships cc. Lean is nix/packages/lean4.nix (v4.37.1),
  # not pkgs.lean4 from this nixpkgs (4.29.1) and not an elan pin.
  gccBin = pkgs.gcc;
  clangBin = pkgs.llvmPackages.clang-unwrapped;
  binutilsBin = pkgs.binutils;
  lldBin = pkgs.lld;
  makeBin = pkgs.gnumake;
  leanBin = pkgs.callPackage ../nix/packages/lean4.nix { };
  builderDevtools = pkgs.runCommand "surmount-builder-devtools" { } ''
    set -eu
    mkdir -p "$out/bin"
    test -e ${gccBin}/bin/cc
    test -e ${gccBin}/bin/c++
    test -e ${gccBin}/bin/gcc
    test -e ${gccBin}/bin/g++
    test -e ${clangBin}/bin/clang
    test -e ${binutilsBin}/bin/ld
    test -e ${makeBin}/bin/make
    test -e ${leanBin}/bin/lean
    test -e ${leanBin}/bin/lake
    test -e ${leanBin}/bin/leanc
    test -e ${leanBin}/bin/leanmake
    ln -s ${gccBin}/bin/cc "$out/bin/cc"
    ln -s ${gccBin}/bin/c++ "$out/bin/c++"
    ln -s ${gccBin}/bin/gcc "$out/bin/gcc"
    ln -s ${gccBin}/bin/g++ "$out/bin/g++"
    ln -s ${clangBin}/bin/clang "$out/bin/clang"
    if [ -e ${clangBin}/bin/clang++ ]; then
      ln -s ${clangBin}/bin/clang++ "$out/bin/clang++"
    else
      # argv[0] clang++ is C++ mode when the unwrapped tree has no symlink.
      ln -s ${clangBin}/bin/clang "$out/bin/clang++"
    fi
    ln -s ${binutilsBin}/bin/ld "$out/bin/ld"
    if [ -e ${lldBin}/bin/lld ]; then
      ln -s ${lldBin}/bin/lld "$out/bin/lld"
    fi
    if [ -e ${lldBin}/bin/ld.lld ]; then
      ln -s ${lldBin}/bin/ld.lld "$out/bin/ld.lld"
    elif [ -e ${lldBin}/bin/lld ]; then
      ln -s ${lldBin}/bin/lld "$out/bin/ld.lld"
    else
      echo "pkgs.lld has neither bin/lld nor bin/ld.lld" >&2
      exit 1
    fi
    ln -s ${makeBin}/bin/make "$out/bin/make"
    # Wrappers, not symlinks. leanmake uses dirname of its own path
    # to find share/lean/lean.mk. A symlink would point that at this
    # devtools tree. exec of the pinned file keeps that path.
    for tool in lean lake leanc leanmake; do
      printf '#!%s\nexec %s "$@"\n' '${pkgs.runtimeShell}' "${leanBin}/bin/$tool" > "$out/bin/$tool"
      chmod +x "$out/bin/$tool"
    done
  '';
in
{
  config = mkIf (cfg.enable && rb.enable) {
    assertions = [
      {
        assertion = rb.user != "root";
        message = "surmount.remoteBuilder.user must not be root (do not cap or nice the whole machine).";
      }
      {
        assertion = rb.memoryMax != null && rb.memoryMax != "";
        message = "surmount.remoteBuilder.memoryMax must be a non-empty systemd MemoryMax string when enable is true (empty/null refuse; scaffold default 4G is a builder budget, not 95 percent of the whole guest; never publish the guest size in git).";
      }
      {
        assertion = builtins.substring 0 1 rb.diskGuardPath == "/";
        message = "surmount.remoteBuilder.diskGuardPath must be an absolute path.";
      }
      {
        assertion = cfg.lake.enable || !(config.systemd.services ? surmount-lake);
        message = "surmount-lake is only allowed when surmount.lake.enable is true (default off, niced, MemoryMax). Do not overlay a Lake unit that starts without that option.";
      }
      {
        assertion = !destHa || (totalMemoryMiB != null && builderBudgetMiB > 0);
        message = "surmount.ha.resources.totalMemoryMiB must leave a positive builder budget after 32 GiB production plus 4 GiB overhead when dest HA resources are enabled.";
      }
      {
        assertion = builtins.substring 0 1 effectiveDiskGuardPath == "/";
        message = "dest builder disk guard path must be absolute.";
      }
      {
        assertion = !(lib.hasInfix "/dev/shm" effectiveDiskGuardPath);
        message = "dest builder disk guard path must not be /dev/shm.";
      }
      {
        assertion = !destHa || !(lib.hasInfix "/dev/shm" (cfg.lake.workDir or ""));
        message = "surmount.lake.workDir must not be /dev/shm when dest HA resources pin builder units.";
      }
    ];

    users.groups.${rb.group} = {
      gid = lib.mkDefault rb.uid;
    };

    users.users.${rb.user} = {
      isNormalUser = true;
      description = "Nix distributed builder (key-only)";
      group = rb.group;
      uid = rb.uid;
      home = "/home/${rb.user}";
      createHome = true;
      hashedPassword = "!";
      linger = true;
      # Activation links this to /etc/profiles/per-user/<user>/bin, which
      # is already on the nixbuilder ssh PATH. A switch rebuilds that
      # profile from this list. Not the nix-daemon unit PATH and not
      # the sandbox.
      packages = [ builderDevtools ];
    };

    # Laptop ssh-ng SSHes as this user. Do not add nixbuilder to wheel.
    # nixbuilder stays an untrusted builder: not in trusted-users or
    # extra-trusted-users. Untrusted remote builds still work. The
    # client copies the .drv closure and calls buildPaths. surmount-1
    # rejects unsigned input-addressed outputs from that client, which
    # is intended.
    # Job slots stay under MemoryMax. Half the measured mail-host CPUs,
    # not one slot per CPU. Laptop machines max-jobs must match.
    # dest daemon is 80 cores; mail-vps stays rb.maxJobs (32).
    nix.settings.max-jobs = if isDest then 80 else rb.maxJobs;
    nix.settings.cores = if isDest then 80 else rb.buildCores;
    nix.settings.min-free = lib.mkIf destHa destNixMinFreeBytes;
    # Client machines-file lists surmount-remote and gccarch-x86-64-v3.
    # dest still advertises gccarch-x86-64-v4 from mail-host-cpu.nix
    # (surmount.mailHostCpu.arch = x86-64-v4). Do not add a dest-only
    # gccarch-x86-64-v4 extra here; that duplicates the mail-host-cpu
    # token. extra- keeps NixOS auto-detected features (benchmark,
    # big-parallel). Do not drop gcc.arch to hide the feature.
    nix.settings.extra-system-features = [
      "surmount-remote"
      "gccarch-x86-64-v3"
    ];

    # Untrusted ssh-ng builds run rustc here. Cap and nice this cgroup.
    # Do not Nice= mail, management-ui, sshd, Arti, or networking.
    # SHC 261/262: prefer killing the builder over mail when the guest
    # is tight. MemoryMax alone does not protect mail if the builder
    # cap is most of guest RAM.
    # pkgs.nix is the source-built nix-cli. NixOS still generates this
    # unit from the serviceConfig set here, so ExecStart has to be on
    # this same unit.
    # @ sets argv0 to nix-daemon. The binary is the multicall symlink.
    systemd.services.nix-daemon = {
      requires = [ "nix-daemon.socket" ];
      after = [ "nix-daemon.socket" ];
      serviceConfig = {
        ExecStart = "@${nixDaemon} nix-daemon --daemon";
        MemoryAccounting = true;
        MemoryMax = effectiveMemoryMax;
        Nice = 19;
        IOSchedulingClass = lib.mkForce "idle";
        OOMScoreAdjust = 500;
        SyslogIdentifier = "nix-daemon";
        LogRateLimitIntervalSec = "30s";
        LogRateLimitBurst = 50000;
      }
      // sliceCpu
      // destDaemonExtra;
    };

    # The same missing package unit left the socket with no Listen line.
    systemd.sockets.nix-daemon.listenStreams = [
      "/nix/var/nix/daemon-socket/socket"
    ];

    systemd.services.stalwart-mail = mkIf (config.services.stalwart.enable or false) {
      serviceConfig.OOMScoreAdjust = -300;
    };
    # Same gate as modules/management-ui.nix (surmount.enable && managementUi.enable).
    # A host without the mail stack (surmount-2) must not get an empty
    # surmount-management-ui unit with no ExecStart.
    systemd.services.surmount-management-ui = mkIf (cfg.enable && cfg.managementUi.enable) {
      serviceConfig.OOMScoreAdjust = -300;
    };
    systemd.services.sshd.serviceConfig.OOMScoreAdjust = -300;
    # Do not instantiate the daemon unit when startDaemon is false.
    # A bare serviceConfig assignment would create it with enable defaulting
    # to true. OOM protection still applies when the daemon is requested.
    systemd.services.surmount-arti-hidden-service = mkIf cfg.artiHiddenService.startDaemon {
      serviceConfig.OOMScoreAdjust = -300;
    };

    systemd.slices.${sliceName} = {
      description = "Surmount ssh-ng builder (hard memory cap)";
      sliceConfig = {
        MemoryAccounting = true;
        CPUAccounting = true;
        IOAccounting = true;
        MemoryMax = effectiveMemoryMax;
      }
      // sliceCpu
      // destUnitExtra;
    };

    # pam_systemd puts ssh-ng sessions in user-<uid>.slice. Cap that user
    # so a local stdio rustc cannot eat the last of guest RAM. Do not put
    # a one-CPU CPUQuota here: that starves the protocol and leaves cores idle.
    systemd.slices.${userSliceName} = {
      description = "nixbuilder user slice (hard memory cap)";
      sliceConfig = {
        MemoryAccounting = true;
        CPUAccounting = true;
        IOAccounting = true;
        MemoryMax = effectiveMemoryMax;
      }
      // sliceCpu
      // destUnitExtra;
    };

    systemd.user.slices.${sliceName} = {
      sliceConfig = {
        MemoryAccounting = true;
        CPUAccounting = true;
        IOAccounting = true;
        MemoryMax = effectiveMemoryMax;
      }
      // sliceCpu
      // destUnitExtra;
    };

    environment.etc.${helperEtc} = {
      mode = "0755";
      source = "${pkgs.surmount-niced-builder}/bin/surmount-niced-builder";
    };

    environment.etc."surmount/niced-nix-daemon-stdio" = {
      mode = "0755";
      text = ''
        #!/bin/sh
        # ssh-ng remote-program. Nix passes --stdio.
        # MemoryMax=${effectiveMemoryMax} CPUQuota=${effectiveCpuQuotaEnv} via niced-builder.
        set -eu
        ${commonEnv}
        exec ${helperPath} ${nixDaemon} "$@"
      '';
    };
  };
}
