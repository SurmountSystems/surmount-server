# Crane source-build of lanzaboote rust/tool crate lzbt-systemd.
# Caller craneLib is crane.mkLib of nix/crane-rust.nix (official dist
# rustc 1.101.0 wrapRustcWith) plus overrideToolchain from
# nix/rust-toolchain.nix. Do not use the lanzaboote flake rust-overlay
# toolchain.
#
# rustc, cargo, rustc-unwrapped, and rustc-wrapper are formals so dest
# destPkgsWrap can override them onto wrapRustcWith 1.101.0 like
# gitMinimal, and keep sbsigntool. dest wrap rustc-wrapper is a direct
# nativeBuildInput (dest wrap kfzjsv21 class). Do not mint a new rustc.
# rust-toolchain (surmount-rust) is craneLib.overrideToolchain on
# lzbt-systemd-deps; clippy nested rustc needs wrap 1.101.0 unwrapped.
# Pass pkgsRust rustc/cargo at the flake callPackage so mkPkgsBare rustc
# (1.99.1) is not auto-filled.
#
# The installer still reads systemd-bootx64.efi from the overlay systemd
# package. Keep the existing EFI NAR pin there. Do not copy it here.
# lzbt install --systemd ${systemd} uses
# ${systemd}/lib/systemd/boot/efi/systemd-bootx64.efi.
# Overlay lzbt-systemd.override must pass systemdOverlaidWithUkiStub so
# TEST_SYSTEMD has lib/systemd/boot/efi/linuxx64.efi.stub. Overlay meson
# systemd is -Dbootloader=disabled. Keep env.TEST_SYSTEMD = systemd.
#
# Call as: pkgs.callPackage ./lzbt-systemd.nix {
#   inherit craneLib pkgsRust;
#   inherit (pkgsRust) rustc cargo;
#   lanzabooteSrc = lanzaboote;
#   inherit stub;
# }
# Wire-2 assigns boot.lanzaboote.package to this derivation.

{
  lib,
  pkgs,
  pkgsRust ? pkgs,
  rustc ? pkgsRust.rustc,
  cargo ? pkgsRust.cargo,
  rustc-unwrapped ? pkgsRust.rustc-unwrapped,
  rustc-wrapper ? rustc,
  craneLib,
  lanzabooteSrc,
  makeBinaryWrapper,
  binutils-unwrapped,
  sbsigntool,
  systemd,
  stub,
}:
let
  rustToolchain = import ../rust-toolchain.nix {
    pkgs = pkgsRust // {
      inherit rustc cargo rustc-unwrapped;
    };
  };
  craneLib' = craneLib.overrideToolchain rustToolchain;

  src = lib.sourceFilesBySuffices "${lanzabooteSrc}/rust/tool" [
    ".rs"
    ".toml"
    ".lock"
    ".pem"
    ".key"
  ];

  wrapPath = lib.makeBinPath [
    binutils-unwrapped
    sbsigntool
  ];

  commonArgs = {
    inherit src;
    pname = "lzbt-systemd";
    version = "1.2.0";
    strictDeps = true;
    nativeBuildInputs = [
      makeBinaryWrapper
      rustc-wrapper
    ];
    nativeCheckInputs = [
      binutils-unwrapped
      sbsigntool
    ];
    buildInputs = [ ];
    cargoExtraArgs = "-p lzbt-systemd";
    env.TEST_SYSTEMD = systemd;
  };

  cargoArtifacts = craneLib'.buildDepsOnly commonArgs;
in
craneLib'.buildPackage (
  commonArgs
  // {
    inherit cargoArtifacts;
    cargoTestExtraArgs = "-p lzbt-systemd";
    postInstall = ''
      wrapProgram $out/bin/lzbt-systemd \
        --prefix PATH : ${wrapPath} \
        --set LANZABOOTE_STUB ${stub}/bin/lanzaboote_stub.efi
      ln -sfn lzbt-systemd $out/bin/lzbt
    '';
    passthru = {
      rustc = pkgsRust.rustc;
      inherit rustToolchain cargo;
    };
    meta = {
      description = "Lanzaboote lzbt-systemd installer (crane, rustc 1.101.0)";
      mainProgram = "lzbt";
      license = lib.licenses.mit;
    };
  }
)
