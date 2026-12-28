# Surmount-controlled Stalwart Mail and Collaboration Server package.
#
# Why not pkgs.stalwart / pkgs.stalwart-mail from the host nixpkgs channel?
#   Host channel is nixos-unstable; stock packages still lag Surmount's pin and
#   stock modules still assume older config (TOML / rename path). Early scaffold
#   on nixos-25.05 briefly saw channel 0.11.8; that was channel lag, not a
#   product pin. Greenfield Surmount pins the engine here.
#
# Why not only pkgs.stalwart / stalwart_0_16 from unstable?
#   Unstable lagged at 0.16.14 when checked, and services.stalwart still targets
#   the 0.15 TOML world. We own the binary pin and a Surmount module for 0.16
#   config.json (see modules/stalwart-service.nix).
#
# Packaging mode: pinned upstream *release binary* FODs (default 0.16.27).
#   Cargo source builds (rustPlatform.buildRustPackage) when rustPlatform is
#   passed and version is 1.3.2 (repository pin / stalwart-mail-v1). Binary
#   FOD is not the only path. Do not call 1.3.2 live. doCheck stays true.
#   Source src/cargo hashes from dest l3-t6-prefetch.md (tag v1.3.2).
#
# Two pins live in this file, chosen by the version argument:
#   0.16.27 (default)  remains in tree as packages.stalwart-mail.
#                      The live store was created before 1.0. Do not
#                      point this binary at that store after cutover.
#   1.3.2              repository pin for packages.stalwart-mail-v1
#                      (the cutover-target package). The live mail server
#                      stays on 1.2.4 until a separately approved mail-vps
#                      upgrade. Do not call 1.3.2 live. cutover stays true.
#                      Do not delete, replace, or reimport the live
#                      Stalwart data directory.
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
  fetchFromGitHub ? null,
  patchelf,
  openssl,
  zlib,
  callPackage,
  rustPlatform ? null,
  pkg-config ? null,
  aws-lc ? null,
  rust-jemalloc-sys-unprefixed ? null,
  jemalloc ? null,
  cmake ? null,
  zstd ? null,
  libclang ? null,
  llvm ? null,
  clang ? null,
  llvmPackages ? null,
  # Which pin to build. See pins below.
  version ? "0.16.27",
}:

