# Leftover vendor tool `.#deploy-rs-switch` must find ssh after the
# profile builds, without wrapping OpenSSH. This dest-contract is not
# just deploy. just deploy inner is the 4-step pipeline. Child nix
# always runs real nix copy --to ssh:// and ssh-ng://. Child ssh execs
# frozen live ssh. Sign is on horizon, not /root/keys. Eval-only. Does
# not build the mail host.
#
# Recapture START=2026-12-09T04:24:14Z END=2026-12-09T04:51:43Z EXIT=1
# unique remaining:
#   error: Could not find executable 'ssh'
#   error: failed to start SSH connection to 'surmount-1'
#   Failed to push profile system to node mail-vps: Copy exited with status 1
#
# PATH already prepended /run/current-system/sw/bin. Live ssh is
# openssh-10.5p1 43zp0r02. Vendor store does not contain that path
# (SAMPLE=2026-12-09T04:55:33Z EXTRA_HAS_LIVE_SSH=no). Vendor
# --store bind makes live ssh dangle. Wrap PATH must not add OpenSSH.
# Wrap PATH has pkgs.coreutils. Frozen live ssh is SURMOUNT_FROZEN_SSH
# via the Rust wrap (ln -s deploy-rs-switch ssh). Do not stub dry-run
# ssh with eval of the remote command. Do not skip copy on
# SURMOUNT_DEPLOY_RS_DRY_ACTIVATE.
# Do not nsenter pid 1. Do not overrideAttrs wrap. Do not set
# require-sigs false. See also GitHub issue 50.
#
#   nix-instantiate --eval --strict --builders '' tests/vendor-deploy-rs-must-find-ssh.nix
let
  hasInfix =
    needle: hay:
    let
      n = builtins.stringLength needle;
      h = builtins.stringLength hay;
      go =
        i:
        if i + n > h then
          false
        else if builtins.substring i n hay == needle then
          true
        else
          go (i + 1);
    in
    go 0;

  splitLines = text: builtins.filter builtins.isString (builtins.split "\n" text);

  uniqueRemaining = "Could not find executable 'ssh'";
  uniqueSshConn = "failed to start SSH connection to 'surmount-1'";
  uniqueCopy = "Failed to push profile system to node mail-vps: Copy exited with status 1";

  app = builtins.readFile ../nix/deploy-app.nix;
  flake = builtins.readFile ../flake.nix;
  startsComment =
    line:
    let
      trimLeft =
        s:
        if s == "" then
          s
        else if builtins.substring 0 1 s == " " then
          trimLeft (builtins.substring 1 (builtins.stringLength s - 1) s)
        else
          s;
      t = trimLeft line;
    in
    t != "" && builtins.substring 0 1 t == "#";
  commandLines = builtins.filter (line: !startsComment line) (splitLines app);
  commandText = builtins.concatStringsSep "\n" commandLines;
  leftoverSwitchImport = "deploy-rs-switch = import ./nix/deploy-app.nix";
in
assert hasInfix uniqueRemaining uniqueRemaining;
assert hasInfix uniqueSshConn uniqueSshConn;
assert hasInfix uniqueCopy uniqueCopy;
assert
  hasInfix "childNixPath" commandText
  || throw ("deploy-app.nix must keep childNixPath on PATH; unique remaining " + uniqueRemaining);
assert
  hasInfix "/run/current-system/sw/bin" commandText
  || throw (
    "deploy-app.nix wrap PATH must include /run/current-system/sw/bin so live host ssh is found; unique remaining "
    + uniqueRemaining
  );
assert
  hasInfix "pkgs.coreutils" commandText
  || throw (
    "deploy-app.nix vendor wrap PATH must include pkgs.coreutils; unique remaining " + uniqueRemaining
  );
assert
  !(hasInfix "pkgs.openssh" commandText)
  || throw (
    "do not put pkgs.openssh on vendor wrap PATH; live ssh is /run/current-system/sw/bin; unique remaining "
    + uniqueRemaining
    + "; also "
    + uniqueSshConn
    + "; also "
    + uniqueCopy
  );
assert
  !(hasInfix "SURMOUNT_DEPLOY_RS_DRY_ACTIVATE" commandText)
  || throw (
    "deploy-app.nix must not skip copy --to ssh:// on SURMOUNT_DEPLOY_RS_DRY_ACTIVATE; unique remaining "
    + uniqueCopy
  );
assert
  hasInfix "ssh://" commandText && hasInfix "ssh-ng://" commandText
  || throw (
    "child nix must still run real nix copy --to ssh:// and ssh-ng://; unique remaining " + uniqueCopy
  );
assert
  hasInfix "SURMOUNT_FROZEN_SSH" commandText
  && hasInfix "makeBinaryWrapper" commandText
  && hasInfix "ln -s deploy-rs-switch $out/bin/ssh" commandText
  || throw (
    "child ssh must exec real frozen ssh via the Rust wrap (ln -s deploy-rs-switch ssh), not pkgs.openssh; unique remaining "
    + uniqueRemaining
  );
assert
  !(hasInfix "eval \"$1\"" commandText)
  || throw (
    "deploy-app.nix must not stub dry-run ssh with eval of the remote command; unique remaining "
    + uniqueRemaining
  );
assert
  hasInfix "--checksigs" commandText
  || throw ("deploy-app.nix must keep --checksigs; unique remaining " + uniqueRemaining);
assert
  !(hasInfix "/root/keys" commandText)
  || throw (
    "sign is on horizon, not /root/keys; deploy-app.nix must not put /root/keys on the wrap; unique remaining "
    + uniqueRemaining
  );
assert
  builtins.any (line: hasInfix leftoverSwitchImport line) (splitLines flake)
  || throw (
    "leftover vendor tool flake apps.deploy-rs-switch must import nix/deploy-app.nix; not just deploy inner; unique remaining "
    + uniqueRemaining
  );
assert
  !(hasInfix "nsenter" commandText)
  || throw ("frozen live ssh must not nsenter pid 1 mount namespace; unique remaining " + uniqueCopy);
assert
  !(hasInfix "require-sigs" commandText)
  || throw ("do not set require-sigs false; unique remaining " + uniqueRemaining);
assert
  !(hasInfix "path:/mnt/hdd/projects/server" commandText)
  || throw ("forbidden vendor checkout flake ref; unique remaining " + uniqueRemaining);
assert
  !(hasInfix "openssh.override" commandText)
  || throw ("do not overrideAttrs wrap OpenSSH; unique remaining " + uniqueRemaining);
assert
  !(hasInfix "overrideAttrs" commandText)
  || throw ("do not overrideAttrs wrap OpenSSH; unique remaining " + uniqueRemaining);
{
  ok = "vendor-deploy-rs-finds-ssh";
  inherit uniqueRemaining uniqueSshConn uniqueCopy;
}
