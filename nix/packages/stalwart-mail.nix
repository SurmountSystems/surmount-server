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
#   rustc 1.101.0 wrapRustcWith is the overlay rustPlatform fill
#   (overlays.nix rustPlatformMail). This file does not call wrapRustcWith
#   and does not set a custom bash rustc wrapper. Do not set NIX_LDFLAGS
#   to force libjemalloc.so (--no-as-needed): pkgs.jemalloc has DF_STATIC_TLS,
#   and linking libjemalloc.so into proc-macro .so files causes rustc dlopen
#   to fail with E0463 (can't find crate for rustversion, multiversion_no_op,
#   and all other proc-macros). JEMALLOC_OVERRIDE alone lets tikv-jemalloc-sys
#   emit cargo:rustc-link-search and cargo:rustc-link-lib=dylib=jemalloc for
#   target crates without polluting proc-macros. Standard cargoBuildHook and
#   cargoCheckHook run natively without postPatch proc-macro rewrites.
#   Source src/cargo hashes from dest l3-t6-prefetch.md (tag v1.3.2).
#   A later dest nix-build may fail on missing native deps, not on a
#   missing source path.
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
      # Dest overlay rust-jemalloc-sys nm: _rjem_mallocx only. Dest overlay
      # pkgs.jemalloc nm: mallocx, sdallocx, rallocx. Prefer
      # rust-jemalloc-sys-unprefixed when callPackage fills it, else
      # dest overlay jemalloc. Dummy leftover JEMALLOC_OVERRIDE plus
      # prefixed rust-jemalloc-sys in buildInputs was the mallocx miss.
      # Keep JEMALLOC_OVERRIDE on the unprefixed .so so cargo-setup-hook
      # does not dummy and tikv-jemalloc-sys/build.rs emits
      # cargo:rustc-link-search + cargo:rustc-link-lib=dylib=jemalloc.
      # Do not set NIX_LDFLAGS to force libjemalloc.so: pkgs.jemalloc has
      # DF_STATIC_TLS, which breaks rustc dlopen of every proc-macro .so
      # (E0463 on rustversion, multiversion_no_op, etc.). Do not take
      # prefixed rust-jemalloc-sys as a callPackage arg. Do not set
      # doCheck=false.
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

      # rustc 1.101.0 wrapRustcWith is the overlay rustPlatform fill
      # (overlays.nix rustPlatformMail). This file does not call wrapRustcWith.
      # Use cargo, not auditable-cargo. Do not set a custom bash rustc
      # wrapper. Keep CARGO_BUILD_JOBS = "40". Do not set doCheck=false.
      auditable = false;

      nativeBuildInputs = [
        pkg-config
      ]
      ++ lib.optionals (cmake != null) [ cmake ]
      ++ lib.optionals (rustPlatform ? bindgenHook) [ rustPlatform.bindgenHook ]
      ++ lib.optionals (sourceLibclang != null) [ sourceLibclang ]
      ++ lib.optionals (sourceLlvm != null) [ sourceLlvm ]
      ++ lib.optionals (sourceClang != null) [ sourceClang ];

      # Dest cargo-setup-hook sets AWS_LC_SYS_USE_SYSTEM=1,
      # ZSTD_SYS_USE_PKG_CONFIG=1, and a dummy JEMALLOC_OVERRIDE unless
      # dontCargoUseSystemLibs. Dest nix-build unique remaining was zstd-sys
      # 2.2.0+zstd.1.6.0 with no libzstd.pc (PKG_CONFIG_PATH had aws-lc,
      # openssl, zlib, jemalloc). Optional zstd skipped that input.
      # Source-build always takes pkg-config and zstd so libzstd.pc is on
      # PKG_CONFIG_PATH. Binary FOD is unchanged. cargo-setup-hook keeps
      # JEMALLOC_OVERRIDE when already set.
      # After zstd, dest unique remaining was aws-lc-sys v0.48.0
      # Include directory not found at $out/include. AWS_LC_SYS_SYSTEM_DIR
      # is one prefix (from_prefix: $dir/include plus $dir/lib) and is a
      # hard error. nixpkgs aws-lc splits: $out has libcrypto-awslc,
      # $dev has include/aws-lc/openssl/base.h. OPENSSL_INCLUDE_DIR plus
      # OPENSSL_LIB_DIR is the aws-lc-sys equivalent that finds both.
      # Do not set AWS_LC_SYS_SYSTEM_DIR. Do not set doCheck=false.
      # After aws-lc, dest unique remaining was librocksdb-sys bindgen
      # Unable to find libclang (LIBCLANG_PATH unset, invalid: []).
      # bindgenHook plus libclang, llvm, clang, and
      # LIBCLANG_PATH=${lib.getLib libclang}/lib.
      # Do not set doCheck=false.
      # After libclang, dest unique remaining was linker undefined
      # mallocx / sdallocx while compiling stalwart (bin stalwart).
      # Dummy leftover JEMALLOC_OVERRIDE plus prefixed rust-jemalloc-sys
      # in buildInputs linked _rjem_mallocx while Stalwart calls
      # unprefixed mallocx. Wire unprefixed sourceJemalloc and
      # JEMALLOC_OVERRIDE so tikv-jemalloc-sys emits -L and -ljemalloc
      # for target crates only. Do not set NIX_LDFLAGS to force
      # libjemalloc.so (--no-as-needed): libjemalloc.so has DF_STATIC_TLS,
      # so forcing it into DT_NEEDED of proc-macro .so files makes rustc
      # fail dlopen with E0463 (rustversion, multiversion_no_op, etc.).
      # Keep zstd, OPENSSL include/lib split, libclang. Do not set
      # doCheck=false.
      buildInputs = [
        openssl
        zlib
        zstd
        sourceJemalloc
      ]
      ++ lib.optionals (aws-lc != null) [ aws-lc ];

      # Re-export after dest jemalloc / cargo-setup-hook setup hooks.
      preConfigure = ''
        export JEMALLOC_OVERRIDE="${sourceJemallocLib}"
        if [ ! -e "$JEMALLOC_OVERRIDE" ]; then
          echo "stalwart-mail 1.3.2 source-build: missing unprefixed jemalloc at $JEMALLOC_OVERRIDE" >&2
          exit 1
        fi
      '';

      env = {
        ZSTD_SYS_USE_PKG_CONFIG = "1";
        JEMALLOC_OVERRIDE = sourceJemallocLib;
        CARGO_BUILD_JOBS = "40";
        CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER = "${stdenv.cc}/bin/cc";
      }
      // lib.optionalAttrs (sourceLibclang != null) {
        LIBCLANG_PATH = "${lib.getLib sourceLibclang}/lib";
      }
      // lib.optionalAttrs (aws-lc != null) {
        # Headers under $dev/include/aws-lc. Libs under $out/lib. Not SYSTEM_DIR=$out.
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
