# stalwart-migrate: upstream tool that copies a Stalwart v0.16 store into a
# new v1 store (prepare, run, verify, report, status, rollback).
# https://github.com/stalwartlabs/stalwart-migrate
#
# Heartwood 7.2 PostgreSQL import: the fork command
# `surmount-stalwart-ops pg-migrate sanitize` strips inline DKIM/TLS private
# keys from an export before import. This package is the 0.16-to-1.x copy
# tool, not that sanitizer. Do not open the live 0.16 db with the 1.x engine.
#
# Packaging mode: pinned upstream release binary FODs, same as
# nix/packages/stalwart-mail.nix. This is the standard build. The README says
# it is the right one for the official Stalwart release binaries, whether or
# not an Enterprise license is installed. The "-oss" build is only for a
# server compiled from source without the enterprise feature. Pair it with the
# engine pin: 1.1.0 writes stores for Stalwart v1.2.3 and newer
# (stalwart-mail.nix pin 1.2.4).
#
# Bump: set version, prefetch each arch tar.xz, paste hashes. Compare the
# hashes with the digest GitHub shows for each release asset.

{
  lib,
  stdenv,
  fetchurl,
  patchelf,
}:

let
  # Checked 2026-12-12: v1.1.0 published 2026-12-04T09:18:43Z, newest tag.
  # v1.0.9 (2026-11-29) made expired spam training samples with a purged
  # blob a warning instead of an error, so they do not block run --final.
  version = "1.1.0";

  sources = {
    x86_64-linux = {
      hash = "sha256-J0GN+iPik9Y/b5atse6TP+8J5jMeRvR1RappbxK49iI=";
      arch = "x86_64";
    };
    aarch64-linux = {
      hash = "sha256-E2uZ/SsMzDjr2oqI54J9WsFLpU847Ot29YRgINwLkog=";
      arch = "aarch64";
    };
  };

  spec =
    sources.${stdenv.hostPlatform.system}
      or (throw "stalwart-migrate ${version}: no prebuilt binary for ${stdenv.hostPlatform.system}");
in
stdenv.mkDerivation {
  pname = "stalwart-migrate";
  inherit version;

  src = fetchurl {
    url = "https://github.com/stalwartlabs/stalwart-migrate/releases/download/v${version}/stalwart-migrate-${spec.arch}-unknown-linux-gnu.tar.xz";
    inherit (spec) hash;
  };

  nativeBuildInputs = [ patchelf ];

  sourceRoot = "stalwart-migrate-${spec.arch}-unknown-linux-gnu";

  dontBuild = true;
  dontPatchELF = true;

  installPhase = ''
    runHook preInstall
    install -Dm755 stalwart-migrate $out/bin/stalwart-migrate
    install -Dm644 README.md $out/share/doc/stalwart-migrate/README.md
    runHook postInstall
  '';

  # Links only libm, libc, libpthread and libdl (checked with ld.so --list
  # on 1.0.8 and 1.1.0), so the interpreter is the only patch.
  postFixup = ''
    patchelf --set-interpreter "${stdenv.cc.bintools.dynamicLinker}" "$out/bin/stalwart-migrate"
  '';

  meta = {
    description = "Copy a Stalwart v0.16 store into a v1 store";
    homepage = "https://github.com/stalwartlabs/stalwart-migrate";
    changelog = "https://github.com/stalwartlabs/stalwart-migrate/blob/v${version}/CHANGELOG.md";
    license = lib.licenses.agpl3Only;
    mainProgram = "stalwart-migrate";
    platforms = lib.attrNames sources;
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
  };
}
