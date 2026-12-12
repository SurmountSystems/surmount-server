# nix run .#deploy-copy-rehearsal -- [--host HOST] [--vendor-store DIR] TOPLEVEL
#
# Live-disk vs live-DB copy rehearsal (just deploy step 2). Body is
# nix/deploy-copy-rehearsal.sh. pkgs is mkPkgsBare (plain nixpkgs), so
# no workspace Rust build and no unsigned vendor cargo lands on the
# laptop store. jq parses nix path-info --json --json-format 2 locally.
# ssh is the caller's from PATH. HOST defaults to surmount-1.
{ pkgs }:
let
  program = pkgs.writeShellApplication {
    name = "deploy-copy-rehearsal";
    runtimeInputs = [
      pkgs.coreutils
      pkgs.gnused
      pkgs.jq
    ];
    text = builtins.readFile ./deploy-copy-rehearsal.sh;
  };
in
{
  type = "app";
  program = "${program}/bin/deploy-copy-rehearsal";
  meta.description = "Live-disk vs live-DB copy rehearsal for one deploy target host";
}
