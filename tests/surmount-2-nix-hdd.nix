# Dest-eval: public dest nix-daemon TMPDIR is /nix/tmp.
# Required-load from dest-eval-contracts. Throws until public dest
# nix-daemon TMPDIR is /nix/tmp and tmpfiles includes
# d /nix/tmp 1777 root root -. Do not leave dest TMPDIR as /mnt/hdd/nix-tmp.
# Named dest dest-eval contract:
# surmount_2_nix_hdd_ok_tmpdir_is_nix_tmp
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 build .#checks.x86_64-linux.dest-eval-contracts
#
# Instantiate only. Do not instantiate dest toplevel. Do not dest-build dest ci.
{
  flake ? builtins.getFlake (toString ./..),
  ...
}:
let
  dest = flake.nixosConfigurations.surmount-2;
  destCfg = dest.config;
  tmpdir = destCfg.systemd.services.nix-daemon.environment.TMPDIR or null;
  tmpRule = "d /nix/tmp 1777 root root -";
  rules = destCfg.systemd.tmpfiles.rules or [ ];

  surmount_2_nix_hdd_ok_tmpdir_is_nix_tmp =
    if tmpdir == "/mnt/hdd/nix-tmp" then
      throw "surmount-2-nix-hdd: dest TMPDIR must not remain /mnt/hdd/nix-tmp"
    else if tmpdir != "/nix/tmp" then
      throw (
        "surmount-2-nix-hdd: public dest nix-daemon TMPDIR must be /nix/tmp, got "
        + builtins.toString tmpdir
      )
    else if !(builtins.isList rules && builtins.elem tmpRule rules) then
      throw "surmount-2-nix-hdd: public dest tmpfiles must include d /nix/tmp 1777 root root -"
    else
      true;
in
assert surmount_2_nix_hdd_ok_tmpdir_is_nix_tmp;
"surmount-2-nix-hdd-ok"
