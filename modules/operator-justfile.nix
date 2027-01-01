# Guest /root/justfile: diagnose wrappers. Source is contrib/guest-root-justfile
# in this repo. Do not hand-place a justfile only on one host.

{
  config,
  lib,
  pkgs,
  ...
}:
let
  cfg = config.surmount;
  inherit (lib) mkIf;
  etcRel = "surmount/root-justfile";
  etcAbs = "/etc/${etcRel}";
in
{
  config = mkIf cfg.enable {
    # Operator command runner for /root/justfile. No service executes
    # just. cargo and rustc are build-time inputs only: the runtime
    # closure of the just package is just, glibc, gcc-lib, libidn2 and
    # libunistring. Recipes run under the shell named in the justfile.
    # withDocumentation = false drops the mdbook HTML book (the doc
    # output) and its mdbook build input. The man page and shell
    # completions stay. On this toolchain mdbook 0.5.4's
    # preprocessor snapshot tests fail, because cargo 1.100.1 prints a
    # workspace.lints hint the snapshots do not contain.
    environment.systemPackages = [ (pkgs.just.override { withDocumentation = false; }) ];
    environment.etc.${etcRel}.source = ../contrib/guest-root-justfile;
    systemd.tmpfiles.rules = [
      "L+ /root/justfile - - - - ${etcAbs}"
    ];
  };
}
