# Dest-eval: public dest nix-daemon TMPDIR and dest HDD /nix bind.
# Required-load from dest-eval-contracts. Throws until public dest
# nix-daemon TMPDIR is /mnt/hdd/nix-tmp, tmpfiles includes
# d /mnt/hdd/nix-tmp 1777 root root -, and a dest nixosSystem fixture
# enabling dest /mnt/hdd UUID 8534d085-41dd-4ce0-9660-c6a6322c931a plus
# dest /nix bind as Hunter named has both neededForBoot true. Throw if
# dest /nix bind exists without dest /mnt/hdd neededForBoot.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 build .#checks.x86_64-linux.dest-eval-contracts
#
# Instantiate only. Do not instantiate dest toplevel. Do not dest-build dest ci.
{
  flake ? builtins.getFlake (toString ./..),
  ...
}:
let
  lib = flake.inputs.nixpkgs.lib;
  dest = flake.nixosConfigurations.surmount-2;
  destCfg = dest.config;
  tmpdir = destCfg.systemd.services.nix-daemon.environment.TMPDIR or null;
  tmpRule = "d /mnt/hdd/nix-tmp 1777 root root -";
  rules = destCfg.systemd.tmpfiles.rules or [ ];
  hddUuid = "8534d085-41dd-4ce0-9660-c6a6322c931a";
  hddDevice = "/dev/disk/by-uuid/${hddUuid}";

  hddFs = {
    device = hddDevice;
    fsType = "ext4";
    options = [ "noatime" ];
    neededForBoot = true;
  };

  nixBind = {
    device = "/mnt/hdd/nix";
    fsType = "none";
    options = [ "bind" ];
    neededForBoot = true;
    depends = [ "/mnt/hdd" ];
  };

  nixBindWithoutHddBoot =
    fs: (fs ? "/nix") && (!(fs ? "/mnt/hdd") || !(fs."/mnt/hdd".neededForBoot or false));

  refuseNixBindWithoutHddBoot =
    name: fs:
    if nixBindWithoutHddBoot fs then
      throw "surmount-2-nix-hdd: ${name}: /nix bind exists without /mnt/hdd neededForBoot"
    else
      true;

  good = dest.extendModules {
    modules = [
      {
        fileSystems."/mnt/hdd" = hddFs;
        fileSystems."/nix" = nixBind;
      }
    ];
  };

  bad = dest.extendModules {
    modules = [
      {
        fileSystems."/mnt/hdd" = hddFs // {
          neededForBoot = lib.mkForce false;
        };
        fileSystems."/nix" = nixBind;
      }
    ];
  };

  destFs = destCfg.fileSystems;
  goodFs = good.config.fileSystems;
  badFs = bad.config.fileSystems;
  destRefuseOk = refuseNixBindWithoutHddBoot "public-dest" destFs;
  goodRefuseOk = refuseNixBindWithoutHddBoot "good-fixture" goodFs;
  badRefuse = builtins.tryEval (refuseNixBindWithoutHddBoot "bad-fixture" badFs);
  badAssertionFired = lib.any (
    a:
    !(a.assertion or true)
    && lib.hasInfix "/mnt/hdd" (a.message or "")
    && lib.hasInfix "neededForBoot" (a.message or "")
  ) bad.config.assertions;
in
if tmpdir != "/mnt/hdd/nix-tmp" then
  throw (
    "surmount-2-nix-hdd: public dest nix-daemon TMPDIR must be /mnt/hdd/nix-tmp, got "
    + builtins.toString tmpdir
  )
else if !(builtins.isList rules && lib.elem tmpRule rules) then
  throw "surmount-2-nix-hdd: public dest tmpfiles must include d /mnt/hdd/nix-tmp 1777 root root -"
else if !(goodFs ? "/mnt/hdd") then
  throw "surmount-2-nix-hdd: dest fixture must enable /mnt/hdd"
else if (goodFs."/mnt/hdd".device or "") != hddDevice then
  throw ("surmount-2-nix-hdd: dest fixture /mnt/hdd UUID must be " + hddUuid)
else if !(goodFs."/mnt/hdd".neededForBoot or false) then
  throw "surmount-2-nix-hdd: dest fixture /mnt/hdd neededForBoot must be true"
else if !(goodFs ? "/nix") then
  throw "surmount-2-nix-hdd: dest fixture must enable /nix bind"
else if !(goodFs."/nix".neededForBoot or false) then
  throw "surmount-2-nix-hdd: dest fixture /nix neededForBoot must be true"
else if (goodFs."/nix".device or "") != "/mnt/hdd/nix" then
  throw "surmount-2-nix-hdd: dest fixture /nix device must be /mnt/hdd/nix"
else if (goodFs."/nix".fsType or "") != "none" then
  throw "surmount-2-nix-hdd: dest fixture /nix fsType must be none"
else if !(lib.elem "bind" (goodFs."/nix".options or [ ])) then
  throw "surmount-2-nix-hdd: dest fixture /nix options must include bind"
else if (goodFs."/nix".depends or [ ]) != [ "/mnt/hdd" ] then
  throw "surmount-2-nix-hdd: dest fixture /nix depends must be [ \"/mnt/hdd\" ]"
else if destRefuseOk != true then
  throw "surmount-2-nix-hdd: public dest refuse check failed"
else if goodRefuseOk != true then
  throw "surmount-2-nix-hdd: good fixture refuse check failed"
else if badRefuse.success then
  throw "surmount-2-nix-hdd: dest-eval must throw when /nix bind exists without /mnt/hdd neededForBoot"
else if !badAssertionFired then
  throw "surmount-2-nix-hdd: dest NixOS must fail assertion when /nix bind exists without /mnt/hdd neededForBoot"
else
  "surmount-2-nix-hdd-ok"
