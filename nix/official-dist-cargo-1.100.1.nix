# Official dist cargo 1.100.1. Not pkgs.cargo and not a rustc source rebuild.
# Manifest: https://static.rust-lang.org/dist/channel-rust-1.100.1.toml
# Manifest date 2026-11-27, accessed: 2026-12-15.
# [pkg.cargo.target.x86_64-unknown-linux-gnu]
# xz_url = https://static.rust-lang.org/dist/2026-11-27/cargo-1.100.1-x86_64-unknown-linux-gnu.tar.xz
# xz_hash (sha256 hex) = f0a81f7ea2e3238e85fadb3b9f5bc03111ed368697a04dd350567f6ed836d638
# Nix fetchurl SRI of that hex: sha256-8KgffqLjI46F+ts7n1vAMRHtNoaXoE3TUFZ/btg21jg=
#
# patchelf is the binary. A python ELF hook is refused.
# nixpkgs cargo-auditable/package.nix does cargo.override { auditable = false }.
# Default false keeps this overlay cargo named cargo-1.100.1.
# auditable=true wraps through cargo-auditable-cargo-wrapper (same wrap
# rustPlatform.buildRustPackage puts in nativeBuildInputs).
{
  lib,
  stdenvNoCC,
  stdenv,
  fetchurl,
  patchelf,
  zlib,
  auditable ? false,
  cargo-auditable ? null,
  cargo-auditable-cargo-wrapper ? null,
  ...
}:

let
  cargo = stdenvNoCC.mkDerivation {
    pname = "cargo";
    version = "1.100.1";

    src =
      if stdenvNoCC.hostPlatform.system != "x86_64-linux" then
        throw "official dist cargo 1.100.1: x86_64-unknown-linux-gnu tarball only (got ${stdenvNoCC.hostPlatform.system})"
      else
        fetchurl {
          url = "https://static.rust-lang.org/dist/2026-11-27/cargo-1.100.1-x86_64-unknown-linux-gnu.tar.xz";
          hash = "sha256-8KgffqLjI46F+ts7n1vAMRHtNoaXoE3TUFZ/btg21jg=";
        };

    nativeBuildInputs = [ patchelf ];

    sourceRoot = "cargo-1.100.1-x86_64-unknown-linux-gnu";

    dontConfigure = true;
    dontBuild = true;
    dontStrip = true;
    dontPatchELF = true;

    installPhase = ''
      runHook preInstall
      mkdir -p $out/bin
      install -Dm755 cargo/bin/cargo $out/bin/cargo
      runHook postInstall
    '';

    # stdenvNoCC leaves the cc env empty. Interpolate the linker at eval time
    # (stdenv.cc.bintools.dynamicLinker). Do not read nix-support/dynamic-linker from that env.
    postFixup = ''
      patchelf --set-interpreter "${stdenv.cc.bintools.dynamicLinker}" \
        --set-rpath "${
          lib.makeLibraryPath [
            zlib
            stdenv.cc.cc.lib
          ]
        }" \
        "$out/bin/cargo"
    '';

    meta = {
      description = "Official dist cargo 1.100.1 (not pkgs.cargo, not a source rebuild)";
      homepage = "https://static.rust-lang.org/dist/channel-rust-1.100.1.toml";
      mainProgram = "cargo";
      platforms = [ "x86_64-linux" ];
      sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
    };
  };
in
if !auditable then
  cargo
else if cargo-auditable-cargo-wrapper == null then
  throw "official dist cargo 1.100.1: auditable=true requires cargo-auditable-cargo-wrapper"
else
  cargo-auditable-cargo-wrapper.override (
    {
      inherit cargo;
    }
    // lib.optionalAttrs (cargo-auditable != null) { inherit cargo-auditable; }
  )
