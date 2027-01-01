# Dest mill instantiate-only contract for SER-40 (surmount-2 emits zero splora-*
# stub units; mail-vps keeps the real services.splora module enabled with all 4
# splora-{liquid,mutinynet,testnet3,testnet4} units).
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --impure --raw --file tests/splora-stub-units-dest-eval.nix
let
  flake = builtins.getFlake (toString ./..);
  lib = flake.inputs.nixpkgs.lib;
  s2 = flake.nixosConfigurations.surmount-2;
  mail = flake.nixosConfigurations.mail-vps;

  s2SploraNames = builtins.filter (n: lib.hasPrefix "splora-" n) (
    builtins.attrNames s2.config.systemd.services
  );

  expectedMailInstances = [
    "liquid"
    "mutinynet"
    "testnet3"
    "testnet4"
  ];

  mailUnitCheck =
    inst:
    let
      unit = "splora-${inst}";
    in
    if !(mail.config.systemd.services ? ${unit}) then
      throw "splora-stub-units: mail-vps missing ${unit}.service"
    else if !(mail.config.services.splora.instances.${inst}.enable or false) then
      throw "splora-stub-units: mail-vps services.splora.instances.${inst}.enable is false"
    else
      "${unit}:ok";
in
if s2SploraNames != [ ] then
  throw "splora-stub-units: surmount-2 must emit zero splora-* units; got: ${builtins.concatStringsSep ", " s2SploraNames}"
else if (s2.options.services ? splora) then
  throw "splora-stub-units: surmount-2 must not stub options.services.splora"
else if !(mail.options.services ? splora) || !(mail.options.services.splora ? package) then
  throw "splora-stub-units: mail-vps missing real nixosModules.splora (options.services.splora.package)"
else if !(mail.config.services.splora.enable or false) then
  throw "splora-stub-units: mail-vps services.splora.enable must be true"
else
  builtins.concatStringsSep "\n" (
    [ "surmount-2-zero-splora-units:ok" ] ++ map mailUnitCheck expectedMailInstances
  )
