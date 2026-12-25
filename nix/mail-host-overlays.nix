# Overlays for nixosConfigurations.mail-vps only.
# mkPkgs (checks, including cargo-audit) does not apply this list.
# pins (llvmPackages_21) on mkPkgs rebuild rustc and LLVM, so
# cache.nixos.org 404s. Host nixpkgs glibc is already 2.44, so the
# old glibc-2.44 overlay is not applied.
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
]
