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
# cargo-auditable and cargo-auditable-cargo-wrapper are rebuilt on the
# overlay cargo. The top-level and rustPackages wrapper otherwise comes
# from the host-channel rust scope and closes over cargo-1.99.1
# (librsvg nativeBuildInputs).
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
  rustc = pkgsRust.wrapRustcWith { inherit rustc-unwrapped; };
  cargo = officialOrThrow "cargo" (prev.callPackage ./official-dist-cargo-1.101.0.nix { });
  clippy = officialOrThrow "clippy" (prev.callPackage ./official-dist-clippy-1.101.0.nix { });
  rustfmt = officialOrThrow "rustfmt" (prev.callPackage ./official-dist-rustfmt-1.101.0.nix { });
  rustc-wrapper = rustc;
  # by-name cargo-auditable is called from the final package set, so it
  # builds on the buildPackages rustc/cargo below (1.101.0). Name it so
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