let
  # Release asset hashes (gnu libc). musl variants exist upstream if needed.
  # v0.16.27 hashes checked 2026-12-12 against GitHub releases.
  #   v0.16.27 (published 2026-10-18) is the newest 0.16.x. Added and Changed
  #     are empty, so the settings schema did not change from 0.16.26.
  # v1.3.2 hashes from dest nix store prefetch-file on 2026-12-23.
  #   1.3.2 is the repository pin for stalwart-mail-v1. The live mail
  #   server stays on 1.2.4 until a separately approved mail-vps upgrade.
  #   Do not call 1.3.2 live. Upstream withdrew v1.2.4 (GitHub 404).
  # v1.0.0 notes: an existing v0.16.x deployment cannot be upgraded in place;
  # stalwart-migrate (nix/packages/stalwart-migrate.nix) copies the store.
  pins = {
    "0.16.27" = {
      x86_64-linux = "sha256-PUVIBT5xMM3GKIE04orsxQBPIlScxSodvaDKSP8LMBo=";
      aarch64-linux = "sha256-IVMByESeO/jv1MOc1VfcZdw37Fvtq0fxXCLvJGMRANc=";
    };
    "1.3.2" = {
      x86_64-linux = "sha256-k/Z9qgT0Rts+0HdUnhFvCqjNJeI/yNJmFvz83FxWqkU=";
      aarch64-linux = "sha256-tdW0TBKAkyWVyhTQHOcRTf9MbFpRxS/Eh+96Y8v5Fvk=";
    };
  };

  hashes = pins.${version} or (throw "stalwart-mail: no pin for version ${version}");

  # Dest prefetch (l3-t6-prefetch.md): tag v1.3.2 / fetchCargoVendor.
  # Do not set doCheck = false.
  sourceSrcHash = "sha256-I0pgDsywRipQsQflgDFnrd2cufIjnz9xFzsXekc9Hw4=";
  sourceCargoHash = "sha256-oB0a2PwZ/IAqTpufvgXq+LwufT9enZt/QcYQ3OvcZs8=";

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

  binaryFod = stdenv.mkDerivation (finalAttrs: {
    pname = "stalwart-mail";
    inherit version src;

    nativeBuildInputs = [
      patchelf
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
  });

  sourceBuild =
    let
      sourceLibclang =
        if libclang != null then
          libclang
        else if llvmPackages != null then
          llvmPackages.libclang
        else
          null;
      sourceLlvm =
        if llvm != null then
          llvm
        else if llvmPackages != null then
          llvmPackages.llvm
        else
          null;
      sourceClang =
        if clang != null then
          clang
        else if llvmPackages != null then
          llvmPackages.clang
        else
          null;
      # Stalwart links unprefixed jemalloc symbols (mallocx/sdallocx/rallocx).
      # Prefer rust-jemalloc-sys-unprefixed when passed, else pkgs.jemalloc.
      sourceJemalloc =
        if rust-jemalloc-sys-unprefixed != null then
          rust-jemalloc-sys-unprefixed
        else if jemalloc == null then
          throw "stalwart-mail 1.3.2 source-build needs unprefixed jemalloc (mallocx/sdallocx)"
        else
          jemalloc;
      sourceJemallocLib = "${lib.getLib sourceJemalloc}/lib/libjemalloc${stdenv.hostPlatform.extensions.sharedLibrary}";
    in
    rustPlatform.buildRustPackage {
      pname = "stalwart-mail";
      inherit version;

      src = fetchFromGitHub {
        owner = "stalwartlabs";
        repo = "stalwart";
        rev = "v${version}";
        hash = sourceSrcHash;
      };

      cargoHash = sourceCargoHash;

      doCheck = true;

      # Disable cargo-auditable wrapper: under Cargo 1.101.0 + --target,
      # auditable-cargo interferes with proc-macro (--extern rustversion)
      # resolution on build scripts and dependencies. Plain cargo 1.101.0
      # with rustc-wrapper-1.101.0 resolves proc-macro deps cleanly.
      auditable = false;

      nativeBuildInputs = [
        pkg-config
      ]
      ++ lib.optionals (cmake != null) [ cmake ]
      ++ lib.optionals (rustPlatform ? bindgenHook) [ rustPlatform.bindgenHook ]
      ++ lib.optionals (sourceLibclang != null) [ sourceLibclang ]
      ++ lib.optionals (sourceLlvm != null) [ sourceLlvm ]
      ++ lib.optionals (sourceClang != null) [ sourceClang ];

      buildInputs = [
        openssl
        zlib
        zstd
        sourceJemalloc
      ]
      ++ lib.optionals (aws-lc != null) [ aws-lc ];

      # Re-export after cargo-setup-hook so tikv-jemalloc-sys uses our unprefixed jemalloc.
      preConfigure = ''
        export JEMALLOC_OVERRIDE="${sourceJemallocLib}"
        if [ ! -e "$JEMALLOC_OVERRIDE" ]; then
          echo "stalwart-mail 1.3.2 source-build: missing unprefixed jemalloc at $JEMALLOC_OVERRIDE" >&2
          exit 1
        fi
      '';

      postInstall = ''
        mkdir -p "$out/etc/stalwart"
        if [ -x "$out/bin/stalwart" ] && [ ! -e "$out/bin/stalwart-mail" ]; then
          ln -s stalwart "$out/bin/stalwart-mail"
        fi
      '';

      env = {
        ZSTD_SYS_USE_PKG_CONFIG = "1";
        JEMALLOC_OVERRIDE = sourceJemallocLib;
        # Do NOT put libjemalloc.so in NIX_LDFLAGS: libjemalloc.so has
        # ELF DF_STATIC_TLS, so linking it into host proc-macro .so files
        # (like librustversion-*.so) breaks rustc dlopen with E0463.
        # JEMALLOC_OVERRIDE passes unprefixed jemalloc only to tikv-jemalloc-sys.
        CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER = "${stdenv.cc}/bin/cc";
      }
      // lib.optionalAttrs (sourceLibclang != null) {
        LIBCLANG_PATH = "${lib.getLib sourceLibclang}/lib";
      }
      // lib.optionalAttrs (aws-lc != null) {
        # nixpkgs aws-lc splits headers ($dev/include/aws-lc) and libs ($out/lib).
        OPENSSL_INCLUDE_DIR = "${lib.getDev aws-lc}/include/aws-lc";
        OPENSSL_LIB_DIR = "${lib.getLib aws-lc}/lib";
      };

      passthru = {
        inherit version;
        packagingMode = "source";
        webui = callPackage ./stalwart-webui.nix { };
        spam-filter = callPackage ./stalwart-spam-filter.nix { };
        webadmin = callPackage ./stalwart-webui.nix { };
        updateScript = null;
      };

      meta = {
        description = "Secure, modern, all-in-one mail and collaboration server (Surmount pin, source build)";
        homepage = "https://github.com/stalwartlabs/stalwart";
        changelog = "https://github.com/stalwartlabs/stalwart/blob/v${version}/CHANGELOG.md";
        license = lib.licenses.agpl3Only;
        mainProgram = "stalwart";
        platforms = [
          "x86_64-linux"
          "aarch64-linux"
        ];
        sourceProvenance = [ lib.sourceTypes.fromSource ];
      };
    };
in
if rustPlatform != null && version == "1.3.2" then sourceBuild else binaryFod
