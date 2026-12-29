# Overlays for nixosConfigurations.mail-vps only.
# mkPkgs (checks, including cargo-audit) does not apply this list.
# pins (llvmPackages_21) on mkPkgs rebuild rustc and LLVM, so
# cache.nixos.org 404s. Host nixpkgs glibc is already 2.44, so the
# old glibc-2.44 overlay is not applied.
# surmountNoHaskell overlays rustc, rustc-wrapper, rustc-unwrapped,
# cargo, clippy, rustfmt, rustPlatform, and cargo-auditable to official
# dist 1.101.0 wrapRustcWith (same .drv identity dest-eval pin requires).
# cargo-auditable-0.7.7 is rebuilt on that wrap so switch-to-configuration
# does not close over rustc-wrapper-1.100.1. git and surmount-deploy-host
# take overlay rustPlatform / overlay git so rustc-wrapper-1.99.1 and
# unpinned cargo 6p0dc7id stay out of the mail-vps graph. Do not apply
# nix/horizon-rust-1.101.0-overlay.nix here: that overlay's rustPlatform
# on the host channel interpolates python3 (the throw).
#
# Call as:
#   import ./nix/mail-host-overlays.nix {
#     inherit surmountPins surmountTzdata surmountOverlay
#       surmountNoHaskell glibcHeaderGenOverlay;
#     system = "x86_64-linux";
#   }
{
  surmountPins,
  surmountTzdata,
  surmountOverlay,
  surmountNoHaskell,
  glibcHeaderGenOverlay,
  system,
}:
[
  surmountPins
  surmountTzdata
  (surmountOverlay system)
  surmountNoHaskell
  glibcHeaderGenOverlay
  (import ./bitcoind-32.2-overlay.nix)
]
