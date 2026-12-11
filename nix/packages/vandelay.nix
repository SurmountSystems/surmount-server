# Vandelay: official Stalwart 0.16+ JMAP importer-exporter.
#
# stalwart-cli 1.0.x has no import/export of Maildir. MailPlus import uses
# this binary (Maildir++ -> SQLite archive -> JMAP export). See
# https://github.com/stalwartlabs/vandelay (accessed: 2026-08-13) and
# docs/MIGRATION.md.
#
# Packaging mode: pinned upstream release binary FODs (same pattern as
# stalwart-cli). Bump: set version, prefetch each arch tar.gz, paste hashes.
# Checked 2026-12-10: latest 1.x release is v1.1.0 (published
# 2026-11-16T07:53:27Z). https://github.com/stalwartlabs/vandelay/releases/tag/v1.1.0
# Asset names and tarball directory names are unchanged.
# v2.0.2 is the newest release (2026-12-10), but 2.0 refuses archives
# written by 1.x ("import into a new archive"). Operator 2026-12-10: the
# 2.x move is planned as a separate migration after the current deploy.
# Not done now: it needs new archives from the Maildir trees and a dry run
# of the export.

{
  lib,
  stdenv,
  fetchurl,
  patchelf,
  openssl,
  zlib,
}:

let
  version = "1.1.0";

  sources = {
    x86_64-linux = {
      url = "https://github.com/stalwartlabs/vandelay/releases/download/v${version}/vandelay-x86_64-unknown-linux-gnu.tar.gz";
      hash = "sha256-4ae9Zn0RFCxwcSMgmcdJ5/2E9G+lDYsqcfDeD+W3l0Y=";
      dir = "vandelay-x86_64-unknown-linux-gnu";
    };
    aarch64-linux = {
      url = "https://github.com/stalwartlabs/vandelay/releases/download/v${version}/vandelay-aarch64-unknown-linux-gnu.tar.gz";
      hash = "sha256-ddjKKGfOF6iohnDyGSMjCvLqUdFfBbz3EzEUyH9XWj0=";
      dir = "vandelay-aarch64-unknown-linux-gnu";
    };
  };

  spec =
    sources.${stdenv.hostPlatform.system}
      or (throw "vandelay ${version}: no prebuilt binary for ${stdenv.hostPlatform.system}");
in
stdenv.mkDerivation {
  pname = "vandelay";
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
    install -Dm755 vandelay $out/bin/vandelay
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
      "$out/bin/vandelay"
  '';

  meta = {
    description = "JMAP importer-exporter (Maildir++ / IMAP / JMAP)";
    homepage = "https://github.com/stalwartlabs/vandelay";
    changelog = "https://github.com/stalwartlabs/vandelay/blob/v${version}/CHANGELOG.md";
    license = lib.licenses.mit;
    mainProgram = "vandelay";
    platforms = lib.attrNames sources;
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
  };
}
