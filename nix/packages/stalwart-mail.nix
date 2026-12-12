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
#   Cargo source builds (rustPlatform) are preferred when cargo vendor works.
#
# Two pins live in this file, chosen by the version argument:
#   0.16.27 (default)  the live engine. The store under /var/lib/stalwart-mail
#                      was created before 1.0 and Stalwart 1.x refuses it.
#                      This is what pkgs.stalwart-mail resolves to.
#   1.2.4              the migration target (flake package stalwart-mail-v1,
#                      pkgs.stalwart-mail-v1). Nothing runs it until
#                      surmount.stalwartStoreMigrate.cutover is true (see
#                      modules/stalwart-store-migrate.nix). It opens only a v1
#                      store written by stalwart-migrate, never the old store.
#
# Bump procedure:
#   1. Add a pins entry "X.Y.Z" matching GitHub tag vX.Y.Z on
#      stalwartlabs/stalwart. Change the default version only for the engine
#      that must run live.
#   2. Prefetch each arch:
#        nix store prefetch-file \
#          https://github.com/stalwartlabs/stalwart/releases/download/vX.Y.Z/stalwart-x86_64-unknown-linux-gnu.tar.gz
#        nix store prefetch-file \
#          https://github.com/stalwartlabs/stalwart/releases/download/vX.Y.Z/stalwart-aarch64-unknown-linux-gnu.tar.gz
#   3. Paste the hashes into that pins entry.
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
  # Which pin to build. See pins below.
  version ? "0.16.27",
}:

let
  # Release asset hashes (gnu libc). musl variants exist upstream if needed.
  # Checked 2026-12-12 against GitHub releases (asset digests match the
  # tarballs fetched on surmount-1 for the rehearsal):
  #   v0.16.27 (published 2026-10-18) is the newest 0.16.x. Added and Changed
  #     are empty, so the settings schema did not change from 0.16.26.
  #   v1.2.4 (published 2026-12-07T15:15:36Z) is the newest 1.x. Its upgrade
  #     notes ask for the WebUI 2.2.0 pin (nix/packages/stalwart-webui.nix) and
  #     for the new Administrator role permissions, which a first start with
  #     STALWART_UPDATE_ROLE_PERMISSIONS=true adds (see
  #     surmount.stalwartStoreMigrate.updateRolePermissions).
  # v1.0.0 notes: an existing v0.16.x deployment cannot be upgraded in place;
  # stalwart-migrate (nix/packages/stalwart-migrate.nix) copies the store.
  pins = {
    "0.16.27" = {
      x86_64-linux = "sha256-PUVIBT5xMM3GKIE04orsxQBPIlScxSodvaDKSP8LMBo=";
      aarch64-linux = "sha256-IVMByESeO/jv1MOc1VfcZdw37Fvtq0fxXCLvJGMRANc=";
    };
    "1.2.4" = {
      x86_64-linux = "sha256-ToG2Zr5X6ZlFsVHejfymnEkeD+umS4r5hIWlIKzF3H0=";
      aarch64-linux = "sha256-uxhXmb0H2MC19wuVBYcvGRa44QuAWnlHM+Ep6c+bjtQ=";
    };
  };

  hashes = pins.${version} or (throw "stalwart-mail: no pin for version ${version}");

  sources = lib.mapAttrs (
    system: hash:
    let
      arch = lib.head (lib.splitString "-" system);
    in
    fetchurl {
      url = "https://github.com/stalwartlabs/stalwart/releases/download/v${version}/stalwart-${arch}-unknown-linux-gnu.tar.gz";
      inherit hash;
    }
  ) hashes;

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
