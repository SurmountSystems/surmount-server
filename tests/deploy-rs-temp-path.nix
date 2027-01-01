# Dest-eval: deploy-rs magic-rollback canary lives under /run/deploy-rs.
# Lazy-eval flake.deploy.nodes.*.tempPath only. Do not force
# profiles.system.path. Do not instantiate dest toplevel.
# Required-load from dest-eval-contracts.
# Named dest dest-eval contracts:
# deploy_rs_temp_path_ok_mail_vps_is_run_deploy_rs
# deploy_rs_temp_path_ok_surmount_2_is_run_deploy_rs
# deploy_rs_temp_path_ok_public_dest_fs_does_not_shadow
# deploy_rs_temp_path_ok_tmp_var_fixture_does_not_shadow
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 build .#checks.x86_64-linux.dest-eval-contracts
#
# Instantiate only. Do not dest-build dest ci. Do not just deploy.
{
  flake ? builtins.getFlake (toString ./..),
  ...
}:
let
  lib = flake.inputs.nixpkgs.lib;
  mailNode = flake.deploy.nodes.mail-vps or { };
  s2Node = flake.deploy.nodes.surmount-2 or { };
  dest = flake.nixosConfigurations.surmount-2;
  destFs = dest.config.fileSystems;

  want = "/run/deploy-rs";

  # Synthetic. Distinct from dest live UUIDs and from ssd-layout fixtures.
  varUuid = "00000000-0000-4000-a000-0000000000b2";
  varDevice = "/dev/disk/by-uuid/${varUuid}";

  tmpVarFixture = dest.extendModules {
    modules = [
      {
        fileSystems."/mnt/surmount-var" = {
          device = varDevice;
          fsType = "ext4";
          options = [ "noatime" ];
          neededForBoot = true;
        };
        fileSystems."/var" = {
          device = "/mnt/surmount-var/var";
          fsType = "none";
          options = [ "bind" ];
          depends = [ "/mnt/surmount-var" ];
          neededForBoot = true;
        };
        fileSystems."/tmp" = {
          device = "/mnt/surmount-var/tmp";
          fsType = "none";
          options = [ "bind" ];
          depends = [ "/mnt/surmount-var" ];
          neededForBoot = true;
        };
      }
    ];
  };
  fixtureFs = tmpVarFixture.config.fileSystems;

  refuseBadTempPath =
    name: node:
    let
      p = node.tempPath or null;
    in
    if p == null then
      throw "deploy-rs-temp-path: ${name}.tempPath is absent"
    else if p != want then
      throw "deploy-rs-temp-path: ${name}.tempPath must be ${want}, got ${toString p}"
    else if !(lib.hasPrefix "/run/" p) then
      throw "deploy-rs-temp-path: ${name}.tempPath must start with /run/"
    else if p == "/tmp" || lib.hasPrefix "/tmp/" p then
      throw "deploy-rs-temp-path: ${name}.tempPath must not be /tmp"
    else
      true;

  # tempPath must not equal a mountpoint other than / or /run, and no
  # other mountpoint may be a prefix of tempPath (a bind of /tmp over
  # /tmp would hide a canary under /tmp).
  refuseShadowed =
    name: fs: tempPath:
    let
      mps = builtins.attrNames fs;
      other = mp: mp != "/" && mp != "/run" && (tempPath == mp || lib.hasPrefix (mp + "/") tempPath);
      bad = builtins.filter other mps;
    in
    if bad != [ ] then
      throw "deploy-rs-temp-path: ${name}: tempPath ${tempPath} is shadowed by mountpoint(s) ${lib.concatStringsSep ", " bad}"
    else
      true;

  deploy_rs_temp_path_ok_mail_vps_is_run_deploy_rs = refuseBadTempPath "nodes.mail-vps" mailNode;
  deploy_rs_temp_path_ok_surmount_2_is_run_deploy_rs = refuseBadTempPath "nodes.surmount-2" s2Node;
  deploy_rs_temp_path_ok_public_dest_fs_does_not_shadow = refuseShadowed "public dest" destFs want;
  deploy_rs_temp_path_ok_tmp_var_fixture_does_not_shadow =
    refuseShadowed "tmp/var fixture" fixtureFs
      want;
in
assert deploy_rs_temp_path_ok_mail_vps_is_run_deploy_rs;
assert deploy_rs_temp_path_ok_surmount_2_is_run_deploy_rs;
assert deploy_rs_temp_path_ok_public_dest_fs_does_not_shadow;
assert deploy_rs_temp_path_ok_tmp_var_fixture_does_not_shadow;
"deploy-rs-temp-path-ok"
