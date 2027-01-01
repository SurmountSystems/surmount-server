# Put pkgs.cmake on official dist rustc wrap PATH (wrap.name rustc-wrapper-1.101.0).
# dest-parallel/t10 dest cargo PATH includes wrap/bin (rustc 1.101.0 4fe83d837).
# bitcoinpqc 0.4.1 looks up cmake on that PATH. Do not dest cargo from this file.
# wrapProgram --prefix PATH with pkgs.cmake. Also symlink cmake into wrap/bin
# so dest `command -v cmake` under dest cargo PATH finds it.
# wrap.name stays rustc-wrapper-1.101.0. wrapRustcWith stays the function.
#
# Call:
#   pkgs.callPackage ./official-dist-rustc-1.101.0-cmake-path.nix {
#     rustc = pkgs.wrapRustcWith { inherit rustc-unwrapped; };
#   }
{
  lib,
  cmake,
  makeBinaryWrapper,
  rustc,
  stdenvNoCC,
}:
stdenvNoCC.mkDerivation {
  inherit (rustc) pname version;
  name = rustc.name;
  nativeBuildInputs = [
    cmake
    makeBinaryWrapper
  ];
  preferLocalBuild = true;
  strictDeps = true;
  dontUnpack = true;
  dontConfigure = true;
  dontBuild = true;
  installPhase = ''
    runHook preInstall
    mkdir -p "$out/bin"
    for f in ${rustc}/bin/*; do
      ln -s "$f" "$out/bin/$(basename "$f")"
    done
    rm -f "$out/bin/rustc"
    cp ${rustc}/bin/rustc "$out/bin/rustc"
    chmod u+w "$out/bin/rustc"
    wrapProgram "$out/bin/rustc" --prefix PATH : ${lib.makeBinPath [ cmake ]}
    ln -sf ${lib.getBin cmake}/bin/cmake "$out/bin/cmake"
    runHook postInstall
  '';
  passthru = rustc.passthru // {
    unwrapped = rustc.passthru.unwrapped or rustc;
  };
  meta = rustc.meta;
}
