# Surmount-controlled Stalwart Mail and Collaboration Server package.
#
# Why not pkgs.stalwart / pkgs.stalwart-mail from the host nixpkgs channel?
#   Host channel is nixos-26.05; stock packages still lag Surmount's pin and
#   stock modules still assume older config (TOML / rename path). Early scaffold
#   on nixos-25.05 briefly saw channel 0.11.8; that was channel lag, not a
#   product pin. Greenfield Surmount pins the engine here.
#
# Why not only pkgs.stalwart / stalwart_0_16 from unstable?
#   Unstable lagged at 0.16.14 when checked, and services.stalwart still targets
#   the 0.15 TOML world. We own the binary pin and a Surmount module for 0.16
#   config.json (see modules/stalwart-service.nix).
#
# Packaging mode: pinned upstream *release binary* FODs (default).
#   Cargo source builds (rustPlatform) are preferred when cargo vendor works,
#   but the live store at /var/lib/stalwart-mail was created before 1.0.
#   Stalwart 1.x refuses that store. This pin stays the newest 0.16.x
#   release binary (0.16.27) until the operator accepts a store
#   migration. Do not bump to 1.x and do not rewrite the store.
#
# Bump procedure:
#   1. Set version = "X.Y.Z" to match GitHub tag vX.Y.Z on stalwartlabs/stalwart.
#   2. Prefetch each arch:
#        nix store prefetch-file \
#          https://github.com/stalwartlabs/stalwart/releases/download/vX.Y.Z/stalwart-x86_64-unknown-linux-gnu.tar.gz
#        nix store prefetch-file \
#          https://github.com/stalwartlabs/stalwart/releases/download/vX.Y.Z/stalwart-aarch64-unknown-linux-gnu.tar.gz
#   3. Paste hashes into sources below.
#   4. Bump webui / spam-filter FODs if upstream release notes require it.
#   5. Re-read UPGRADING notes in the tag for config surface changes.

{
  lib,
  stdenv,
  fetchurl,
  patchelf,
  makeWrapper,
  openssl,
  zlib,
  callPackage,
}:

let
  # Checked 2026-11-30: GitHub tag v0.16.27 (released 2026-10-18).
  # Newest 0.16.x; no v0.16.28 tag. Latest 1.x is v1.2.2.
  # v1.0.0 notes: existing v0.16.x deployments cannot be upgraded in place.
  # v0.16.27 says an upgrade from 0.16.x replaces the binary. Added and
  # Changed are empty, so the settings schema does not change.
  # UPGRADING/v0_16.md is the 0.15-and-below migration, which this pin
  # already passed. Do not bump to 1.x.
  version = "0.16.27";

  # Release asset hashes (gnu libc). musl variants exist upstream if needed.
  sources = {
    x86_64-linux = fetchurl {
      url = "https://github.com/stalwartlabs/stalwart/releases/download/v${version}/stalwart-x86_64-unknown-linux-gnu.tar.gz";
      hash = "sha256-PUVIBT5xMM3GKIE04orsxQBPIlScxSodvaDKSP8LMBo=";
    };
    aarch64-linux = fetchurl {
      url = "https://github.com/stalwartlabs/stalwart/releases/download/v${version}/stalwart-aarch64-unknown-linux-gnu.tar.gz";
      hash = "sha256-IVMByESeO/jv1MOc1VfcZdw37Fvtq0fxXCLvJGMRANc=";
    };
  };

  src =
    sources.${stdenv.hostPlatform.system}
      or (throw "stalwart-mail ${version}: no prebuilt binary for ${stdenv.hostPlatform.system}");
in
stdenv.mkDerivation (finalAttrs: {
  pname = "stalwart-mail";
  inherit version src;

  nativeBuildInputs = [
    patchelf
    makeWrapper
  ];

  buildInputs = [
    openssl
    zlib
    stdenv.cc.cc.lib
  ];

  # Tarball contains a single binary named "stalwart".
  sourceRoot = ".";
  unpackPhase = ''
    runHook preUnpack
    tar -xzf $src
    runHook postUnpack
  '';

  dontBuild = true;

  installPhase = ''
    runHook preInstall
    mkdir -p $out/bin $out/etc/stalwart
    install -Dm755 stalwart $out/bin/stalwart
    # Compatibility symlink for older docs / habits.
    ln -s stalwart $out/bin/stalwart-mail
    runHook postInstall
  '';

  # patchelf is the binary. autoPatchelfHook pulls python3, which this
  # mail host eval refuses.
  postFixup = ''
    patchelf \
      --set-interpreter "$(< $NIX_CC/nix-support/dynamic-linker)" \
      --set-rpath "${
        lib.makeLibraryPath [
          openssl
          zlib
          stdenv.cc.cc.lib
        ]
      }" \
      "$out/bin/stalwart"
  '';

  passthru = {
    # FOD companions (file:// pins for hermetic hosts).
    webui = callPackage ./stalwart-webui.nix { };
    spam-filter = callPackage ./stalwart-spam-filter.nix { };
    # Alias used by older nixpkgs modules / docs.
    webadmin = callPackage ./stalwart-webui.nix { };
    # How this derivation was produced (join / ops introspection).
    packagingMode = "release-binary-fod";
    updateScript = null;
  };

  meta = {
    description = "Secure, modern, all-in-one mail and collaboration server (Surmount pin, release binary)";
    homepage = "https://github.com/stalwartlabs/stalwart";
    changelog = "https://github.com/stalwartlabs/stalwart/blob/v${version}/CHANGELOG.md";
    license = lib.licenses.agpl3Only;
    mainProgram = "stalwart";
    platforms = lib.attrNames sources;
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
  };
})
