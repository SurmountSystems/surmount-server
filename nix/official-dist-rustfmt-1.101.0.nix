# Official dist rustfmt 1.101.0. Not pkgs.rustfmt and not a rustc source rebuild.
# Manifest: https://static.rust-lang.org/dist/channel-rust-1.101.0.toml
# Manifest date 2026-12-24, accessed: 2026-12-25.
# [pkg.rustfmt-preview.target.x86_64-unknown-linux-gnu]
# xz_url = https://static.rust-lang.org/dist/2026-12-24/rustfmt-1.101.0-x86_64-unknown-linux-gnu.tar.xz
# xz_hash (sha256 hex) = e7e9e6336f64abfb6931ebf86fe53f0f5a335d9f839b7e0f8e0a50ad2ea98e05
# Nix fetchurl SRI of that hex (dest `nix hash convert --hash-algo sha256 --to sri`):
# sha256-5+nmM29kq/tpMev4b+U/D1ozXZ+Dm34PjgpQrS6pjgU=
#
# rustfmt NEEDED librustc_driver from the rustc 1.101.0 dist, not the rustfmt tarball.
# git_commit_hash = 4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25
# Expected driver prefix librustc_driver-4fe83d837d4fb63f.so. Install copies
# librustc_driver-*.so and libLLVM.so* by glob. Dest client 0 did not list the tarball.
# [pkg.rustc.target.x86_64-unknown-linux-gnu]
# xz_url = https://static.rust-lang.org/dist/2026-12-24/rustc-1.101.0-x86_64-unknown-linux-gnu.tar.xz
# xz_hash (sha256 hex) = e4b015cbd2cc8abd44ab79e97f813e9f6053069ef1cb3093829d2f25e1a6baed
# Nix fetchurl SRI of that hex: sha256-5LAVy9LMir1Eq3npf4E+n2BTBp7xyzCTgp0vJeGmuu0=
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
      throw "official dist rustfmt 1.101.0: x86_64-unknown-linux-gnu tarball only (got ${stdenvNoCC.hostPlatform.system})"
    else
      fetchurl {
        url = "https://static.rust-lang.org/dist/2026-12-24/rustc-1.101.0-x86_64-unknown-linux-gnu.tar.xz";
        hash = "sha256-5LAVy9LMir1Eq3npf4E+n2BTBp7xyzCTgp0vJeGmuu0=";
      };
in
stdenvNoCC.mkDerivation {
  pname = "rustfmt";
  version = "1.101.0";

  src =
    if stdenvNoCC.hostPlatform.system != "x86_64-linux" then
      throw "official dist rustfmt 1.101.0: x86_64-unknown-linux-gnu tarball only (got ${stdenvNoCC.hostPlatform.system})"
    else
      fetchurl {
        url = "https://static.rust-lang.org/dist/2026-12-24/rustfmt-1.101.0-x86_64-unknown-linux-gnu.tar.xz";
        hash = "sha256-5+nmM29kq/tpMev4b+U/D1ozXZ+Dm34PjgpQrS6pjgU=";
      };

  inherit rustcLibSrc;

  nativeBuildInputs = [ patchelf ];

  sourceRoot = "rustfmt-1.101.0-x86_64-unknown-linux-gnu";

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
    tar -xJf "$rustcLibSrc" -C "$rustcTmp"
    cp -a "$rustcTmp"/rustc-1.101.0-x86_64-unknown-linux-gnu/rustc/lib/librustc_driver-*.so $out/lib/
    cp -a "$rustcTmp"/rustc-1.101.0-x86_64-unknown-linux-gnu/rustc/lib/libLLVM.so* $out/lib/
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
    for so in "$out"/lib/librustc_driver-*.so "$out"/lib/libLLVM.so*; do
      if [ -e "$so" ]; then
        patchelf --set-rpath "$rpath" "$so"
      fi
    done
    list="$TMPDIR/official-dist-rustfmt-elf-list"
    : > "$list"
    for dir in "$out/bin" "$out/lib"; do
      if [ -d "$dir" ]; then
        find "$dir" -type f >> "$list"
      fi
    done
    while IFS= read -r f; do
      [ -n "$f" ] || continue
      hdr=$(od -An -tx1 -N4 "$f" | tr -d ' \n')
      if [ "$hdr" != "7f454c46" ]; then
        continue
      fi
      if interp=$(patchelf --print-interpreter "$f" 2>/dev/null); then
        case "$interp" in
          /lib64/ld-linux-x86-64.so.2)
            echo "official dist rustfmt 1.101.0: $f still has FHS interpreter $interp" >&2
            exit 1
            ;;
          /nix/store/*) ;;
          *)
            echo "official dist rustfmt 1.101.0: $f interpreter is outside the Nix store: $interp" >&2
            exit 1
            ;;
        esac
      fi
    done < "$list"
  '';

  passthru = {
    inherit asNightly;
  };

  meta = {
    description = "Official dist rustfmt 1.101.0 (not pkgs.rustfmt, not a source rebuild)";
    homepage = "https://static.rust-lang.org/dist/channel-rust-1.101.0.toml";
    mainProgram = "rustfmt";
    platforms = [ "x86_64-linux" ];
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
  };
}
