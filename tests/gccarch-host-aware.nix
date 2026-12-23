# Dest-eval: gccarch tokens and host-aware client job knobs.
# Throws until dest extra-system-features lists gccarch-x86-64-v3 and
# gccarch-x86-64-v4, client wrappers are host-aware (mail-vps v3-only;
# dest v3 and v4), dest client max-jobs is 0 or 80 never 32, and
# mail-vps stays 32.
#
# gccarch dest-eval evals remote-builder defaults with hostname. It does
# not import hosts/surmount-2/configuration.nix.
#
# Horizon must not nix-build this file. Dest eval uses
# --option builders '' --option max-jobs 0 --option cores 0.

let
  flake = builtins.getFlake (toString ../.);
  inherit (flake.inputs.nixpkgs) lib;
  pkgs = flake.inputs.nixpkgs.legacyPackages.x86_64-linux;

  evalHost =
    { hostName }:
    lib.nixosSystem {
      system = "x86_64-linux";
      modules = [
        ../modules/options.nix
        ../modules/remote-builder.nix
        {
          nixpkgs.overlays = [
            (_final: prev: {
              surmount-niced-builder = prev.writeShellScriptBin "surmount-niced-builder" "exit 0";
            })
          ];
          networking.hostName = hostName;
          system.stateVersion = "25.11";
          fileSystems."/" = {
            device = "nodev";
            fsType = "ext4";
          };
          boot.loader.grub.enable = false;
          surmount.enable = true;
          surmount.remoteBuilder.enable = true;
        }
      ];
    };

  mailEval = evalHost { hostName = "mail-vps"; };

  destEval = evalHost { hostName = "surmount-2"; };

  destFeatures = destEval.config.nix.settings.extra-system-features or [ ];
  destHasV3 = builtins.elem "gccarch-x86-64-v3" destFeatures;
  destHasV4 = builtins.elem "gccarch-x86-64-v4" destFeatures;
  destHasRemote = builtins.elem "surmount-remote" destFeatures;

  destClientJobs = destEval.config.nix.settings.max-jobs or 32;
  destJobsOk = destClientJobs == 0 || destClientJobs == 80;

  mailClientJobs = mailEval.config.nix.settings.max-jobs or 0;
  mailJobsOk = mailClientJobs == 32;

  mailFeatures = mailEval.config.nix.settings.extra-system-features or [ ];
  mailHasV3 = builtins.elem "gccarch-x86-64-v3" mailFeatures;
  mailHasV4 = builtins.elem "gccarch-x86-64-v4" mailFeatures;
  mailHasRemote = builtins.elem "surmount-remote" mailFeatures;
  mailV3Only = mailHasV3 && !mailHasV4;

  destHostAware = destHasV3 && destHasV4 && destHasRemote;
in
assert
  destHasV3 || throw "gccarch-host-aware: dest extra-system-features must list gccarch-x86-64-v3";
assert
  destHasV4 || throw "gccarch-host-aware: dest extra-system-features must list gccarch-x86-64-v4";
assert
  destHasRemote || throw "gccarch-host-aware: dest extra-system-features must list surmount-remote";
assert
  destJobsOk
  || throw "gccarch-host-aware: dest client max-jobs must be 0 or 80, never 32 (got ${toString destClientJobs})";
assert
  mailJobsOk
  || throw "gccarch-host-aware: mail-vps client max-jobs must stay 32 (got ${toString mailClientJobs})";
assert
  mailHasRemote
  || throw "gccarch-host-aware: mail-vps extra-system-features must list surmount-remote";
assert
  mailV3Only
  || throw "gccarch-host-aware: mail-vps target must be v3-only (v3=${toString mailHasV3} v4=${toString mailHasV4})";
assert
  destHostAware
  || throw "gccarch-host-aware: dest target must advertise gccarch-x86-64-v3 and gccarch-x86-64-v4";
{
  inherit
    destHasV3
    destHasV4
    destHasRemote
    destClientJobs
    mailClientJobs
    mailV3Only
    destHostAware
    ;
}
