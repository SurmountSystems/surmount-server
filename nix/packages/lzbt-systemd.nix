# Crane source-build of lanzaboote rust/tool crate lzbt-systemd.
# Caller craneLib is crane.mkLib of nix/crane-rust.nix (official dist
# rustc 1.101.0 wrapRustcWith) plus overrideToolchain from
# nix/rust-toolchain.nix. Do not use the lanzaboote flake rust-overlay
# toolchain.
#
# The installer still reads systemd-bootx64.efi from the overlay systemd
# package. Keep the existing EFI NAR pin there. Do not copy it here.
# lzbt install --systemd ${systemd} uses
# ${systemd}/lib/systemd/boot/efi/systemd-bootx64.efi.
#
# Call as: pkgs.callPackage ./lzbt-systemd.nix {
#   inherit craneLib pkgsRust;
#   lanzabooteSrc = lanzaboote;
#   inherit stub;
# }
# Wire-2 assigns boot.lanzaboote.package to this derivation.

{
  lib,
  pkgs,
  pkgsRust ? pkgs,
  craneLib,
  lanzabooteSrc,
  makeBinaryWrapper,
  binutils-unwrapped,
  sbsigntool,
  systemd,
  stub,
}:
let
  rustToolchain = import ../rust-toolchain.nix { pkgs = pkgsRust; };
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
    nativeBuildInputs = [ makeBinaryWrapper ];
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
      inherit rustToolchain;
    };
    meta = {
      description = "Lanzaboote lzbt-systemd installer (crane, rustc 1.101.0)";
      mainProgram = "lzbt";
      license = lib.licenses.mit;
    };
  }
)
