# Horizon rust overlay on disk. mkPkgsBare does not apply this file
# (overlay poisons glib/maturin/nix-2.36.0 off cache.nixos.org).
# rustc 1.100.1 from nixpkgs-rust
# 90fcc98f (same fetch as nix/mail-host-rust.nix). Cargo is official
# dist 1.100.1 on x86_64-linux, not hydra 4w7i8bjh and not host-channel
# 1.99.1. Other systems take nixpkgs-rust cargo (still 1.100.1).
# rustc is wrapRustcWith (derivation name rustc-wrapper-1.100.1).
# nixpkgs has no rustc-wrapper attr; wrapRustcWith stays the function.
# clippy and rustfmt are nixpkgs-rust 1.100.1 (the same outputs
# nix/rust-toolchain.nix joins for crane). The old "hydra 404" note was
# stale: clippy-1.100.1 and rustfmt-1.100.1 build and sit in the horizon
# store (2026-12-16).
# cargo-auditable and cargo-auditable-cargo-wrapper are rebuilt on the
# overlay cargo. The top-level and rustPackages wrapper otherwise comes
# from the host-channel rust scope and closes over cargo-1.99.1
# (librsvg nativeBuildInputs).
# mdbook builds with overlay rustc 1.100.1. Do not set doCheck=false.
# Mail-host overlay (overlays.nix noHaskell) is separate and keeps
# hydra cargo 4w7i8bjh for nixpkgs rust packages.
#
# Call as: import ./horizon-rust-1.100.1-overlay.nix
final: prev:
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
  inherit (pkgsRust) clippy rustfmt;
  # by-name cargo-auditable is called from the final package set, so it
  # builds on the buildPackages rustc/cargo below (1.100.1). Name it so
  # rustPlatform and the wrapper take the same object.
  inherit (prev) cargo-auditable;
  # prev.rustPackages, not prev.cargo-auditable-cargo-wrapper: the top-level
  # attr inherits from final.rustPackages (this overlay) and would recurse.
  cargo-auditable-cargo-wrapper = prev.rustPackages.cargo-auditable-cargo-wrapper.override {
    inherit cargo cargo-auditable;
  };
  rustPlatform = prev.makeRustPlatform {
    inherit rustc cargo cargo-auditable;
  };
  rustPackages = prev.rustPackages // {
    inherit
      rustc
      cargo
      rustc-unwrapped
      rustc-wrapper
      rustPlatform
      clippy
      rustfmt
      cargo-auditable
      cargo-auditable-cargo-wrapper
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
      clippy
      rustfmt
      cargo-auditable
      cargo-auditable-cargo-wrapper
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
