# Vendor `run .#deploy-rs-switch -- --dry-run` already runs as root on
# surmount-1. deploy-rs must not fail copy on /root/.ssh/id_ed25519.
# Eval-only. Does not build the mail host.
#
# Recapture START=2026-12-09T04:55:20Z END=2026-12-09T04:56:19Z EXIT=1
# unique remaining after vendor pkgs.openssh landed on childNixPath:
#   no such identity: /root/.ssh/id_ed25519: No such file or directory
# Wrap leftover 4 closed: vendor wrap no longer uses nsenter -t 1 -m
# in childSsh. Already-root vendor helper skips ssh IdentityFile.
# Dry-activate local-exec is writeShellScriptBin ssh. Do not nsenter.
# Do not put pkgs.openssh on wrap PATH. Do not overrideAttrs wrap
# pkgs.openssh. Do not set require-sigs false.
#
#   nix-instantiate --eval --strict -A ok tests/vendor-deploy-rs-already-root-skips-ssh.nix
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
assert
  hasInfix "writeShellScriptBin \"ssh\"" commandText
  || throw (
    "deploy-app.nix vendor childNixPath must PATH-first writeShellScriptBin ssh so already-root vendor inner execs the remote command locally; unique remaining "
    + uniqueRemaining
  );
assert
  !(hasInfix "nsenter" commandText)
  || throw (
    "do not nsenter pid 1; leftover 4 closed; already-root ssh stub must eval the remote command locally; unique remaining "
    + uniqueRemaining
  );
assert
  !(hasInfix "pkgs.openssh" commandText)
  || throw (
    "do not put pkgs.openssh on vendor wrap PATH; already-root local-exec ssh stub is writeShellScriptBin ssh; unique remaining "
    + uniqueRemaining
  );
assert
  !(hasInfix "IdentityFile" commandText)
  || throw (
    "already-root vendor helper skips ssh IdentityFile; wrap command text must not pass IdentityFile; unique remaining "
    + uniqueRemaining
  );
assert
  (
    hasInfix "SURMOUNT_DEPLOY_RS_DRY_ACTIVATE" commandText
    && hasInfix "-o|-i|" commandText
    && hasInfix "eval \"$1\"" commandText
  )
  || throw (
    "dry-activate ssh stub must skip -o IdentityFile then eval the remote command locally; unique remaining "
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
