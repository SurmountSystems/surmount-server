# Official dist cargo 1.101.0. Not pkgs.cargo and not a rustc source rebuild.
# Manifest: https://static.rust-lang.org/dist/channel-rust-1.101.0.toml
# Manifest date 2026-12-24, accessed: 2026-12-25.
# [pkg.cargo.target.x86_64-unknown-linux-gnu]
# xz_url = https://static.rust-lang.org/dist/2026-12-24/cargo-1.101.0-x86_64-unknown-linux-gnu.tar.xz
# xz_hash (sha256 hex) = 3e345d27736d3fd84da125f6d9023c493bceaa3a8a6d5007cb3988a28fbca20e
# Nix fetchurl SRI of that hex (dest `nix hash convert --hash-algo sha256 --to sri`):
# sha256-PjRdJ3NtP9hNoSX22QI8STvOqjqKbVAHyzmIoo+8og4=
#
# patchelf is the binary. A python ELF hook is refused.
# nixpkgs cargo-auditable/package.nix does cargo.override { auditable = false }.
# Default false keeps this overlay cargo named cargo-1.101.0.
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
    version = "1.101.0";

    src =
      if stdenvNoCC.hostPlatform.system != "x86_64-linux" then
        throw "official dist cargo 1.101.0: x86_64-unknown-linux-gnu tarball only (got ${stdenvNoCC.hostPlatform.system})"
      else
        fetchurl {
          url = "https://static.rust-lang.org/dist/2026-12-24/cargo-1.101.0-x86_64-unknown-linux-gnu.tar.xz";
          hash = "sha256-PjRdJ3NtP9hNoSX22QI8STvOqjqKbVAHyzmIoo+8og4=";
        };

    nativeBuildInputs = [ patchelf ];

    sourceRoot = "cargo-1.101.0-x86_64-unknown-linux-gnu";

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
      list="$TMPDIR/official-dist-cargo-elf-list"
      : > "$list"
      if [ -d "$out/bin" ]; then
        find "$out/bin" -type f >> "$list"
      fi
      while IFS= read -r f; do
        [ -n "$f" ] || continue
        hdr=$(od -An -tx1 -N4 "$f" | tr -d ' \n')
        if [ "$hdr" != "7f454c46" ]; then
          continue
        fi
        if interp=$(patchelf --print-interpreter "$f" 2>/dev/null); then
          case "$interp" in
            /lib64/ld-linux-x86-64.so.2)
              echo "official dist cargo 1.101.0: $f still has FHS interpreter $interp" >&2
              exit 1
              ;;
            /nix/store/*) ;;
            *)
              echo "official dist cargo 1.101.0: $f interpreter is outside the Nix store: $interp" >&2
              exit 1
              ;;
          esac
        fi
      done < "$list"
    '';

    meta = {
      description = "Official dist cargo 1.101.0 (not pkgs.cargo, not a source rebuild)";
      homepage = "https://static.rust-lang.org/dist/channel-rust-1.101.0.toml";
      mainProgram = "cargo";
      platforms = [ "x86_64-linux" ];
      sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
    };
  };
in
if !auditable then
  cargo
else if cargo-auditable-cargo-wrapper == null then
  throw "official dist cargo 1.101.0: auditable=true requires cargo-auditable-cargo-wrapper"
else
  cargo-auditable-cargo-wrapper.override (
    {
      inherit cargo;
    }
    // lib.optionalAttrs (cargo-auditable != null) { inherit cargo-auditable; }
  )
