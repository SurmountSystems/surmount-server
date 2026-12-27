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
      # Dest unique remaining after NIX_LDFLAGS = "-Wl,--no-as-needed ..."
      # was ld.bfd unrecognized option '-Wl'. rustc already links with
      # gcc-wrapper cc. cc-wrapper prefixes -Wl, so a -Wl, word becomes
      # -Wl,-Wl,. Keep NIX_LDFLAGS as bare --no-as-needed plus the
      # unprefixed .so (overlays.nix systemd NIX_LDFLAGS). Keep
      # JEMALLOC_OVERRIDE on the unprefixed .so so cargo-setup-hook
      # does not dummy. Do not take prefixed rust-jemalloc-sys as a
      # callPackage arg. Do not set doCheck=false.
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

      # Dest unique remaining after NIX_LDFLAGS without -Wl was rustc
      # error[E0463] can't find crate for rustversion in encoding_rs-0.8.44
      # build.rs (also constant_time_eq build.rs, dest arc-swap, dest
      # castaway). rustversion 1.0.23 is a proc-macro. Dest vendor
      # encoding_rs already has [build-dependencies.rustversion]. Dest
      # drv that printed E0463 still had auditable-cargo as RUSTC_WRAPPER
      # plus cargo --target, which left those units without --extern
      # rustversion. Use cargo, not auditable-cargo. Dest rustc wrap
      # stays wrap 1.101.0 (4fe83d837). Dest rustc wrap extraAfter is
      # NIX_RUSTFLAGS. Do not put --extern rustversion on NIX_RUSTFLAGS.
      # Dest rustc wrap rustc-rustversion-wrap prepends
      # --extern rustversion= the proc-macro .so when cargo omitted it.
      # Dest unique remaining after that wrap was cargo
      # could not execute process /build/rustc-rustversion-wrap/rustc -vV
      # (never executed) No such file or directory. The wrap file was
      # written with #!/bin/bash. Nix sandbox has no /bin/bash. Dest
      # rustc wrap 1.101.0 shebang is store bash (stdenv.shell). Write
      # the dest wrap with that shebang and exec dest rustc wrap.
      # Dest unique remaining after wrap -vV succeeded was rustc
      # error[E0463] can't find crate for rustversion in
      # encoding_rs-0.8.44/build.rs (also constant_time_eq, dest
      # castaway). cargoBuildHook runs env cargo build --target and
      # does not reset RUSTC. Wrap as RUSTC did not apply --extern to
      # dest encoding_rs. Keep dest rustc wrap as RUSTC. Dest wrap is
      # RUSTC_WRAPPER: replace cargo --extern rustversion and exec dest
      # rustc wrap. Do not set doCheck=false.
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
      # unprefixed mallocx. Wire unprefixed sourceJemalloc. Dest unique
      # remaining after NIX_LDFLAGS "-Wl,--no-as-needed" was ld.bfd
      # unrecognized option '-Wl'. Keep NIX_LDFLAGS as bare
      # --no-as-needed plus the unprefixed .so so cc-wrapper does not
      # emit -Wl,-Wl,. Keep zstd, OPENSSL include/lib split, libclang.
      # After that dest unique remaining was rustc E0463 rustversion.
      # Do not set doCheck=false.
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
      # Dest rustc wrap extraAfter is NIX_RUSTFLAGS. Do not put
      # --extern rustversion on NIX_RUSTFLAGS (duplicate --extern when
      # cargo already passes it). rustversion 1.0.23 is a lock/vendor
      # dep, not a Stalwart workspace member, so cargo -p rustversion
      # can miss. Compile the vendor proc-macro with dest rustc wrap
      # when the .so is absent. rustversion src/lib.rs include! OUT_DIR
      # version.expr, so do not rustc lib.rs without cargo build.rs.
      # Dest wrap is RUSTC_WRAPPER, dest rustc wrap 1.101.0 stays RUSTC.
      # cargoBuildHook dest env cargo --target left encoding_rs
      # build.rs without a working --extern rustversion (E0463 after
      # wrap -vV). Replace cargo --extern rustversion with the host
      # proc-macro .so copy. Skip crate-name rustversion and rustc
      # -vV. Shebang is stdenv.shell. Fail-closed dest wrap dest rustc
      # wrap -vV. CARGO_BUILD_JOBS 40. Do not dest 80-core. Do not set
      # doCheck=false.
      preBuild = ''
        export JEMALLOC_OVERRIDE="${sourceJemallocLib}"
        export CARGO_BUILD_JOBS="''${CARGO_BUILD_JOBS:-40}"
        orig_rustc="''${RUSTC:-}"
        if [ -z "$orig_rustc" ]; then
          orig_rustc="$(command -v rustc || true)"
        fi
        if [ ! -x "$orig_rustc" ]; then
          echo "stalwart-mail 1.3.2 source-build: RUSTC missing: $orig_rustc PATH=$PATH" >&2
          exit 1
        fi
        cargo build --offline --profile release -j "$CARGO_BUILD_JOBS" -p rustversion || true
        rustversion_lib=""
        for f in \
          target/release/deps/librustversion-*.so \
          target/x86_64-unknown-linux-gnu/release/deps/librustversion-*.so \
          target/release/librustversion.so \
          target/x86_64-unknown-linux-gnu/release/librustversion.so
        do
          if [ -e "$f" ]; then
            rustversion_lib="$f"
            break
          fi
        done
        if [ -z "$rustversion_lib" ]; then
          rustversion_toml=""
          if [ -n "''${cargoDepsCopy:-}" ]; then
            for d in "$cargoDepsCopy"/source-registry-0/rustversion-1.0.23 "$cargoDepsCopy"/source-registry-0/rustversion-*; do
              if [ -f "$d/Cargo.toml" ] && grep -q 'name = "rustversion"' "$d/Cargo.toml"; then
                rustversion_toml="$d/Cargo.toml"
                break
              fi
            done
          fi
          if [ -n "$rustversion_toml" ]; then
            echo "stalwart-mail 1.3.2 source-build: cargo --manifest-path $rustversion_toml" >&2
            cargo build --offline --profile release -j "$CARGO_BUILD_JOBS" --manifest-path "$rustversion_toml" || true
          fi
          rustversion_lib="$(find target ''${CARGO_TARGET_DIR:+"$CARGO_TARGET_DIR"} "$NIX_BUILD_TOP" -name 'librustversion-*.so' -print 2>/dev/null | head -n 1 || true)"
        fi
        if [ -z "$rustversion_lib" ] || [ ! -e "$rustversion_lib" ]; then
          echo "stalwart-mail 1.3.2 source-build: rustversion proc-macro .so missing" >&2
          find "$NIX_BUILD_TOP" -name '*rustversion*' >&2 || true
          exit 1
        fi
        rustversion_lib="$(readlink -f "$rustversion_lib")"
        echo "stalwart-mail 1.3.2 source-build: rustversion proc-macro at $rustversion_lib" >&2
        mkdir -p "$NIX_BUILD_TOP/rustc-rustversion-wrap"
        # Dest wrap is RUSTC_WRAPPER (mail-host-rust-cpu.nix argv: $1 is dest
        # rustc wrap). cargoBuildHook keeps dest rustc wrap as RUSTC, so wrap
        # as RUSTC never reached dest encoding_rs build.rs (E0463 after wrap
        # -vV). Replace cargo --extern rustversion. Skip crate-name
        # rustversion and rustc -vV. Shebang is stdenv.shell.
        {
          echo '#!${stdenv.shell}'
          echo 'set -euo pipefail'
          printf 'rustversion_lib=%q\n' "$rustversion_lib"
          echo 'if [ "$#" -lt 1 ]; then'
          echo '  echo "stalwart-mail 1.3.2 source-build: dest wrap missing dest rustc wrap" >&2'
          echo '  exit 1'
          echo 'fi'
          echo 'real="$1"'
          echo 'shift'
          echo 'if [ -z "''${RUSTVERSION_LIB:-}" ]; then'
          echo '  RUSTVERSION_LIB="$rustversion_lib"'
          echo 'fi'
          echo 'if [ ! -e "$RUSTVERSION_LIB" ]; then'
          echo '  echo "stalwart-mail 1.3.2 source-build: dest wrap rustversion .so missing: $RUSTVERSION_LIB" >&2'
          echo '  exit 1'
          echo 'fi'
          echo 'is_query=0'
          echo 'is_self=0'
          echo 'out=()'
          echo 'while [ "$#" -gt 0 ]; do'
          echo '  arg="$1"'
          echo '  shift'
          echo '  case "$arg" in'
          echo '    --version|-V|-vV|-Vv|--help)'
          echo '      is_query=1'
          echo '      out+=("$arg")'
          echo '      continue'
          echo '      ;;'
          echo '    --print|--print=*)'
          echo '      is_query=1'
          echo '      out+=("$arg")'
          echo '      continue'
          echo '      ;;'
          echo '    --crate-name)'
          echo '      out+=("$arg")'
          echo '      if [ "$#" -gt 0 ]; then'
          echo '        name="$1"'
          echo '        shift'
          echo '        out+=("$name")'
          echo '        if [ "$name" = "rustversion" ]; then'
          echo '          is_self=1'
          echo '        fi'
          echo '      fi'
          echo '      continue'
          echo '      ;;'
          echo '    --extern)'
          echo '      if [ "$#" -gt 0 ]; then'
          echo '        val="$1"'
          echo '        shift'
          echo '        case "$val" in'
          echo '          rustversion|rustversion=*) continue ;;'
          echo '        esac'
          echo '        out+=("$arg" "$val")'
          echo '        continue'
          echo '      fi'
          echo '      out+=("$arg")'
          echo '      continue'
          echo '      ;;'
          echo '    --extern=rustversion|--extern=rustversion=*)'
          echo '      continue'
          echo '      ;;'
          echo '  esac'
          echo '  out+=("$arg")'
          echo 'done'
          echo 'run() {'
          echo '  if [ -n "''${SURMOUNT_RUSTC_WRAPPER_NEXT:-}" ]; then'
          echo '    exec "$SURMOUNT_RUSTC_WRAPPER_NEXT" "$real" "$@"'
          echo '  fi'
          echo '  exec "$real" "$@"'
          echo '}'
          echo 'if [ "$is_query" -eq 1 ] || [ "$is_self" -eq 1 ]; then'
          echo '  run "''${out[@]}"'
          echo 'fi'
          echo 'run --extern "rustversion=$RUSTVERSION_LIB" "''${out[@]}"'
        } > "$NIX_BUILD_TOP/rustc-rustversion-wrap/rustc"
        chmod +x "$NIX_BUILD_TOP/rustc-rustversion-wrap/rustc"
        if [ ! -x "$NIX_BUILD_TOP/rustc-rustversion-wrap/rustc" ]; then
          echo "stalwart-mail 1.3.2 source-build: dest wrap not executable: $NIX_BUILD_TOP/rustc-rustversion-wrap/rustc" >&2
          ls -la "$NIX_BUILD_TOP/rustc-rustversion-wrap" >&2 || true
          exit 1
        fi
        echo "stalwart-mail 1.3.2 source-build: dest wrap shebang $(head -n 1 "$NIX_BUILD_TOP/rustc-rustversion-wrap/rustc") orig_rustc=$orig_rustc RUSTC_WRAPPER=$NIX_BUILD_TOP/rustc-rustversion-wrap/rustc" >&2
        if ! "$NIX_BUILD_TOP/rustc-rustversion-wrap/rustc" "$orig_rustc" -vV >&2; then
          echo "stalwart-mail 1.3.2 source-build: dest wrap -vV failed: $NIX_BUILD_TOP/rustc-rustversion-wrap/rustc $orig_rustc" >&2
          exit 1
        fi
        wrap="$NIX_BUILD_TOP/rustc-rustversion-wrap/rustc"
        if [ -n "''${RUSTC_WRAPPER:-}" ] && [ "$RUSTC_WRAPPER" != "$wrap" ]; then
          export SURMOUNT_RUSTC_WRAPPER_NEXT="$RUSTC_WRAPPER"
        fi
        export RUSTC="$orig_rustc"
        export RUSTC_WRAPPER="$wrap"
        export RUSTVERSION_LIB="$rustversion_lib"
      '';

      env = {
        ZSTD_SYS_USE_PKG_CONFIG = "1";
        JEMALLOC_OVERRIDE = sourceJemallocLib;
        CARGO_BUILD_JOBS = "40";
        # rustc 1.101 puts -ljemalloc before -L jemalloc. Exact .so plus
        # --no-as-needed keeps mallocx/sdallocx on the link line.
        # rustc already links with gcc-wrapper cc. cc-wrapper prefixes
        # -Wl, on each NIX_LDFLAGS word that is not -L/. A -Wl, word
        # becomes -Wl,-Wl, and ld.bfd reports unrecognized option -Wl
        # (thiserror / zmij / portable-atomic build scripts). Write the
        # linker flags bare, same as overlays.nix systemd NIX_LDFLAGS.
        # Dest STALWART_EXIT=1 unique remaining was ld.bfd unrecognized
        # option -Wl from NIX_LDFLAGS = "-Wl,--no-as-needed ...".
        # Do not put -Wl on NIX_LDFLAGS. Do not put -Wl on NIX_RUSTFLAGS
        # as -C link-arg=-Wl,... (ld.bfd still sees -Wl).
        NIX_LDFLAGS = "--no-as-needed ${sourceJemallocLib}";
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
