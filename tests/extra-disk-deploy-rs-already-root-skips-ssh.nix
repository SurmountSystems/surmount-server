# Extra-disk `run .#deploy-rs-switch -- --dry-run` already runs as root on
# surmount-1. deploy-rs must not fail copy on /root/.ssh/id_ed25519.
# Eval-only. Does not build the mail host.
#
# Recapture START=2026-12-09T04:59:03Z END=2026-12-09T05:00:03Z EXIT=1
# unique remaining after PATH-first ssh shim used nsenter:
#   nsenter: reassociate to namespaces failed: Operation not permitted
# Extra-disk `nix --store` run is a user namespace. nsenter -t 1 -m
# from that namespace is EPERM. already_root_on_target execs the remote
# command locally. Do not nsenter. Do not overrideAttrs wrap
# pkgs.openssh. Do not set require-sigs false.
#
#   nix-instantiate --eval --strict -A ok tests/extra-disk-deploy-rs-already-root-skips-ssh.nix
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

  uniqueRemaining = "nsenter: reassociate to namespaces failed: Operation not permitted";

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
assert hasInfix "writeShellScriptBin \"ssh\"" commandText
|| throw (
  "deploy-app.nix extra-disk childNixPath must PATH-first writeShellScriptBin ssh so already-root extra-disk inner execs the remote command locally; unique remaining "
  + uniqueRemaining
);
assert !(hasInfix "nsenter" commandText)
|| throw (
  "extra-disk nix --store run is a user namespace; nsenter -t 1 -m is EPERM; already-root ssh shim must exec the remote command locally; unique remaining "
  + uniqueRemaining
);
assert !(hasInfix "pkgs.openssh" commandText)
|| throw (
  "do not put pkgs.openssh on extra-disk wrap PATH; already-root local-exec ssh stub is writeShellScriptBin ssh; unique remaining "
  + uniqueRemaining
);
assert !(hasInfix "require-sigs" commandText)
|| throw ("do not set require-sigs false; unique remaining " + uniqueRemaining);
assert !(hasInfix "path:/mnt/hdd/projects/server" commandText)
|| throw ("forbidden extra-disk checkout flake ref; unique remaining " + uniqueRemaining);
assert !(hasInfix "openssh.override" commandText)
|| throw ("do not overrideAttrs wrap pkgs.openssh; unique remaining " + uniqueRemaining);
assert !(hasInfix "overrideAttrs" commandText)
|| throw ("do not overrideAttrs wrap pkgs.openssh; unique remaining " + uniqueRemaining);
{
  ok = "extra-disk-deploy-rs-already-root-skips-ssh";
  inherit uniqueRemaining;
}
