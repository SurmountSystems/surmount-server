# Inner Nix 2.36.0 pin is not vendor Determinate 3.24.2.
# Eval-only. Imports the shipped pin. Reads the wrap and recipe sources.
# Does not build the mail host and does not call getFlake.
#
#   nix-instantiate --eval --strict tests/mail-host-inner-nix.nix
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

  pin = import ../nix/packages/mail-host-nix-pin.nix;
  wrap = builtins.readFile ../nix/packages/surmount-deploy-host.nix;
  deployHostNix = builtins.readFile ../nix/packages/deploy-host-nix.nix;
  rustPin = builtins.readFile ../crates/surmount-deploy-host/src/mail_host_nix_pin.rs;
  toolPath = builtins.readFile ../crates/surmount-deploy-host/src/tool_path.rs;
  recipes = builtins.readFile ../nix/just-recipe-apps.nix;
  justfile = builtins.readFile ../justfile;

  rustStoreLines = builtins.filter (
    line:
    builtins.match "pub const STORE_DIR: &str = \"/nix/store/[0-9a-z]+-nix-2\\.36\\.0\";" line != null
  ) (splitLines rustPin);
  rustStoreDir =
    let
      line = builtins.head rustStoreLines;
      m = builtins.match "pub const STORE_DIR: &str = \"([^\"]+)\";" line;
    in
    if rustStoreLines == [ ] then
      throw "mail_host_nix_pin.rs STORE_DIR is not a nix-2.36.0 store path"
    else if builtins.length rustStoreLines != 1 then
      throw "mail_host_nix_pin.rs STORE_DIR matched more than once"
    else if m == null then
      throw "mail_host_nix_pin.rs STORE_DIR did not capture"
    else
      builtins.head m;

  literalSurmountNix = "--set SURMOUNT_NIX $" + "{pin.nix}";
in
assert builtins.isString pin.storeDir;
assert builtins.isString pin.nix;
assert hasInfix "-nix-2.36.0" pin.storeDir;
assert pin.nix == (pin.storeDir + "/bin/nix");
assert !(hasInfix "determinate" pin.storeDir);
assert !(hasInfix "8aks5953ia2xq173x9mbplnahbzlmxdn" pin.nix);
assert rustStoreDir == pin.storeDir;
assert hasInfix "mail-host-nix-pin.nix" wrap;
assert hasInfix literalSurmountNix wrap;
assert hasInfix "pkgs.jq" wrap;
assert hasInfix "pkgs.gnutar" wrap;
assert hasInfix "pkgs.bash" wrap;
assert hasInfix "pkgs.coreutils" wrap;
assert hasInfix "pkgs.gnused" wrap;
assert hasInfix "pkgs.gnugrep" wrap;
assert hasInfix "pkgs.util-linux" wrap;
assert hasInfix "pkgs.systemd" wrap;
assert !(hasInfix "pkgs.openssh" wrap);
assert hasInfix "mail-host-nix-pin.nix" deployHostNix;
assert hasInfix "2.36.0" deployHostNix;
assert !(hasInfix "8aks5953ia2xq173x9mbplnahbzlmxdn" wrap);
assert !(hasInfix "8aks5953ia2xq173x9mbplnahbzlmxdn" deployHostNix);
assert hasInfix "pinned_nix_executable" toolPath;
assert hasInfix "is_determinate_nix_path" toolPath;
assert hasInfix "\"deploy-dry-run\"" recipes;
assert hasInfix "surmount-deploy-host" recipes;
assert hasInfix "/bin/surmount-deploy-host" recipes;
assert !(hasInfix "/bin/deploy-rs" recipes);
assert !(hasInfix "nix run .#deploy-dry-run -- \"$@\"" justfile);
assert hasInfix "run .#deploy-rs-switch" justfile;
assert hasInfix "--store /mnt/hdd/projects/server/vendor/nix-store" justfile;
assert !(hasInfix ".grok-scratch" justfile);
assert !(hasInfix "vendor-deploy-dry-run-systemd.sh" justfile);
assert !(hasInfix "script/vendor-deploy.sh" justfile);
assert !(builtins.pathExists ../script/vendor-deploy.sh);
assert hasInfix "IdentityFile" justfile;
{
  ok = "inner-nix-pinned-not-determinate";
  inherit (pin) nix storeDir;
}
