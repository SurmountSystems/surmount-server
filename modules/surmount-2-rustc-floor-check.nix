# Ship crates/surmount-rustc-floor-check on surmount-2 systemPackages.
# Imported only from nix/surmount-2-nixos-modules.nix. Not mail-vps.
# Unconditional: a newly built surmount-2 toplevel always has
# sw/bin/surmount-rustc-floor-check, even before first deploy.

{ pkgs, ... }:
{
  environment.systemPackages = [ pkgs.surmount-rustc-floor-check ];
}
