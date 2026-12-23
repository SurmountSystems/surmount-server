# Dest-eval: public dest has no /nix bind; dest fixture nix.mount What=.
# Required-load from dest-eval-contracts. Throws until public dest
# nixosConfigurations.surmount-2 without host-local has no /nix bind
# (skip; TMPDIR stays in leftover dest-eval surmount-2-nix-hdd-ok), a dest
# nixosSystem fixture enabling dest /nix bind as Hunter named has systemd
# nix.mount What=/mnt/hdd/nix and neededForBoot true, and
# crates/surmount-deploy-host/src/deploy_surmount_2.rs calls
# nix_mount_preflight on the shared dry and deploy path.
#
# NixOS writes fileSystems to fstab; systemd-fstab-generator emits nix.mount
# (What= from device, Where=/nix). Dest-eval of systemd.mounts / systemd.units
# "nix.mount" is empty because those units are generator-created at boot.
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
  destFs = destCfg.fileSystems;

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

  good = dest.extendModules {
    modules = [
      {
        fileSystems."/mnt/hdd" = hddFs;
        fileSystems."/nix" = nixBind;
      }
    ];
  };

  goodFs = good.config.fileSystems;
  fstabText = good.config.environment.etc.fstab.text or "";
  fstabLines = lib.splitString "\n" fstabText;
  nixFstabLines = builtins.filter (l: lib.hasInfix " /nix " l && !(lib.hasPrefix "#" l)) fstabLines;
  nixFstab = if nixFstabLines == [ ] then "" else builtins.head nixFstabLines;

  src = builtins.readFile ../crates/surmount-deploy-host/src/deploy_surmount_2.rs;
  mark = "SURMOUNTNIXMOUNTMARK";
  pipelineParts = builtins.split mark (
    builtins.replaceStrings [ "pub fn run_surmount_2_pipeline" ] [ mark ] src
  );
  pipeline = if builtins.length pipelineParts < 3 then "" else builtins.elemAt pipelineParts 2;
in
if destFs ? "/nix" then
  throw "nix-mount-preflight: public dest without host-local must not have /nix bind"
else if !(goodFs ? "/nix") then
  throw "nix-mount-preflight: dest fixture must enable /nix bind"
else if !(goodFs."/nix".neededForBoot or false) then
  throw "nix-mount-preflight: dest fixture /nix neededForBoot must be true"
else if (goodFs."/nix".device or "") != "/mnt/hdd/nix" then
  throw "nix-mount-preflight: dest fixture /nix device must be /mnt/hdd/nix"
else if nixFstab == "" then
  throw "nix-mount-preflight: dest-eval has no nix.mount What=/mnt/hdd/nix (missing /nix fstab line)"
else if !(lib.hasPrefix "/mnt/hdd/nix /nix none" nixFstab) then
  throw ("nix-mount-preflight: dest-eval has no nix.mount What=/mnt/hdd/nix, fstab=" + nixFstab)
else if !(lib.hasInfix "bind" nixFstab) then
  throw "nix-mount-preflight: dest nix.mount fstab must be a bind"
else if !(lib.hasInfix "x-initrd.mount" nixFstab) then
  throw "nix-mount-preflight: dest nix.mount neededForBoot must emit x-initrd.mount"
else if pipeline == "" then
  throw "nix-mount-preflight: deploy_surmount_2.rs must define pub fn run_surmount_2_pipeline"
else if !(lib.hasInfix "nix_mount_preflight(" pipeline) then
  throw "nix-mount-preflight: deploy_surmount_2.rs must call nix_mount_preflight on the dry and deploy path"
else
  "nix-mount-preflight-ok"
