# Targeted btop.conf update_ms contract (not the 14-minute module-eval suite).
# Impure flake pin so a later extra-disk nix-eval can load this file.
# Named contract: shipped conf has update_ms = 1000 so host btop starts
# at one-second refresh without a flag. Also asserts pkgs.btop is on
# PATH when surmount.enable, and that activation links the conf for
# root (just btop / Eternal Terminal). This public eval does not import
# private host-local. Never embeds host SKUs, addresses, or disk capacity.
let
  flake = builtins.getFlake (toString ./..);
  system = builtins.currentSystem;
  inherit (flake.inputs.nixpkgs) lib;
  evalBtop =
    extra:
    lib.nixosSystem {
      inherit system;
      modules = [
        ../modules/options.nix
        ../modules/btop.nix
        {
          system.stateVersion = "26.05";
          networking.hostName = "btop-update-ms-eval";
          fileSystems."/" = {
            device = "nodev";
            fsType = "ext4";
          };
          boot.loader.grub.enable = false;
          surmount = extra // {
            enable = extra.enable or true;
          };
        }
      ];
    };
  confText =
    e:
    let
      entry = e.config.environment.etc."xdg/btop/btop.conf" or null;
    in
    if entry == null then
      ""
    else if entry ? source then
      builtins.readFile entry.source
    else if entry ? text then
      entry.text
    else
      "";
  isBtop =
    p:
    (p.pname or "") == "btop"
    || lib.hasPrefix "btop-" (p.name or "")
    || lib.hasSuffix "-btop" (p.name or "");

  t-btop-update-ms-1000 =
    let
      e = evalBtop { };
      text = confText e;
      lines = lib.splitString "\n" text;
      pkgsList = e.config.environment.systemPackages;
      rules = e.config.systemd.tmpfiles.rules;
    in
    assert text != "";
    assert builtins.any isBtop pkgsList;
    assert lib.hasInfix "update_ms = 1000" text;
    assert builtins.any (l: l == "update_ms = 1000") lines;
    assert !(lib.hasInfix "update_ms = 2000" text);
    assert !(lib.hasInfix "update_ms = 500" text);
    assert !(builtins.any (l: l == "update_ms = 100") lines);
    assert builtins.any (r: lib.hasInfix "/root/.config/btop/btop.conf" r) rules;
    "t-btop-update-ms-1000-ok";
in
{
  t-btop-update-ms-1000 = t-btop-update-ms-1000;
}
