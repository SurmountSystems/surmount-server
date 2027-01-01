# Surmount-2 NixOS module list. Do not import ../modules (that pulls the mail stack).
#
# Wire-2 replaces the inline nixosConfigurations.surmount-2 modules list in
# flake.nix with:
#   (import ./nix/surmount-2-nixos-modules.nix {
#     inherit
#       lanzaboote
#       sops-nix
#       surmountPins
#       surmountTzdata
#       surmountOverlay
#       surmountNoHaskell
#       glibcHeaderGenOverlay
#       ;
#   })
#   ++ hostLocalSurmount2Modules
#
# Paths are relative to this file (nix/); ../ is the flake root. sops-nix is
# required because modules/secrets.nix sets sops.age when surmount.enable is
# true.

{
  lanzaboote,
  sops-nix,
  surmountPins,
  surmountTzdata,
  surmountOverlay,
  surmountNoHaskell,
  glibcHeaderGenOverlay,
}:
[
  sops-nix.nixosModules.sops
  lanzaboote.nixosModules.lanzaboote
  ../modules/options.nix
  # T9 Splora HA contracts (dual indexers, independent chain sources,
  # onion RPC forbid). Host-local enables instances when services.splora
  # exists. Do not import the flake-input NixOS module here (no cargo).
  ../modules/splora-indexer.nix
  ../modules/secrets.nix
  ../modules/bus-relay.nix
  # Mutual and witness uptime probes. Default off. Overlay
  # pkgs.surmount-uptime-monitor. Do not set enable = true here.
  ../modules/uptime-monitor.nix
  ../modules/surmount-2-rustc-floor-check.nix
  ../modules/surmount-2-nix-store-signing.nix
  ../modules/hardening.nix
  # Disjoint mutual recovery SSH (host-path identity, never store keys).
  ../modules/mutual-recovery-ssh.nix
  ../modules/logging.nix
  ../modules/remote-builder.nix
  ../modules/btop.nix
  ../modules/inxi.nix
  ../modules/perf-tools.nix
  ../modules/scram.nix
  ../modules/systemd-mount-namespace-off.nix
  ../modules/deploy-rs-run-dir.nix
  # Per-host DNS-01 TLS and DKIM. Default off. Overlay
  # pkgs.surmount-host-identity before enable = true.
  ../modules/ha-certificates.nix
  ./mail-vps-disable-cinnamon.nix
  # dest is x86-64-v4 and still advertises gccarch-x86-64-v3 so it can build mail-vps.
  ../modules/mail-host-cpu.nix
  ../modules/mail-host-rust-cpu.nix
  ../hosts/surmount-2/configuration.nix
  (
    { ... }:
    {
      nixpkgs.overlays = import ./mail-host-overlays.nix {
        inherit
          surmountPins
          surmountTzdata
          surmountOverlay
          surmountNoHaskell
          glibcHeaderGenOverlay
          ;
        system = "x86_64-linux";
      };
    }
  )
]
