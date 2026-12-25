# Leftover vendor tool `.#deploy-rs-switch` already runs as root on
# surmount-1. This dest-contract is not just deploy. just deploy inner
# is the 4-step pipeline. Occupancy IdentityFile lives on horizon just
# deploy. Leftover wrap command text must not pass IdentityFile.
# Child ssh execs frozen live ssh. Child nix always runs real nix copy
# --to ssh://. Sign is on horizon, not /root/keys. Eval-only. Does not
# build the mail host.
#
# Recapture START=2026-12-09T04:55:20Z END=2026-12-09T04:56:19Z EXIT=1
# unique remaining after vendor pkgs.openssh landed on childNixPath:
#   no such identity: /root/.ssh/id_ed25519: No such file or directory
# Wrap leftover 4 closed: vendor wrap no longer uses nsenter -t 1 -m
# in childSsh. Already-root vendor helper does not pass ssh IdentityFile.
# Frozen live ssh is the Rust wrap exec of SURMOUNT_FROZEN_SSH.
# Do not stub dry-run ssh with eval of the remote command. Do not skip
# copy on SURMOUNT_DEPLOY_RS_DRY_ACTIVATE. Do not nsenter. Do not put
# pkgs.openssh on wrap PATH. Do not overrideAttrs wrap pkgs.openssh.
# Do not set require-sigs false. See also GitHub issue 50.
#
#   nix-instantiate --eval --strict --builders '' tests/vendor-deploy-rs-already-root-skips-ssh.nix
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

  uniqueRemaining = "no such identity: /root/.ssh/id_ed25519: No such file or directory";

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
assert
  hasInfix "SURMOUNT_FROZEN_SSH" commandText
  && hasInfix "makeBinaryWrapper" commandText
  && hasInfix "ln -s deploy-rs-switch $out/bin/ssh" commandText
  || throw (
    "child ssh must exec real frozen ssh via the Rust wrap (ln -s deploy-rs-switch ssh); unique remaining "
    + uniqueRemaining
  );
assert
  !(hasInfix "eval \"$1\"" commandText)
  || throw (
    "deploy-app.nix must not stub dry-run ssh with eval of the remote command; unique remaining "
    + uniqueRemaining
  );
assert
  !(hasInfix "SURMOUNT_DEPLOY_RS_DRY_ACTIVATE" commandText)
  || throw (
    "deploy-app.nix must not skip copy --to ssh:// on SURMOUNT_DEPLOY_RS_DRY_ACTIVATE; unique remaining "
    + uniqueRemaining
  );
assert
  hasInfix "ssh://" commandText && hasInfix "ssh-ng://" commandText
  || throw (
    "child nix must still run real nix copy --to ssh:// and ssh-ng://; unique remaining "
    + uniqueRemaining
  );
assert
  !(hasInfix "nsenter" commandText)
  || throw (
    "do not nsenter pid 1; leftover 4 closed; frozen live ssh must exec SURMOUNT_FROZEN_SSH; unique remaining "
    + uniqueRemaining
  );
assert
  !(hasInfix "pkgs.openssh" commandText)
  || throw (
    "do not put pkgs.openssh on vendor wrap PATH; frozen live ssh is SURMOUNT_FROZEN_SSH via the Rust wrap; unique remaining "
    + uniqueRemaining
  );
assert
  !(hasInfix "IdentityFile" commandText)
  || throw (
    "leftover already-root vendor tool .#deploy-rs-switch does not pass ssh IdentityFile; wrap command text must not pass IdentityFile; occupancy IdentityFile lives on horizon just deploy; unique remaining "
    + uniqueRemaining
  );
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
  !(hasInfix "require-sigs" commandText)
  || throw ("do not set require-sigs false; unique remaining " + uniqueRemaining);
assert
  !(hasInfix "path:/mnt/hdd/projects/server" commandText)
  || throw ("forbidden vendor checkout flake ref; unique remaining " + uniqueRemaining);
assert
  !(hasInfix "openssh.override" commandText)
  || throw ("do not overrideAttrs wrap pkgs.openssh; unique remaining " + uniqueRemaining);
assert
  !(hasInfix "overrideAttrs" commandText)
  || throw ("do not overrideAttrs wrap pkgs.openssh; unique remaining " + uniqueRemaining);
{
  ok = "vendor-deploy-rs-already-root-skips-ssh";
  inherit uniqueRemaining;
}
