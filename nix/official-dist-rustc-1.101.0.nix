# Official dist rustc 1.101.0 plus rust-std. Not pkgs.rustc and not a rustc source rebuild.
# Manifest: https://static.rust-lang.org/dist/channel-rust-1.101.0.toml
# Manifest date 2026-12-24, accessed: 2026-12-25.
# [pkg.rustc] version = "1.101.0 (4fe83d837 2026-12-22)"
# git_commit_hash = 4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25
# ELF identity: rustc/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25
# [pkg.rustc.target.x86_64-unknown-linux-gnu]
# xz_url = https://static.rust-lang.org/dist/2026-12-24/rustc-1.101.0-x86_64-unknown-linux-gnu.tar.xz
# xz_hash (sha256 hex) = e4b015cbd2cc8abd44ab79e97f813e9f6053069ef1cb3093829d2f25e1a6baed
# Nix fetchurl SRI of that hex (dest `nix hash convert --hash-algo sha256 --to sri`):
# sha256-5LAVy9LMir1Eq3npf4E+n2BTBp7xyzCTgp0vJeGmuu0=
# [pkg.rust-std.target.x86_64-unknown-linux-gnu]
# xz_url = https://static.rust-lang.org/dist/2026-12-24/rust-std-1.101.0-x86_64-unknown-linux-gnu.tar.xz
# xz_hash (sha256 hex) = 6114df92459b012144a6cdefd7779549344a115cb145d55541a51cba7719b3b4
# Nix fetchurl SRI of that hex: sha256-YRTfkkWbASFEps3v13eVSTRKEVyxRdVVQaUcuncZs7Q=
#
# wrapRustcWith wraps this derivation (name rustc-wrapper-1.101.0).
# nixpkgs has no rustc-wrapper attr; wrapRustcWith stays the function.
# Do not copy rustlib/etc python pretty printers.
# patchelf is the binary. A python ELF hook is refused.
{
  lib,
  stdenvNoCC,
  stdenv,
  fetchurl,
  patchelf,
  zlib,
  llvmPackages,
}:

let
  rustcSrc =
    if stdenvNoCC.hostPlatform.system != "x86_64-linux" then
      throw "official dist rustc 1.101.0: x86_64-unknown-linux-gnu tarball only (got ${stdenvNoCC.hostPlatform.system})"
    else
      fetchurl {
        url = "https://static.rust-lang.org/dist/2026-12-24/rustc-1.101.0-x86_64-unknown-linux-gnu.tar.xz";
        hash = "sha256-5LAVy9LMir1Eq3npf4E+n2BTBp7xyzCTgp0vJeGmuu0=";
      };
  rustStdSrc =
    if stdenvNoCC.hostPlatform.system != "x86_64-linux" then
      throw "official dist rust-std 1.101.0: x86_64-unknown-linux-gnu tarball only (got ${stdenvNoCC.hostPlatform.system})"
    else
      fetchurl {
        url = "https://static.rust-lang.org/dist/2026-12-24/rust-std-1.101.0-x86_64-unknown-linux-gnu.tar.xz";
        hash = "sha256-YRTfkkWbASFEps3v13eVSTRKEVyxRdVVQaUcuncZs7Q=";
      };
