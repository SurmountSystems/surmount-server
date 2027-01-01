# Horizon rust overlay on disk. mkPkgsBare does not apply this file
# (overlay poisons glib/maturin/nix-2.36.0 off cache.nixos.org).
# Compilers are official dist 1.101.0 on x86_64-linux: rustc plus rust-std
# through wrapRustcWith, cargo, clippy, rustfmt. Not hydra 4w7i8bjh and
# not host-channel 1.99.1. Other systems throw (official dist tarballs
# are x86_64-unknown-linux-gnu only).
# rustc is wrapRustcWith (derivation name rustc-wrapper-1.101.0).
# nixpkgs has no rustc-wrapper attr; wrapRustcWith stays the function.
# wrapRustcWith comes from nixpkgs-rust 90fcc98 (mail-host-rust.nix)
# for non-compiler attrs only. rustc-unwrapped is official dist, not
# pkgsRust.rustc 1.100.1.
# cargo-auditable is overlaid onto wrapRustcWith 1.101.0. Unoverlaid
# pkgsRust.cargo-auditable uses buildPackages.rustc 1.100.1
# (cargo-auditable-0.7.7). cargo-auditable-cargo-wrapper is rebuilt on
# overlay cargo plus that overlaid cargo-auditable.
# mdbook builds with overlay rustc 1.101.0. Do not set doCheck=false.
# Mail-host overlay (overlays.nix noHaskell) is separate.
#
# Call as: import ./horizon-rust-1.101.0-overlay.nix
final: prev:
let
  pkgsRust = import ./mail-host-rust.nix {
    system = prev.stdenv.hostPlatform.system;
  };
  officialOrThrow =
    name: pkg:
    if prev.stdenv.hostPlatform.system == "x86_64-linux" then
      pkg
    else
      throw "horizon-rust-1.101.0-overlay: official dist ${name} is x86_64-linux only (got ${prev.stdenv.hostPlatform.system})";
  rustc-unwrapped = officialOrThrow "rustc" (
    pkgsRust.callPackage ./official-dist-rustc-1.101.0.nix { }
  );
  rustc = pkgsRust.callPackage ./official-dist-rustc-1.101.0-cmake-path.nix {
    rustc = pkgsRust.wrapRustcWith { inherit rustc-unwrapped; };
  };
  # pkgsRust.callPackage, not prev.callPackage: dest-eval pin identity is
  # mail-host-rust wrapRustcWith. prev is the caller set (host channel on
  # mail-vps) and would mint unpinned 1.101.0 .drv hashes.
  cargo = officialOrThrow "cargo" (pkgsRust.callPackage ./official-dist-cargo-1.101.0.nix { });
  clippy = officialOrThrow "clippy" (pkgsRust.callPackage ./official-dist-clippy-1.101.0.nix { });
  rustfmt = officialOrThrow "rustfmt" (pkgsRust.callPackage ./official-dist-rustfmt-1.101.0.nix { });
  rustc-wrapper = rustc;
  # Overlay cargo-auditable onto wrapRustcWith 1.101.0. Unoverlaid
  # pkgsRust.cargo-auditable closes over buildPackages.rustc 1.100.1.
  # Do not inherit (pkgsRust) cargo-auditable. prev on mail-vps is the
  # host channel and would close over rustc-wrapper-1.99.1.
  cargo-auditable = pkgsRust.cargo-auditable.override {
    inherit (pkgsRust) makeRustPlatform;
    buildPackages = pkgsRust.buildPackages // {
      inherit rustc cargo rustc-unwrapped;
      rustc-wrapper = rustc;
    };
  };
  # pkgsRust.rustPackages, not prev.cargo-auditable-cargo-wrapper: the
  # top-level attr inherits from final.rustPackages (this overlay) and
  # would recurse. Overlay cargo is official dist 1.101.0.
  cargo-auditable-cargo-wrapper = pkgsRust.rustPackages.cargo-auditable-cargo-wrapper.override {
    inherit cargo cargo-auditable;
  };
  rustPlatform = pkgsRust.makeRustPlatform {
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
  # member inherit of [lints]. cargo missing_lints_inheritance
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
  # rust 1.101.0 only. Do not replace the rest of buildPackages.
  # Do not overwrite wrapRustcWith (the wrapper function).
  buildPackages = prev.buildPackages // rustAttrs;
}
