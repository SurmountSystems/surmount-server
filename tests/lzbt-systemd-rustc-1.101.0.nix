# Named evaluation only. Store-path identity plus source identity.
# Does not import the crane derivation. Does not nix build. Does not
# instantiate nixosConfigurations.surmount-2.config.system.build.toplevel.
#
#   nix --option builders '' --option max-jobs 0 eval --raw --file tests/lzbt-systemd-rustc-1.101.0.nix
let
  hasInfix = needle: hay: builtins.replaceStrings [ needle ] [ "" ] hay != hay;

  id = import ./rustc-floor-identity-lib.nix;

  allowedText = builtins.readFile ../crates/surmount-rustc-floor-check/testdata/allowed-1.101.0.txt;
  pkgText = builtins.readFile ../nix/packages/lzbt-systemd.nix;
  overlayText = builtins.readFile ../nix/overlays.nix;
  craneText = builtins.readFile ../nix/crane-rust.nix;
  toolchainText = builtins.readFile ../nix/rust-toolchain.nix;

  pinRustc = "/nix/store/11111111111111111111111111111111-rustc-1.101.0";
  belowFloorRustc = "/nix/store/11111111111111111111111111111111-rustc-1.100.1";
  overlay198 = "/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-rustc-1.98.1";

  allowedSet = id.storePathsIn allowedText;
  pinHits = id.classifiedViolations pinRustc allowedText;
  belowHits = id.classifiedViolations belowFloorRustc allowedText;
  overlayHits = id.classifiedViolations overlay198 allowedText;
in
if !id.isAllowed pinRustc allowedSet then
  throw "allowed-1.101.0.txt must pin rustc-1.101.0 store-path identity"
else if pinHits != [ ] then
  throw ("rustc-1.101.0 pin must pass classifiedViolations: " + builtins.concatStringsSep " " pinHits)
else if belowHits == [ ] then
  throw "rustc-1.100.1 must fail rustc-floor identity as below-floor"
else if overlayHits == [ ] then
  throw "rust-overlay rustc-1.98.1 store path must fail rustc-floor identity"
else if !(builtins.elem overlay198 overlayHits) then
  throw ("classifiedViolations must name rustc-1.98.1: " + builtins.concatStringsSep " " overlayHits)
else if !hasInfix "import ../rust-toolchain.nix" pkgText then
  throw "lzbt-systemd.nix must import nix/rust-toolchain.nix"
else if !hasInfix "craneLib.overrideToolchain" pkgText then
  throw "lzbt-systemd.nix must overrideToolchain with rust-toolchain.nix"
else if !hasInfix "crane-rust.nix" pkgText then
  throw "lzbt-systemd.nix must name nix/crane-rust.nix as the craneLib rustc source"
else if !hasInfix "passthru" pkgText || !hasInfix "rustc = pkgsRust.rustc" pkgText then
  throw "lzbt-systemd.nix must set passthru.rustc = pkgsRust.rustc"
else if !hasInfix "1.101.0" pkgText then
  throw "lzbt-systemd.nix must name rustc 1.101.0"
else if !hasInfix "version = \"1.2.0\"" pkgText then
  throw "lzbt-systemd.nix must set Lanzaboote app version 1.2.0 (compiler floor is rustc 1.101.0)"
else if !hasInfix "lanzabooteSrc" pkgText then
  throw "lzbt-systemd.nix must take lanzabooteSrc so Wire-2 can pass the flake input"
else if !hasInfix "env.TEST_SYSTEMD = systemd" pkgText then
  throw "lzbt-systemd.nix must use overlay systemd as TEST_SYSTEMD"
else if !hasInfix "systemd-bootx64.efi" pkgText then
  throw "lzbt-systemd.nix must keep systemd-bootx64.efi on the overlay systemd package"
else if !hasInfix "linuxx64.efi.stub" overlayText then
  throw "overlays.nix must put linuxx64.efi.stub on lzbt-systemd TEST_SYSTEMD"
else if !hasInfix "addonx64.efi.stub" overlayText then
  throw "overlays.nix must put addonx64.efi.stub on lzbt-systemd TEST_SYSTEMD"
else if !hasInfix "systemdOverlaidWithUkiStub" overlayText then
  throw "overlays.nix must pass systemdOverlaidWithUkiStub to lzbt-systemd"
else if hasInfix "fromRustupToolchainFile" pkgText then
  throw "lzbt-systemd.nix must not use rust-overlay fromRustupToolchainFile"
else if hasInfix "rust-bin." pkgText then
  throw "lzbt-systemd.nix must not use rust-overlay rust-bin"
else if hasInfix "1.98.1" pkgText then
  throw "lzbt-systemd.nix must not pin rustc 1.98.1"
else if hasInfix "fetchurl" pkgText then
  throw "lzbt-systemd.nix must not fetch the systemd-boot EFI NAR pin"
else if hasInfix "runCommand" pkgText then
  throw "lzbt-systemd.nix must not runCommand a replacement systemd-boot EFI"
else if !hasInfix "rustc = pkgsRust.rustc" craneText then
  throw "nix/crane-rust.nix must set rustc = pkgsRust.rustc (1.101.0 wrapRustcWith)"
else if hasInfix "fromRustupToolchainFile" craneText then
  throw "nix/crane-rust.nix must not use rust-overlay fromRustupToolchainFile"
else if !hasInfix "official-dist-cargo-1.101.0.nix" toolchainText then
  throw "nix/rust-toolchain.nix must use official-dist cargo 1.101.0"
else if !hasInfix "rustc = pkgs.rustc" toolchainText then
  throw "nix/rust-toolchain.nix must take rustc from pkgs (pkgsRust wrapRustcWith 1.101.0)"
else if hasInfix "1.98.1" toolchainText then
  throw "nix/rust-toolchain.nix must not pin rustc 1.98.1"
else
  "lzbt-systemd-rustc-1.101.0-ok"
