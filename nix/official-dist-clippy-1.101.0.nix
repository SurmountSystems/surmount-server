# Official dist clippy 1.101.0. Not pkgs.clippy and not a rustc source rebuild.
# Manifest: https://static.rust-lang.org/dist/channel-rust-1.101.0.toml
# Manifest date 2026-12-24, accessed: 2026-12-25.
# [pkg.clippy-preview.target.x86_64-unknown-linux-gnu]
# xz_url = https://static.rust-lang.org/dist/2026-12-24/clippy-1.101.0-x86_64-unknown-linux-gnu.tar.xz
# xz_hash (sha256 hex) = f5c4516c2e69d95a10ee2103d723470654b9b8ab17c499827736df52299ea40f
# Nix fetchurl SRI of that hex (dest `nix hash convert --hash-algo sha256 --to sri`):
# sha256-9cRRbC5p2VoQ7iED1yNHBlS5uKsXxJmCdzbfUimepA8=
#
# clippy-driver NEEDED librustc_driver from the rustc 1.101.0 dist, not the clippy tarball.
# git_commit_hash = 4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25
# Expected driver prefix librustc_driver-4fe83d837d4fb63f.so. Install copies
# librustc_driver-*.so and libLLVM.so* by glob. Dest client 0 did not list the tarball.
# [pkg.rustc.target.x86_64-unknown-linux-gnu]
# xz_url = https://static.rust-lang.org/dist/2026-12-24/rustc-1.101.0-x86_64-unknown-linux-gnu.tar.xz
# xz_hash (sha256 hex) = e4b015cbd2cc8abd44ab79e97f813e9f6053069ef1cb3093829d2f25e1a6baed
# Nix fetchurl SRI of that hex: sha256-5LAVy9LMir1Eq3npf4E+n2BTBp7xyzCTgp0vJeGmuu0=
# Copy only librustc_driver and libLLVM. Symlink official rustc rustlib
# for std. Do not copy rustlib/etc python pretty printers. Do not wrap
# hydra cargo on cargo-clippy PATH. Do not wrap clippy-driver --sysroot.
#
# patchelf is the binary. A python ELF hook is refused.
{
  lib,
  stdenvNoCC,
  stdenv,
  fetchurl,
  patchelf,
  zlib,
  callPackage,
  ...
}:

let
  officialRustc = callPackage ./official-dist-rustc-1.101.0.nix { };
  rustcLibSrc =
    if stdenvNoCC.hostPlatform.system != "x86_64-linux" then
      throw "official dist clippy 1.101.0: x86_64-unknown-linux-gnu tarball only (got ${stdenvNoCC.hostPlatform.system})"
    else
      fetchurl {
        url = "https://static.rust-lang.org/dist/2026-12-24/rustc-1.101.0-x86_64-unknown-linux-gnu.tar.xz";
        hash = "sha256-5LAVy9LMir1Eq3npf4E+n2BTBp7xyzCTgp0vJeGmuu0=";
      };
in
stdenvNoCC.mkDerivation {
  pname = "clippy";
  version = "1.101.0";

  src =
    if stdenvNoCC.hostPlatform.system != "x86_64-linux" then
      throw "official dist clippy 1.101.0: x86_64-unknown-linux-gnu tarball only (got ${stdenvNoCC.hostPlatform.system})"
    else
      fetchurl {
        url = "https://static.rust-lang.org/dist/2026-12-24/clippy-1.101.0-x86_64-unknown-linux-gnu.tar.xz";
        hash = "sha256-9cRRbC5p2VoQ7iED1yNHBlS5uKsXxJmCdzbfUimepA8=";
      };

  inherit rustcLibSrc;

  nativeBuildInputs = [ patchelf ];

  sourceRoot = "clippy-1.101.0-x86_64-unknown-linux-gnu";

  dontConfigure = true;
  dontBuild = true;
  dontStrip = true;
  dontPatchELF = true;

  installPhase = ''
    runHook preInstall
    mkdir -p $out/bin $out/lib
    install -Dm755 clippy-preview/bin/clippy-driver $out/bin/clippy-driver
    install -Dm755 clippy-preview/bin/cargo-clippy $out/bin/cargo-clippy
    rustcTmp=$(mktemp -d)
    tar -xJf "$rustcLibSrc" -C "$rustcTmp"
    cp -a "$rustcTmp"/rustc-1.101.0-x86_64-unknown-linux-gnu/rustc/lib/librustc_driver-*.so $out/lib/
    cp -a "$rustcTmp"/rustc-1.101.0-x86_64-unknown-linux-gnu/rustc/lib/libLLVM.so* $out/lib/
    if [ ! -d "${officialRustc}/lib/rustlib" ]; then
      echo "official dist clippy 1.101.0: official rustc rustlib missing at ${officialRustc}/lib/rustlib" >&2
      exit 1
    fi
    ln -sfn ${officialRustc}/lib/rustlib "$out/lib/rustlib"
    if [ ! -d "$out/lib/rustlib" ]; then
      echo "official dist clippy 1.101.0: $out/lib/rustlib is not a directory after symlink" >&2
      exit 1
    fi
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
      "$out/bin/clippy-driver"
    patchelf --set-interpreter "${stdenv.cc.bintools.dynamicLinker}" \
      --set-rpath "$rpath" \
      "$out/bin/cargo-clippy"
    for so in "$out"/lib/librustc_driver-*.so "$out"/lib/libLLVM.so*; do
      if [ -e "$so" ]; then
        patchelf --set-rpath "$rpath" "$so"
      fi
    done
    list="$TMPDIR/official-dist-clippy-elf-list"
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
            echo "official dist clippy 1.101.0: $f still has FHS interpreter $interp" >&2
            exit 1
            ;;
          /nix/store/*) ;;
          *)
            echo "official dist clippy 1.101.0: $f interpreter is outside the Nix store: $interp" >&2
            exit 1
            ;;
        esac
      fi
    done < "$list"
  '';

  meta = {
    description = "Official dist clippy 1.101.0 (not pkgs.clippy, not a source rebuild)";
    homepage = "https://static.rust-lang.org/dist/channel-rust-1.101.0.toml";
    mainProgram = "cargo-clippy";
    platforms = [ "x86_64-linux" ];
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
  };
}
