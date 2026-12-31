# Dest-eval: public dest without host-local skips /nix; dest /nix bind of
# /mnt/hdd/nix throws; dest dedicated ext4 by-uuid /nix passes.
# Required-load from dest-eval-contracts. Fixture UUIDs are synthetic.
# They are not dest live hardware.
# Named dest dest-eval contracts:
# nix_mount_preflight_ok_public_config_skips_when_no_nix
# nix_mount_preflight_ok_rejects_bind_alias_fixture
# nix_mount_preflight_ok_passes_dedicated_uuid_fixture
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
  destFs = dest.config.fileSystems;
  hasHostLocal = builtins.pathExists (./.. + "/host-local-surmount-2");

  # Synthetic. Distinct from dest live /mnt/hdd UUID and from each other.
  hddUuid = "00000000-0000-4000-a000-000000000002";
  nixUuid = "00000000-0000-4000-a000-000000000003";
  hddDevice = "/dev/disk/by-uuid/${hddUuid}";
  nixDevice = "/dev/disk/by-uuid/${nixUuid}";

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

  nixDedicated = {
    device = nixDevice;
    fsType = "ext4";
    options = [ "noatime" ];
    neededForBoot = true;
  };

  isBindAlias =
    fs:
    (fs ? "/nix")
    && ((fs."/nix".device or "") == "/mnt/hdd/nix")
    && ((fs."/nix".fsType or "") == "none")
    && (lib.elem "bind" (fs."/nix".options or [ ]));

  refuseBindAlias =
    name: fs:
    if isBindAlias fs then
      throw "nix-mount-preflight: ${name}: /nix bind of /mnt/hdd/nix is forbidden"
    else
      true;

  bindFixture = dest.extendModules {
    modules = [
      {
        fileSystems."/mnt/hdd" = lib.mkForce hddFs;
        fileSystems."/nix" = lib.mkForce nixBind;
      }
    ];
  };

  dedicatedFixture = dest.extendModules {
    modules = [
      {
        fileSystems."/mnt/hdd" = lib.mkForce hddFs;
        fileSystems."/nix" = lib.mkForce nixDedicated;
      }
    ];
  };

  bindFs = bindFixture.config.fileSystems;
  dedicatedFs = dedicatedFixture.config.fileSystems;
  bindReject = builtins.tryEval (refuseBindAlias "bind-alias-fixture" bindFs);
  dedicatedFailed = lib.filter (a: !(a.assertion or true)) (
    dedicatedFixture.config.assertions or [ ]
  );
  dedicatedBindRequired = lib.filter (
    a: lib.hasInfix "bind of /mnt/hdd/nix" (a.message or "")
  ) dedicatedFailed;

  nix_mount_preflight_ok_public_config_skips_when_no_nix =
    if !hasHostLocal then
      if destFs ? "/nix" then
        throw "nix-mount-preflight: public dest without host-local must not have /nix"
      else
        true
    else if destFs ? "/nix" then
      let
        nix = destFs."/nix";
        rootDev = destFs."/".device or "";
        hddDev = destFs."/mnt/hdd".device or "";
        nixDev = nix.device or "";
      in
      assert refuseBindAlias "host-local dest" destFs;
      if (nix.fsType or "") != "ext4" then
        throw "nix-mount-preflight: host-local dest /nix fsType must be ext4"
      else if !(nix.neededForBoot or false) then
        throw "nix-mount-preflight: host-local dest /nix neededForBoot must be true"
      else if lib.elem "bind" (nix.options or [ ]) then
        throw "nix-mount-preflight: host-local dest /nix must not be a bind"
      else if (nix.depends or [ ]) == [ "/mnt/hdd" ] then
        throw "nix-mount-preflight: host-local dest /nix must not depend on /mnt/hdd"
      else if nixDev == rootDev then
        throw "nix-mount-preflight: host-local dest /nix device must differ from /"
      else if nixDev == hddDev then
        throw "nix-mount-preflight: host-local dest /nix device must differ from /mnt/hdd"
      else
        true
    else
      true;

  nix_mount_preflight_ok_rejects_bind_alias_fixture =
    if bindReject.success then
      throw "nix-mount-preflight: dest fixture that binds /nix from /mnt/hdd/nix must throw"
    else
      true;

  nix_mount_preflight_ok_passes_dedicated_uuid_fixture =
    let
      nix = dedicatedFs."/nix" or { };
      rootDev = dedicatedFs."/".device or "";
      hddDev = dedicatedFs."/mnt/hdd".device or "";
      nixDev = nix.device or "";
    in
    if !(dedicatedFs ? "/nix") then
      throw "nix-mount-preflight: dest dedicated-uuid fixture must set fileSystems.\"/nix\""
    else if (nix.fsType or "") != "ext4" then
      throw "nix-mount-preflight: dest dedicated-uuid /nix fsType must be ext4"
    else if !(nix.neededForBoot or false) then
      throw "nix-mount-preflight: dest dedicated-uuid /nix neededForBoot must be true"
    else if lib.elem "bind" (nix.options or [ ]) then
      throw "nix-mount-preflight: dest dedicated-uuid /nix must not be a bind"
    else if (nix.depends or [ ]) == [ "/mnt/hdd" ] then
      throw "nix-mount-preflight: dest dedicated-uuid /nix must not depend on /mnt/hdd"
    else if nixDev == rootDev then
      throw "nix-mount-preflight: dest dedicated-uuid /nix device must differ from /"
    else if nixDev == hddDev then
      throw "nix-mount-preflight: dest dedicated-uuid /nix device must differ from /mnt/hdd"
    else if !(lib.hasPrefix "/dev/disk/by-uuid/" nixDev) then
      throw "nix-mount-preflight: dest dedicated-uuid /nix device must be by-uuid"
    else if dedicatedBindRequired != [ ] then
      throw (
        "nix-mount-preflight: dest public assertions still require bind: "
        + ((builtins.head dedicatedBindRequired).message or "")
      )
    else if dedicatedFailed != [ ] then
      throw (
        "nix-mount-preflight: dest dedicated-uuid fixture assertions failed: "
        + ((builtins.head dedicatedFailed).message or "")
      )
    else
      true;
in
assert nix_mount_preflight_ok_public_config_skips_when_no_nix;
assert nix_mount_preflight_ok_rejects_bind_alias_fixture;
assert nix_mount_preflight_ok_passes_dedicated_uuid_fixture;
"nix-mount-preflight-ok"
