# Official dist rustfmt 1.100.1. Not pkgs.rustfmt and not a rustc source rebuild.
# Manifest: https://static.rust-lang.org/dist/channel-rust-1.100.1.toml
# Manifest date 2026-11-27, accessed: 2026-12-23.
# [pkg.rustfmt-preview.target.x86_64-unknown-linux-gnu]
# xz_url = https://static.rust-lang.org/dist/2026-11-27/rustfmt-1.100.1-x86_64-unknown-linux-gnu.tar.xz
# xz_hash (sha256 hex) = 26c96dbf9253c9be9c340233d91ca9e385095335fd8a97a2698373e188620461
# Nix fetchurl SRI of that hex: sha256-Jsltv5JTyb6cNAIz2Ryp44UJUzX9ipeiaYNz4YhiBGE=
#
# rustfmt NEEDED librustc_driver-4f6ebaf8368ebbbd.so. That .so is in the
# rustc 1.100.1 dist, not the rustfmt tarball.
# [pkg.rustc.target.x86_64-unknown-linux-gnu]
# xz_url = https://static.rust-lang.org/dist/2026-11-27/rustc-1.100.1-x86_64-unknown-linux-gnu.tar.xz
# xz_hash (sha256 hex) = e8e8f0a79da23a7526aea34f2da59e96ea8f51e4ef5e5a3831f71f41e63a495e
# Nix fetchurl SRI of that hex: sha256-6Ojwp52iOnUmrqNPLaWeluqPUeTvXlo4MfcfQeY6SV4=
# Copy only librustc_driver and libLLVM. Do not copy rustlib/etc python
# pretty printers. Do not wrap hydra cargo on cargo-fmt PATH.
#
# patchelf is the binary. A python ELF hook is refused.
# rust-bindgen-unwrapped calls rustfmt.override { asNightly = true; }.
# asNightly does not change the binary.
{
  lib,
  stdenvNoCC,
  stdenv,
  fetchurl,
  patchelf,
  zlib,
  asNightly ? false,
  ...
}:

let
  rustcLibSrc =
    if stdenvNoCC.hostPlatform.system != "x86_64-linux" then
      throw "official dist rustfmt 1.100.1: x86_64-unknown-linux-gnu tarball only (got ${stdenvNoCC.hostPlatform.system})"
    else
      fetchurl {
        url = "https://static.rust-lang.org/dist/2026-11-27/rustc-1.100.1-x86_64-unknown-linux-gnu.tar.xz";
        hash = "sha256-6Ojwp52iOnUmrqNPLaWeluqPUeTvXlo4MfcfQeY6SV4=";
      };
in
stdenvNoCC.mkDerivation {
  pname = "rustfmt";
  version = "1.100.1";

  src =
    if stdenvNoCC.hostPlatform.system != "x86_64-linux" then
      throw "official dist rustfmt 1.100.1: x86_64-unknown-linux-gnu tarball only (got ${stdenvNoCC.hostPlatform.system})"
    else
      fetchurl {
        url = "https://static.rust-lang.org/dist/2026-11-27/rustfmt-1.100.1-x86_64-unknown-linux-gnu.tar.xz";
        hash = "sha256-Jsltv5JTyb6cNAIz2Ryp44UJUzX9ipeiaYNz4YhiBGE=";
      };

  inherit rustcLibSrc;

  nativeBuildInputs = [ patchelf ];

  sourceRoot = "rustfmt-1.100.1-x86_64-unknown-linux-gnu";

  dontConfigure = true;
  dontBuild = true;
  dontStrip = true;
  dontPatchELF = true;

  installPhase = ''
    runHook preInstall
    mkdir -p $out/bin $out/lib
    install -Dm755 rustfmt-preview/bin/rustfmt $out/bin/rustfmt
    install -Dm755 rustfmt-preview/bin/cargo-fmt $out/bin/cargo-fmt
    rustcTmp=$(mktemp -d)
    tar -xJf "$rustcLibSrc" -C "$rustcTmp" \
      rustc-1.100.1-x86_64-unknown-linux-gnu/rustc/lib/librustc_driver-4f6ebaf8368ebbbd.so \
      rustc-1.100.1-x86_64-unknown-linux-gnu/rustc/lib/libLLVM.so.23.1-rust-1.100.1-stable
    cp -a "$rustcTmp/rustc-1.100.1-x86_64-unknown-linux-gnu/rustc/lib/librustc_driver-4f6ebaf8368ebbbd.so" $out/lib/
    cp -a "$rustcTmp/rustc-1.100.1-x86_64-unknown-linux-gnu/rustc/lib/libLLVM.so.23.1-rust-1.100.1-stable" $out/lib/
    runHook postInstall
  '';

  # stdenvNoCC leaves the cc env empty. Interpolate the linker at eval time
  # (stdenv.cc.bintools.dynamicLinker). Do not read nix-support/dynamic-linker from that env.
  postFixup = ''
    rpath="$out/lib:${
      lib.makeLibraryPath [
        zlib
        stdenv.cc.cc.lib
      ]
    }"
    patchelf --set-interpreter "${stdenv.cc.bintools.dynamicLinker}" \
      --set-rpath "$rpath" \
      "$out/bin/rustfmt"
    patchelf --set-interpreter "${stdenv.cc.bintools.dynamicLinker}" \
      --set-rpath "$rpath" \
      "$out/bin/cargo-fmt"
    patchelf --set-rpath "$rpath" \
      "$out/lib/librustc_driver-4f6ebaf8368ebbbd.so"
    patchelf --set-rpath "$rpath" \
      "$out/lib/libLLVM.so.23.1-rust-1.100.1-stable"
  '';

  passthru = {
    inherit asNightly;
  };

  meta = {
    description = "Official dist rustfmt 1.100.1 (not pkgs.rustfmt, not a source rebuild)";
    homepage = "https://static.rust-lang.org/dist/channel-rust-1.100.1.toml";
    mainProgram = "rustfmt";
    platforms = [ "x86_64-linux" ];
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
  };
}
