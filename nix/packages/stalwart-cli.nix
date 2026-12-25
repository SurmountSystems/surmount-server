# Stalwart CLI (schema-driven JMAP admin). Separate upstream repo from the server.
# Needed for `stalwart-cli apply` / directory / day-to-day admin on 0.16+.
# Maildir import is Vandelay, not this CLI (1.0.x has no import subcommand).
#
# Packaging mode: pinned upstream release binary FODs. Source builds need a
# newer rustc than older host channels' defaults (unsigned_is_multiple_of, etc.).
#
# Bump: set version, prefetch each arch tar.xz, paste hashes.

{
  lib,
  stdenv,
  fetchurl,
  patchelf,
  openssl,
  zlib,
}:

let
  # Checked 2026-11-30: GitHub releases/latest is v2.0.1
  # (published 2026-11-29T19:12Z, not a prerelease).
  # Directory names inside the gnu tarballs are unchanged.
  version = "2.0.1";

  sources = {
    x86_64-linux = {
      url = "https://github.com/stalwartlabs/cli/releases/download/v${version}/stalwart-cli-x86_64-unknown-linux-gnu.tar.xz";
      hash = "sha256-4qTqru7doiMz+5ccw/mKQXQ6oZRvv+/S8jxON/zMgd4=";
      dir = "stalwart-cli-x86_64-unknown-linux-gnu";
    };
    aarch64-linux = {
      url = "https://github.com/stalwartlabs/cli/releases/download/v${version}/stalwart-cli-aarch64-unknown-linux-gnu.tar.xz";
      hash = "sha256-LWLHdS1qDt5tZNWzAs1+JFuVy2qU88kxJfeRlS3QoqM=";
      dir = "stalwart-cli-aarch64-unknown-linux-gnu";
    };
  };

  spec =
    sources.${stdenv.hostPlatform.system}
      or (throw "stalwart-cli ${version}: no prebuilt binary for ${stdenv.hostPlatform.system}");
in
stdenv.mkDerivation {
  pname = "stalwart-cli";
  inherit version;

  src = fetchurl {
    inherit (spec) url hash;
  };

  nativeBuildInputs = [ patchelf ];
  buildInputs = [
    openssl
    zlib
    stdenv.cc.cc.lib
  ];

  sourceRoot = spec.dir;

  dontBuild = true;
  dontPatchELF = true;

  installPhase = ''
    runHook preInstall
    mkdir -p $out/bin
    install -Dm755 stalwart-cli $out/bin/stalwart-cli
    runHook postInstall
  '';

  postFixup = ''
    patchelf \
      --set-interpreter "${stdenv.cc.bintools.dynamicLinker}" \
      --set-rpath "${
        lib.makeLibraryPath [
          openssl
          zlib
          stdenv.cc.cc.lib
        ]
      }" \
      "$out/bin/stalwart-cli"
  '';

  meta = {
    description = "Stalwart command-line interface (JMAP management)";
    homepage = "https://github.com/stalwartlabs/cli";
    changelog = "https://github.com/stalwartlabs/cli/blob/v${version}/CHANGELOG.md";
    license = lib.licenses.agpl3Only;
    mainProgram = "stalwart-cli";
    platforms = lib.attrNames sources;
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
  };
}
