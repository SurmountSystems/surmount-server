# Overlays for nixosConfigurations.mail-vps only.
# mkPkgs (checks, including cargo-audit) does not apply this list.
# pins (llvmPackages_21) and glibc 2.44 on mkPkgs rebuild rustc and
# LLVM, so cache.nixos.org 404s.
#
# Call as:
#   import ./nix/mail-host-overlays.nix {
#     inherit surmountPins surmountTzdata surmountOverlay
#       surmountNoHaskell glibcHeaderGenOverlay glibc244Overlay;
#     system = "x86_64-linux";
#   }
{
  surmountPins,
  surmountTzdata,
  surmountOverlay,
  surmountNoHaskell,
  glibcHeaderGenOverlay,
  glibc244Overlay,
  system,
}:
[
  surmountPins
  surmountTzdata
  (surmountOverlay system)
  surmountNoHaskell
  glibcHeaderGenOverlay
  glibc244Overlay
]