in
stdenvNoCC.mkDerivation {
  pname = "rustc";
  version = "1.101.0";

  src = rustcSrc;
  inherit rustStdSrc;

  nativeBuildInputs = [ patchelf ];

  dontConfigure = true;
  dontBuild = true;
  dontStrip = true;
  dontPatchELF = true;

  unpackPhase = ''
    runHook preUnpack
    mkdir -p rustc-src rust-std-src
    tar -xf "$src" -C rustc-src
    tar -xf "$rustStdSrc" -C rust-std-src
    runHook postUnpack
  '';

  installPhase = ''
    runHook preInstall
    mkdir -p "$out"
    cp -a rustc-src/rustc-1.101.0-x86_64-unknown-linux-gnu/rustc/. "$out/"
    mkdir -p "$out/lib/rustlib"
    cp -a rust-std-src/rust-std-1.101.0-x86_64-unknown-linux-gnu/rust-std-x86_64-unknown-linux-gnu/lib/rustlib/. "$out/lib/rustlib/"
    rm -rf "$out/lib/rustlib/etc"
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
    chmod -R u+w "$out"
    list="$TMPDIR/official-dist-rustc-elf-list"
    : > "$list"
    # Walk $out/bin, $out/lib, $out/libexec. Covers rustlib gcc-ld (ld.lld,
    # ld64.lld, lld-link, wasm-ld), rust-lld, rust-objcopy, wasm-component-ld,
    # and libexec rust-analyzer-proc-macro-srv. Skip non-ELF including
    # libLLVM-23-rust-1.101.0-stable.so (43-byte text, not \177ELF).
    for dir in "$out/bin" "$out/lib" "$out/libexec"; do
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
      if patchelf --print-interpreter "$f" >/dev/null 2>&1; then
        patchelf --set-interpreter "${stdenv.cc.bintools.dynamicLinker}" \
          --set-rpath "$rpath" "$f"
      elif patchelf --print-needed "$f" >/dev/null 2>&1; then
        patchelf --set-rpath "$rpath" "$f"
      fi
    done < "$list"
    while IFS= read -r f; do
      [ -n "$f" ] || continue
      hdr=$(od -An -tx1 -N4 "$f" | tr -d ' \n')
      if [ "$hdr" != "7f454c46" ]; then
        continue
      fi
      if interp=$(patchelf --print-interpreter "$f" 2>/dev/null); then
        case "$interp" in
          /lib64/ld-linux-x86-64.so.2)
            echo "official dist rustc 1.101.0: $f still has FHS interpreter $interp" >&2
            exit 1
            ;;
          /nix/store/*) ;;
          *)
            echo "official dist rustc 1.101.0: $f interpreter is outside the Nix store: $interp" >&2
            exit 1
            ;;
        esac
      fi
    done < "$list"
    if [ ! -f "$out/bin/rustc" ]; then
      echo "official dist rustc 1.101.0: $out/bin/rustc missing after ELF interpreter scan" >&2
      exit 1
    fi
    mv "$out/bin/rustc" "$out/bin/rustc.bin"
    if [ ! -f "$out/bin/rustc.bin" ]; then
      echo "official dist rustc 1.101.0: $out/bin/rustc.bin missing after mv" >&2
      exit 1
    fi
    {
      echo '#!/bin/sh'
      echo "rustc_bin='$out/bin/rustc.bin'"
      echo 'triple=x86_64-unknown-linux-gnu'
      echo 'saw_target='
      echo 'for arg in "$@"; do'
      echo '  case "$arg" in'
      echo '    --target=*)'
      echo '      triple=''${arg#--target=}'
      echo '      saw_target='
      echo '      ;;'
      echo '    --target)'
      echo '      saw_target=1'
      echo '      ;;'
      echo '    *)'
      echo '      if [ "$saw_target" = 1 ]; then'
      echo '        triple=$arg'
      echo '        saw_target='
      echo '      fi'
      echo '      ;;'
      echo '  esac'
      echo 'done'
      echo 'if [ "$triple" = x86_64-unknown-linux-gnu ]; then'
      echo '  exec "$rustc_bin" "$@" -C linker-features=-lld'
      echo 'else'
      echo '  exec "$rustc_bin" "$@"'
      echo 'fi'
    } > "$out/bin/rustc"
    chmod +x "$out/bin/rustc"
  '';

  passthru = {
    inherit rustStdSrc;
    llvm = llvmPackages.llvm;
    inherit llvmPackages;
    targetPlatforms = lib.platforms.unix;
    targetPlatformsWithHostTools = lib.platforms.unix;
    badTargetPlatforms = [ ];
  };

  meta = {
    description = "Official dist rustc 1.101.0 (not pkgs.rustc, not a source rebuild)";
    homepage = "https://static.rust-lang.org/dist/channel-rust-1.101.0.toml";
    mainProgram = "rustc";
    platforms = [ "x86_64-linux" ];
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
  };
}
