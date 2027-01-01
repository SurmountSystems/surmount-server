# Dest vs mail-vps scram floor, dest builder jobs, empty preSwitchChecks.
# Imported by dest-eval-contracts. dest-eval-contracts load passes
# { inherit flake; }. Compares dest.system.preSwitchChecksScript and
# mail.system.preSwitchChecksScript to lib.getExe' of that host's
# coreutils true. Throws if they differ. Do not fall back missing
# destExe attrs to true.
#
#   nix --option builders '' --option max-jobs 0 --option cores 0 eval --impure --raw --expr 'import ./tests/scram-avail-floor.nix {}'
#
# Instantiate only. Do not nix build. Do not just deploy.
{
  flake ? builtins.getFlake (toString ./..),
  ...
}:
let
  self = flake;
  pkgs = flake.inputs.nixpkgs.legacyPackages.x86_64-linux;
  lib = pkgs.lib;
  destCfg = self.nixosConfigurations.surmount-2;
  mailCfg = self.nixosConfigurations.mail-vps;
  dest = destCfg.config;
  mail = mailCfg.config;
  destTrue = lib.getExe' destCfg.pkgs.coreutils "true";
  mailTrue = lib.getExe' mailCfg.pkgs.coreutils "true";
  check = name: cond: if cond then true else throw "scram-avail-floor: ${name}";
  # config.system.preSwitchChecks apply throws when stock nixpkgs still
  # sets switchInhibitors / no-nix-channel. Empty here means Surmount
  # hosts add no fragments: definition files are only nixpkgs.
  isStockNixpkgs = f: builtins.replaceStrings [ "/nixos/modules/" ] [ "" ] (toString f) != toString f;
  destLocs = map (d: toString d.file) destCfg.options.system.preSwitchChecks.definitionsWithLocations;
  mailLocs = map (d: toString d.file) mailCfg.options.system.preSwitchChecks.definitionsWithLocations;
  contracts =
    check "dest surmount.scram.availFloorGiB == 32" (dest.surmount.scram.availFloorGiB == 32)
    && check "mail-vps surmount.scram.availFloorGiB == 16" (mail.surmount.scram.availFloorGiB == 16)
    && check "dest surmount.remoteBuilder.maxJobs == 80" (dest.surmount.remoteBuilder.maxJobs == 80)
    && check "dest surmount.remoteBuilder.buildCores == 80" (
      dest.surmount.remoteBuilder.buildCores == 80
    )
    && check "dest surmount.scram.logIdle == false" (dest.surmount.scram.logIdle == false)
    && check "dest surmount.scram.pollIntervalSecs == 1" (dest.surmount.scram.pollIntervalSecs == 1)
    && check "dest system.preSwitchChecks empty" (builtins.all isStockNixpkgs destLocs)
    && check "mail-vps system.preSwitchChecks empty" (builtins.all isStockNixpkgs mailLocs)
    && check "dest pre-switch is coreutils true" (dest.system.preSwitchChecksScript == destTrue)
    && check "mail-vps pre-switch is coreutils true" (mail.system.preSwitchChecksScript == mailTrue);
  nixpkgs = self.inputs.nixpkgs;
  refuseEval = builtins.tryEval (
    (import "${nixpkgs}/nixos/lib/eval-config.nix" {
      system = "x86_64-linux";
      modules = [
        {
          nixpkgs.pkgs = pkgs;
          nixpkgs.hostPlatform = "x86_64-linux";
        }
        ../modules/options.nix
        { system.preSwitchChecks.mustRefuse = "x"; }
      ];
    }).config.system.preSwitchChecks
  );
in
assert contracts;
assert
  refuseEval.success == false
  || throw "scram-avail-floor: non-empty preSwitchChecks must refuse eval";
"scram-avail-floor-ok"
