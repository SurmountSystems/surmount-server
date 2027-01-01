# Dest-eval: public dest without overlay has no home/var SSD pool mounts.
# extendModules fixture uses synthetic UUIDs (not dest live hardware).
# /home and /srv are not neededForBoot. Throw if depends omits parent.
# Throw if /var or /tmp lacks neededForBoot.
# Required-load from dest-eval-contracts.
# Named dest dest-eval contracts:
# surmount_2_ssd_layout_ok_public_config_skips_home_var
# surmount_2_ssd_layout_ok_fixture_bind_depends
# surmount_2_ssd_layout_ok_throws_when_depends_omits_parent
# surmount_2_ssd_layout_ok_throws_when_var_tmp_lacks_needed_for_boot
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

  # Synthetic. Distinct from dest live UUIDs and from nix-mount-preflight fixtures.
  homeUuid = "00000000-0000-4000-a000-0000000000a1";
  varUuid = "00000000-0000-4000-a000-0000000000a2";
  homeDevice = "/dev/disk/by-uuid/${homeUuid}";
  varDevice = "/dev/disk/by-uuid/${varUuid}";

  homePoolFs = {
    device = homeDevice;
    fsType = "ext4";
    options = [ "noatime" ];
  };

  homeBind = {
    device = "/mnt/surmount-home/home";
    fsType = "none";
    options = [ "bind" ];
    depends = [ "/mnt/surmount-home" ];
  };

  srvBind = {
    device = "/mnt/surmount-home/srv";
    fsType = "none";
    options = [ "bind" ];
    depends = [ "/mnt/surmount-home" ];
  };

  varPoolFs = {
    device = varDevice;
    fsType = "ext4";
    options = [ "noatime" ];
    neededForBoot = true;
  };

  varBind = {
    device = "/mnt/surmount-var/var";
    fsType = "none";
    options = [ "bind" ];
    depends = [ "/mnt/surmount-var" ];
    neededForBoot = true;
  };

  tmpBind = {
    device = "/mnt/surmount-var/tmp";
    fsType = "none";
    options = [ "bind" ];
    depends = [ "/mnt/surmount-var" ];
    neededForBoot = true;
  };

  isBind = fs: mount: (fs ? "${mount}") && (lib.elem "bind" (fs."${mount}".options or [ ]));

  goodFixture = dest.extendModules {
    modules = [
      {
        fileSystems."/mnt/surmount-home" = lib.mkForce homePoolFs;
        fileSystems."/home" = lib.mkForce homeBind;
        fileSystems."/srv" = lib.mkForce srvBind;
        fileSystems."/mnt/surmount-var" = lib.mkForce varPoolFs;
        fileSystems."/var" = lib.mkForce varBind;
        fileSystems."/tmp" = lib.mkForce tmpBind;
      }
    ];
  };

  omitDependsFixture = dest.extendModules {
    modules = [
      {
        fileSystems."/mnt/surmount-home" = lib.mkForce homePoolFs;
        fileSystems."/home" = lib.mkForce (
          homeBind
          // {
            depends = lib.mkForce [ ];
          }
        );
        fileSystems."/srv" = lib.mkForce srvBind;
        fileSystems."/mnt/surmount-var" = lib.mkForce varPoolFs;
        fileSystems."/var" = lib.mkForce varBind;
        fileSystems."/tmp" = lib.mkForce tmpBind;
      }
    ];
  };

  varNoBootFixture = dest.extendModules {
    modules = [
      {
        fileSystems."/mnt/surmount-home" = lib.mkForce homePoolFs;
        fileSystems."/home" = lib.mkForce homeBind;
        fileSystems."/srv" = lib.mkForce srvBind;
        fileSystems."/mnt/surmount-var" = lib.mkForce varPoolFs;
        fileSystems."/var" = lib.mkForce (
          varBind
          // {
            neededForBoot = lib.mkForce false;
          }
        );
        fileSystems."/tmp" = lib.mkForce (
          tmpBind
          // {
            neededForBoot = lib.mkForce false;
          }
        );
      }
    ];
  };

  goodFs = goodFixture.config.fileSystems;
  omitFs = omitDependsFixture.config.fileSystems;
  noBootFs = varNoBootFixture.config.fileSystems;
  goodFailed = lib.filter (a: !(a.assertion or true)) (goodFixture.config.assertions or [ ]);

  refuseOmitParent =
    fs:
    if !(lib.elem "/mnt/surmount-home" (fs."/home".depends or [ ])) then
      throw "surmount-2-ssd-layout: /home depends omits parent /mnt/surmount-home"
    else if !(lib.elem "/mnt/surmount-home" (fs."/srv".depends or [ ])) then
      throw "surmount-2-ssd-layout: /srv depends omits parent /mnt/surmount-home"
    else if !(lib.elem "/mnt/surmount-var" (fs."/var".depends or [ ])) then
      throw "surmount-2-ssd-layout: /var depends omits parent /mnt/surmount-var"
    else if !(lib.elem "/mnt/surmount-var" (fs."/tmp".depends or [ ])) then
      throw "surmount-2-ssd-layout: /tmp depends omits parent /mnt/surmount-var"
    else
      true;

  refuseVarTmpNeededForBoot =
    fs:
    if !(fs."/var".neededForBoot or false) then
      throw "surmount-2-ssd-layout: /var lacks neededForBoot"
    else if !(fs."/tmp".neededForBoot or false) then
      throw "surmount-2-ssd-layout: /tmp lacks neededForBoot"
    else
      true;

  omitReject = builtins.tryEval (refuseOmitParent omitFs);
  noBootReject = builtins.tryEval (refuseVarTmpNeededForBoot noBootFs);

  surmount_2_ssd_layout_ok_public_config_skips_home_var =
    if !hasHostLocal then
      if destFs ? "/mnt/surmount-home" then
        throw "surmount-2-ssd-layout: public dest without overlay must not have /mnt/surmount-home"
      else if isBind destFs "/home" then
        throw "surmount-2-ssd-layout: public dest without overlay must not have /home bind"
      else if destFs ? "/mnt/surmount-var" then
        throw "surmount-2-ssd-layout: public dest without overlay must not have /mnt/surmount-var"
      else if isBind destFs "/var" then
        throw "surmount-2-ssd-layout: public dest without overlay must not have /var bind"
      else
        true
    else if
      isBind destFs "/home"
      && !(lib.elem "/mnt/surmount-home" (destFs."/home".depends or [ ]))
    then
      throw "surmount-2-ssd-layout: host-local dest /home bind must depend on /mnt/surmount-home"
    else if
      isBind destFs "/srv"
      && !(lib.elem "/mnt/surmount-home" (destFs."/srv".depends or [ ]))
    then
      throw "surmount-2-ssd-layout: host-local dest /srv bind must depend on /mnt/surmount-home"
    else if
      isBind destFs "/var"
      && !(lib.elem "/mnt/surmount-var" (destFs."/var".depends or [ ]))
    then
      throw "surmount-2-ssd-layout: host-local dest /var bind must depend on /mnt/surmount-var"
    else if isBind destFs "/var" && !(destFs."/var".neededForBoot or false) then
      throw "surmount-2-ssd-layout: host-local dest /var bind must have neededForBoot = true"
    else if
      isBind destFs "/tmp"
      && !(lib.elem "/mnt/surmount-var" (destFs."/tmp".depends or [ ]))
    then
      throw "surmount-2-ssd-layout: host-local dest /tmp bind must depend on /mnt/surmount-var"
    else if isBind destFs "/tmp" && !(destFs."/tmp".neededForBoot or false) then
      throw "surmount-2-ssd-layout: host-local dest /tmp bind must have neededForBoot = true"
    else
      true;

  surmount_2_ssd_layout_ok_fixture_bind_depends =
    let
      home = goodFs."/home" or { };
      srv = goodFs."/srv" or { };
      var = goodFs."/var" or { };
      tmp = goodFs."/tmp" or { };
      homePool = goodFs."/mnt/surmount-home" or { };
      varPool = goodFs."/mnt/surmount-var" or { };
    in
    if !(goodFs ? "/mnt/surmount-home") then
      throw "surmount-2-ssd-layout: fixture must set fileSystems.\"/mnt/surmount-home\""
    else if (homePool.fsType or "") != "ext4" then
      throw "surmount-2-ssd-layout: fixture /mnt/surmount-home fsType must be ext4"
    else if (homePool.device or "") != homeDevice then
      throw "surmount-2-ssd-layout: fixture /mnt/surmount-home device must be synthetic by-uuid"
    else if !(goodFs ? "/home") then
      throw "surmount-2-ssd-layout: fixture must set fileSystems.\"/home\""
    else if (home.device or "") != "/mnt/surmount-home/home" then
      throw "surmount-2-ssd-layout: fixture /home device must be /mnt/surmount-home/home"
    else if (home.fsType or "") != "none" then
      throw "surmount-2-ssd-layout: fixture /home fsType must be none"
    else if !(lib.elem "bind" (home.options or [ ])) then
      throw "surmount-2-ssd-layout: fixture /home must be a bind"
    else if !(lib.elem "/mnt/surmount-home" (home.depends or [ ])) then
      throw "surmount-2-ssd-layout: fixture /home depends must contain /mnt/surmount-home"
    else if home.neededForBoot or false then
      throw "surmount-2-ssd-layout: fixture /home must not be neededForBoot"
    else if (srv.device or "") != "/mnt/surmount-home/srv" then
      throw "surmount-2-ssd-layout: fixture /srv device must be /mnt/surmount-home/srv"
    else if !(lib.elem "/mnt/surmount-home" (srv.depends or [ ])) then
      throw "surmount-2-ssd-layout: fixture /srv depends must contain /mnt/surmount-home"
    else if srv.neededForBoot or false then
      throw "surmount-2-ssd-layout: fixture /srv must not be neededForBoot"
    else if !(goodFs ? "/mnt/surmount-var") then
      throw "surmount-2-ssd-layout: fixture must set fileSystems.\"/mnt/surmount-var\""
    else if (varPool.fsType or "") != "ext4" then
      throw "surmount-2-ssd-layout: fixture /mnt/surmount-var fsType must be ext4"
    else if !(varPool.neededForBoot or false) then
      throw "surmount-2-ssd-layout: fixture /mnt/surmount-var neededForBoot must be true"
    else if (var.device or "") != "/mnt/surmount-var/var" then
      throw "surmount-2-ssd-layout: fixture /var device must be /mnt/surmount-var/var"
    else if !(lib.elem "/mnt/surmount-var" (var.depends or [ ])) then
      throw "surmount-2-ssd-layout: fixture /var depends must contain /mnt/surmount-var"
    else if !(var.neededForBoot or false) then
      throw "surmount-2-ssd-layout: fixture /var neededForBoot must be true"
    else if (tmp.device or "") != "/mnt/surmount-var/tmp" then
      throw "surmount-2-ssd-layout: fixture /tmp device must be /mnt/surmount-var/tmp"
    else if !(lib.elem "/mnt/surmount-var" (tmp.depends or [ ])) then
      throw "surmount-2-ssd-layout: fixture /tmp depends must contain /mnt/surmount-var"
    else if !(tmp.neededForBoot or false) then
      throw "surmount-2-ssd-layout: fixture /tmp neededForBoot must be true"
    else if goodFailed != [ ] then
      throw (
        "surmount-2-ssd-layout: good fixture assertions failed: "
        + ((builtins.head goodFailed).message or "")
      )
    else
      true;

  surmount_2_ssd_layout_ok_throws_when_depends_omits_parent =
    if omitReject.success then
      throw "surmount-2-ssd-layout: fixture that omits /home depends parent must throw"
    else
      true;

  surmount_2_ssd_layout_ok_throws_when_var_tmp_lacks_needed_for_boot =
    if noBootReject.success then
      throw "surmount-2-ssd-layout: fixture that lacks /var or /tmp neededForBoot must throw"
    else
      true;
in
assert surmount_2_ssd_layout_ok_public_config_skips_home_var;
assert surmount_2_ssd_layout_ok_fixture_bind_depends;
assert surmount_2_ssd_layout_ok_throws_when_depends_omits_parent;
assert surmount_2_ssd_layout_ok_throws_when_var_tmp_lacks_needed_for_boot;
"surmount-2-ssd-layout-ok"
