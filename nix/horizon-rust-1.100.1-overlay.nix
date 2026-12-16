# Horizon / mkPkgsBare rust overlay. rustc 1.100.1 from nixpkgs-rust
# 90fcc98f (same fetch as nix/mail-host-rust.nix). Cargo is official
# dist 1.100.1 on x86_64-linux, not hydra 4w7i8bjh and not host-channel
# 1.99.1. Other systems take nixpkgs-rust cargo (still 1.100.1).
# rustc is wrapRustcWith (derivation name rustc-wrapper-1.100.1).
# nixpkgs has no rustc-wrapper attr; wrapRustcWith stays the function.
# Do not overlay rustfmt/clippy: nixpkgs-rust those hydra 404.
# mdbook builds with overlay rustc 1.100.1. Do not set doCheck=false.
# Mail-host overlay (overlays.nix noHaskell) is separate and keeps
# hydra cargo 4w7i8bjh for nixpkgs rust packages.
#
# Call as: import ./horizon-rust-1.100.1-overlay.nix
_final: prev:
let
  pkgsRust = import ./mail-host-rust.nix {
    system = prev.stdenv.hostPlatform.system;
  };
  rustc = pkgsRust.rustc;
  cargo =
    if prev.stdenv.hostPlatform.system == "x86_64-linux" then
      prev.callPackage ./official-dist-cargo-1.100.1.nix { }
    else
      pkgsRust.cargo;
  rustc-unwrapped = pkgsRust.rustc-unwrapped;
  rustc-wrapper = rustc;
  rustPlatform = prev.makeRustPlatform {
    inherit rustc cargo;
  };
  rustPackages = prev.rustPackages // {
    inherit
      rustc
      cargo
      rustc-unwrapped
      rustc-wrapper
      rustPlatform
      ;
  };
  # rust-lang/mdBook 7a8d704 (Fix new cargo/clippy lints): workspace
  # member inherit of [lints]. cargo 1.100.1 missing_lints_inheritance
  # otherwise pollutes failing_preprocessor and nop_preprocessor stderr.
  mdbook = (prev.mdbook.override { inherit rustPlatform; }).overrideAttrs (old: {
    patches = (old.patches or [ ]) ++ [
      ./patches/mdbook-remove-emphasis-workspace-lints.patch
    ];
  });
  rustAttrs = {
    inherit
      rustc
      cargo
      rustc-unwrapped
      rustc-wrapper
      rustPlatform
      rustPackages
      mdbook
      ;
  };
in
rustAttrs
// {
  # NativeBuildInputs look up rustc on buildPackages. Shallow merge
  # rust 1.100.1 only. Do not replace the rest of buildPackages.
  buildPackages = prev.buildPackages // rustAttrs;
}
