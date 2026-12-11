# Vendor `run .#deploy-rs-switch -- --dry-run` must find ssh after
# the profile builds, without wrapping OpenSSH, and must not nix copy
# the profile onto live NVMe /nix/store. Eval-only. Does not build the
# mail host.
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
# Wrap PATH has pkgs.coreutils. Dry-run sets
# SURMOUNT_DEPLOY_RS_DRY_ACTIVATE so child nix no-ops nix copy --to
# ssh:// and ssh-ng:// onto NVMe. Local-exec ssh stub is
# writeShellScriptBin ssh. Do not nsenter pid 1. Do not overrideAttrs
# wrap. Do not set require-sigs false.
#
#   nix-instantiate --eval --strict -A ok tests/vendor-deploy-rs-must-find-ssh.nix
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
  hasInfix "SURMOUNT_DEPLOY_RS_DRY_ACTIVATE" commandText
  || throw (
    "deploy-app.nix must set SURMOUNT_DEPLOY_RS_DRY_ACTIVATE=1 on vendor dry-activate so child nix can skip ssh copy onto NVMe; unique remaining "
    + uniqueCopy
  );
assert
  hasInfix "ssh://" commandText && hasInfix "ssh-ng://" commandText
  || throw (
    "deploy-app.nix child nix must recognize nix copy --to ssh:// and ssh-ng:// during dry-activate; unique remaining "
    + uniqueCopy
  );
assert
  hasInfix "writeShellScriptBin \"ssh\"" commandText
  || throw (
    "dry-activate local-exec ssh stub must be writeShellScriptBin ssh, not pkgs.openssh; unique remaining "
    + uniqueRemaining
  );
assert
  !(hasInfix "nsenter" commandText)
  || throw (
    "dry-activate local-exec must not nsenter pid 1 mount namespace (live NVMe /nix/store); unique remaining "
    + uniqueCopy
  );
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
