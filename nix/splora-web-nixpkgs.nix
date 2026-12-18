# Package set for packages.splora-web.
#
# This is not nixosConfigurations.mail-vps.pkgs. The web trunk does not
# take the mail-host pins, glibc, or Python-refusal overlays. Splora
# rev 3081120 does not put Sass on the release web. crane
# buildTrunkPackage still appends dart-sass; nix/packages/splora-web.nix
# removes that input. This import does not rewrite buf and does not
# overlay libcap. mail-vps.pkgs.libcap still uses
# nix/libcap-without-go-overlay.nix.
#
# Rust is the horizon 1.100.1 overlay (same as mkPkgsBare). A plain import
# built trunk, cargo-auditable and crane-utils with host-channel rust
# 1.99.1.
{ nixpkgs, system }:
import nixpkgs {
  inherit system;
  overlays = [ (import ./horizon-rust-1.100.1-overlay.nix) ];
}
