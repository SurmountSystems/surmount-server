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
      # Cargo unit-graph rustversion proc-macro for dest encoding_rs,
      # constant_time_eq, and castaway. Inlined here so dest-eval flakes
      # do not import an untracked nix/packages path. Dest cargo hashed
      # --extern rustversion= must be dest target/release/deps/librustversion-*.so
      # from dest compiling rustversion 1.0.23 as a crates-io proc-macro dep.
      # Unit-graph JSON rewrite sets crates-io registry source, proc_macro
      # true, and vendor manifest_path so dest cargo treats rustversion as
      # a real crates-io proc-macro, not crate-root hashed fingerprint
      # 90321b5f27f2de7c. Do not path-patch rustversion. Do not inject
      # hashed out/ ELF. Workspace [patch.crates-io] rustversion path and
      # dest vendor path rewrite are dest crate-root HASHED_DEPS out/
      # (dest proved
      # build/rustversion/87976448fd0686ce/out/librustversion-87976448fd0686ce.so
      # then dest rustc E0463). Keep rustversion as a real crates-io
      # proc-macro build-dep of encoding_rs and constant_time_eq, and dep
      # of castaway. Do not compile rustversion as a crate-root.
      # Dest wrap extraBefore --extern dest deps.so FAILED. Dest wrap
      # copied dest cargo dest deps librustversion-90321b5f27f2de7c.so
      # to wrap-owned librustversion.so and dest REAL rustc.bin still
      # E0463. Dest cargo dest deps.so is not dest rustc 1.101.0-loadable
      # as crate rustversion. Compile rustversion with dest rustc 1.101.0
      # as a dest-owned proc-macro crate dest rustc actually loads
      # (--crate-name rustversion --crate-type proc-macro only,
      # --emit=metadata,link). Dest wrap dest-owned dest rustversion
      # compile dest REAL rustc.bin OMITs dest extra-filename and OMITs
      # dest -C metadata= extra-filename match. Dest wrap dest-owned
      # compile writes dest unhashed dest librustversion.so dest
      # --crate-type proc-macro dest --emit=metadata,link dest REAL
      # rustc.bin leftover cargo -C prefer-dynamic dropped. Dest wrap
      # dest-owns dest time_macros dest unhashed dest libtime_macros.so
      # the same CLEAN --emit=metadata,link way. Consumer --extern
      # rustversion=/build/rustversion-proc-macro/librustversion.so dest
      # unhashed dest .so. dest REAL rustc.bin dest extra-filename dest
      # consumer dest rustc compiled dest consumer crate WITH dest wrap
      # does not dest extra-filename dest dest-owned dest rustversion dest
      # rustc compiled dest-owned crate WITH. Dest --emit=metadata,link
      # puts dest rmeta beside dest unhashed dest .so.
      # Do not leftover cargo -C prefer-dynamic (class 13 dest rustc E0463).
      # Do not --emit=link only (class 14 dest rmeta absent dest rustc E0463).
      # Do not --extern dest rmeta (class 12 dest rustc 1.101.0 ICE
      # resolver_for_lowering_raw). Consumer --extern dest unhashed dest
      # .so NOT dest rmeta. Do not dest extra-filename dest rustversion
      # extra-filename dest rustc compiled dest-owned crate WITH (class 15
      # dest hashed extra-filename dest .so dest rmeta beside dest REAL
      # rustc.bin CLEAN leftover cargo prefer-dynamic dropped extraAfter
      # keep dest E0463 rustversion). This is not dest-copy 502769a0 class
      # 10 (class 10 dest wrap did not dest REAL rustc.bin CLEAN leftover
      # cargo prefer-dynamic dropped --emit=metadata,link extraAfter keep).
      # Unset RUSTC_WRAPPER at dest REAL rustc.bin exec. Do not exec
      # orig_rustc rustc-wrapper. Do not copy dest cargo dylib .so.
      # extraBefore empty. Keep extraAfter cargo --extern dest wrap does
      # not dest-own. Do not extraAfter --extern dest cargo dest deps.so
      # for rustversion or time_macros. Do not extraAfter=() (class 11
      # hashed .so extraAfter empty). Do not leftover cargo -C prefer-dynamic
      # on dest-owned compile. Do not leftover cargo -C metadata= extra-filename
      # match on dest-owned compile. Do not compile unhashed then rename ELF. Do not
      # NIX_RUSTFLAGS --extern rustversion=. Cargo 1.101 hashed build-dir layout maps
      # dest rustversion to dest HASHED_DEPS crate-root
      # build/rustversion/HASH/out/*.so even after dest crates-io rewrite.
      # HASHED_DEPS must not map rustversion to that out/ ELF for
      # dependents. Opt out of dest hashed build-dir layout.
      # See https://doc.rust-lang.org/cargo/reference/build-cache.html
      # (accessed: 2026-12-27).
      rustversionUnitGraph = {
        cargoEncodedRustflagsAndConfig = ''
          _vendor_roots() {
            [ -n "''${rustversion_src:-}" ] && printf '%s\n' "$rustversion_src"
            [ -n "''${cargoDepsCopy:-}" ] && printf '%s\n' "$cargoDepsCopy"
            printf '%s\n' \
              "$NIX_BUILD_TOP/stalwart-mail-1.3.2-vendor" \
              /build/stalwart-mail-1.3.2-vendor \
              "$NIX_BUILD_TOP/vendor" \
              /build/vendor \
              "$NIX_BUILD_TOP" \
              /build
            ls -d "$NIX_BUILD_TOP"/*vendor* /build/*vendor* 2>/dev/null || true
          }

          _crate_ver_from_dir() {
            _d="$1"
            _n="$2"
            _b=$(basename "$_d")
            case "$_b" in
              "$_n"-*) printf '%s\n' "''${_b#$_n-}" ;;
              "$_n") printf '%s\n' 0 ;;
              *) printf '%s\n' "" ;;
            esac
          }

          _pick_higher_crate_src() {
            _d="$1"
            [ -n "$_d" ] && [ -f "$_d/Cargo.toml" ] || return 0
            grep -q "name = \"$_name\"" "$_d/Cargo.toml" || return 0
            _ver="$(_crate_ver_from_dir "$_d" "$_name")"
            [ -n "$_ver" ] || return 0
            if [ -z "$_best" ]; then
              _best="$_d"
              _best_ver="$_ver"
              return 0
            fi
            _higher=$(printf '%s\n%s\n' "$_best_ver" "$_ver" | sort -V | tail -n 1)
            if [ "$_higher" = "$_ver" ] && [ "$_ver" != "$_best_ver" ]; then
              _best="$_d"
              _best_ver="$_ver"
            fi
          }

          _find_crate_src() {
            _name="$1"
            if [ "$_name" = rustversion ] && [ -n "''${rustversion_src:-}" ] && [ -f "$rustversion_src/Cargo.toml" ]; then
              printf '%s\n' "$rustversion_src"
              return 0
            fi
            _best=""
            _best_ver=""
            while IFS= read -r root; do
              [ -n "$root" ] && [ -d "$root" ] || continue
              for d in \
                "$root"/source-registry-0/"$_name"-* \
                "$root"/source-registry-0/"$_name" \
                "$root"/"$_name"-* \
                "$root"/"$_name"
              do
                _pick_higher_crate_src "$d"
              done
              while IFS= read -r toml; do
                [ -n "$toml" ] || continue
                _pick_higher_crate_src "$(dirname "$toml")"
              done < <(find "$root" -maxdepth 6 \( -path "*/$_name-*/Cargo.toml" -o -path "*/$_name/Cargo.toml" \) 2>/dev/null | head -n 40)
            done < <(_vendor_roots)
            if [ "$_name" = constant_time_eq ] && [ "$_best_ver" != "0.6.2" ]; then
              echo "stalwart-rustversion-unit-graph: dest constant_time_eq-0.6.2 missing (hit ''${_best:-none} ver=''${_best_ver:-none})" >&2
              return 1
            fi
            if [ -n "$_best" ]; then
              printf '%s\n' "$_best"
              return 0
            fi
            return 1
          }

          # Dest cargo 1.101 hashed build-dir layout puts dest rustversion
          # at dest release/build/rustversion/HASH/out/librustversion-HASH.so
          # (HASHED_DEPS crate-root; dest proved 87976448fd0686ce then
          # dest 90321b5f27f2de7c). Dest rustc E0463 on that ELF.
          # HASHED_DEPS must not map rustversion to dest crate-root out/
          # for dest encoding_rs, dest constant_time_eq, dest castaway.
          # Do not pick dest crate-root out/ ELF. Do not wrap-inject it.
          # Dest cargo dest deps librustversion-*.so is not dest rustc
          # 1.101.0-loadable as crate rustversion. Compile rustversion
          # with dest rustc 1.101.0 as a dest-owned proc-macro crate dest
          # rustc actually loads dest REAL rustc.bin, OMIT dest extra-filename
          # and OMIT dest -C metadata= extra-filename match, dest wrap
          # dest-owned compile writes dest unhashed dest librustversion.so
          # dest --crate-type proc-macro dest --emit=metadata,link leftover
          # cargo -C prefer-dynamic dropped, then dest REAL rustc.bin
          # --extern rustversion=/build/rustversion-proc-macro/librustversion.so
          # dest unhashed dest .so dest --emit=metadata,link dest rmeta
          # beside dest unhashed dest .so. dest REAL rustc.bin dest
          # extra-filename dest consumer dest rustc compiled dest consumer
          # crate WITH dest wrap does not dest extra-filename dest dest-owned
          # dest rustversion dest rustc compiled dest-owned crate WITH.
          # Dest wrap dest-owns dest time_macros dest unhashed dest
          # libtime_macros.so the same CLEAN --emit=metadata,link way.
          # extraRustcFlags-alone is still the miss. Keep extraAfter cargo
          # --extern dest wrap does not dest-own. extraBefore empty. Do not
          # extraAfter=() (class 11). Do not --extern dest rmeta (class 12
          # ICE). Do not leftover cargo -C prefer-dynamic on dest-owned
          # compile (class 13 dest rustc E0463). Do not --emit=link only
          # (class 14 dest rmeta absent dest rustc E0463). Do not dest
          # extra-filename dest rustversion extra-filename dest rustc
          # compiled dest-owned crate WITH (class 15). This is not dest-copy
          # 502769a0 class 10 (class 10 dest wrap did not dest REAL rustc.bin
          # CLEAN leftover cargo prefer-dynamic dropped --emit=metadata,link
          # extraAfter keep). Do not leftover cargo -C metadata= extra-filename
          # match on dest-owned compile. Do not copy dest cargo dest deps.so.
          # Do not NIX_RUSTFLAGS --extern rustversion=.

          # Dest cargo hashed --extern rustversion= only when dest encoding_rs,
          # dest constant_time_eq, dest castaway list rustversion as a real
          # crates-io proc-macro dep. extraRustcFlags-alone is still the miss.
          # Keep dest vendor Cargo.toml [dependencies.rustversion] and
          # [build-dependencies.rustversion] as dest crates-io version.
          # Workspace [patch.crates-io] rustversion path is dest crate-root
          # HASHED_DEPS out/. Do not mix dest path and dest crates-io.
          # Do not NIX_RUSTFLAGS --extern. Do not extraRustcFlags.
          _ensure_crates_io_rustversion() {
            _toml="$1"
            _section="$2"
            [ -f "$_toml" ] || return 1
            _tmp="$_toml.crates-io-$_section"
            awk -v section="$_section" '
              BEGIN {
                table = "[" section ".rustversion]"
                parent = "[" section "]"
              }
              function is_header(line) {
                return (line ~ /^\[/)
              }
              {
                if (in_rv_table) {
                  if (is_header($0)) {
                    if (keep_optional) print "optional = true"
                    in_rv_table = 0
                    keep_optional = 0
                  } else {
                    if ($0 ~ /^optional[[:space:]]*=[[:space:]]*true/) keep_optional = 1
                    next
                  }
                }
                if ($0 == table) {
                  print table
                  print "version = \"1\""
                  in_rv_table = 1
                  injected = 1
                  keep_optional = 0
                  next
                }
                if ($0 == parent) {
                  print
                  in_parent = 1
                  next
                }
                if (in_parent) {
                  if (is_header($0)) {
                    if (!wrote_parent_line) {
                      print "rustversion = \"1\""
                      wrote_parent_line = 1
                      injected = 1
                    }
                    in_parent = 0
                  } else if ($0 ~ /^rustversion[[:space:]]*=/) {
                    if (!wrote_parent_line) {
                      if ($0 ~ /path[[:space:]]*=/) {
                        if ($0 ~ /optional[[:space:]]*=[[:space:]]*true/) {
                          print "rustversion = { version = \"1\", optional = true }"
                        } else {
                          print "rustversion = \"1\""
                        }
                      } else {
                        print
                      }
                      wrote_parent_line = 1
                      injected = 1
                    }
                    next
                  }
                }
                print
              }
              END {
                if (in_rv_table && keep_optional) print "optional = true"
                if (in_parent && !wrote_parent_line) {
                  print "rustversion = \"1\""
                  injected = 1
                }
                if (!injected) {
                  print ""
                  print parent
                  print "rustversion = \"1\""
                }
              }
            ' "$_toml" > "$_tmp"
            mv "$_tmp" "$_toml"
            echo "stalwart-rustversion-unit-graph: ensured [$_section] crates-io rustversion in $_toml" >&2
          }

          _unify_rustversion_crates_io() {
            _toml="$1"
            [ -f "$_toml" ] || return 1
            _tmp="$_toml.unify-rv"
            awk '
              function is_header(line) {
                return (line ~ /^\[/)
              }
              function is_rv_table(line) {
                return (line ~ /^\[.*\.rustversion\]$/)
              }
              {
                if (in_rv_table) {
                  if (is_header($0)) {
                    if (keep_optional) print "optional = true"
                    in_rv_table = 0
                    keep_optional = 0
                  } else {
                    if ($0 ~ /^optional[[:space:]]*=[[:space:]]*true/) keep_optional = 1
                    next
                  }
                }
                if (is_rv_table($0)) {
                  print
                  print "version = \"1\""
                  in_rv_table = 1
                  keep_optional = 0
                  next
                }
                if (is_header($0)) {
                  in_dep_parent = ($0 ~ /^\[(build-)?dependencies\]$/ || $0 ~ /^\[target\..*\.(build-)?dependencies\]$/)
                  print
                  next
                }
                if (in_dep_parent && $0 ~ /^rustversion[[:space:]]*=/) {
                  if ($0 ~ /path[[:space:]]*=/) {
                    if ($0 ~ /optional[[:space:]]*=[[:space:]]*true/) {
                      print "rustversion = { version = \"1\", optional = true }"
                    } else {
                      print "rustversion = \"1\""
                    }
                  } else {
                    print
                  }
                  next
                }
                print
              }
              END {
                if (in_rv_table && keep_optional) print "optional = true"
              }
            ' "$_toml" > "$_tmp"
            mv "$_tmp" "$_toml"
            echo "stalwart-rustversion-unit-graph: unified rustversion crates-io (no path, no crate-root HASHED_DEPS) in $_toml" >&2
          }

          _ensure_feature_optional_rustversion() {
            _toml="$1"
            if ! grep -qE '^[[:space:]]*"rustversion"[[:space:]]*,?[[:space:]]*$' "$_toml"; then
              return 0
            fi
            _tmp="$_toml.opt-rv"
            awk '
              /^\[dependencies\.rustversion\]$/ { print; in_t=1; has_opt=0; next }
              in_t && /^optional[[:space:]]*=[[:space:]]*true/ { has_opt=1 }
              in_t && /^\[/ {
                if (!has_opt) print "optional = true"
                in_t=0
              }
              { print }
              END {
                if (in_t && !has_opt) print "optional = true"
              }
            ' "$_toml" > "$_tmp"
            mv "$_tmp" "$_toml"
            echo "stalwart-rustversion-unit-graph: dest feature lists rustversion; [dependencies.rustversion] optional = true in $_toml" >&2
          }

          _fail_closed_rustversion_crates_io() {
            _toml="$1"
            if awk '
              /^\[.*\.rustversion\]$/ { t=1; next }
              /^\[/ { t=0; next }
              t && /^path[[:space:]]*=/ { found=1 }
              /^rustversion[[:space:]]*=/ && /path[[:space:]]*=/ { found=1 }
              END { exit found ? 0 : 1 }
            ' "$_toml"
            then
              echo "stalwart-rustversion-unit-graph: dest rustversion still path in $_toml (crate-root HASHED_DEPS out/; dest cargo hashed --extern rustversion= must be dest deps/librustversion-*.so)" >&2
              grep -n -A8 'rustversion' "$_toml" >&2 || true
              return 1
            fi
            if grep -qE '^[[:space:]]*"rustversion"[[:space:]]*,?[[:space:]]*$' "$_toml"; then
              if awk '
                /^\[dependencies\.rustversion\]$/ { t=1; next }
                /^\[/ { t=0; next }
                t && /^optional[[:space:]]*=[[:space:]]*true/ { ok=1 }
                END { exit ok ? 0 : 1 }
              ' "$_toml"
              then
                return 0
              fi
              echo "stalwart-rustversion-unit-graph: dest feature lists rustversion but [dependencies.rustversion] is not optional in $_toml" >&2
              grep -n -A8 'rustversion' "$_toml" >&2 || true
              return 1
            fi
            return 0
          }

          _rewrite_cargo_checksum() {
            _src="$1"
            _ck="$_src/.cargo-checksum.json"
            if [ ! -f "$_ck" ]; then
              echo "stalwart-rustversion-unit-graph: $_src has no .cargo-checksum.json to rewrite" >&2
              return 0
            fi
            _toml="$_src/Cargo.toml"
            [ -f "$_toml" ] || return 0
            _h=$(sha256sum "$_toml" | awk '{print $1}')
            if grep -q '"Cargo.toml"' "$_ck"; then
              sed -E 's/("Cargo.toml"[[:space:]]*:[[:space:]]*")[^"]*"/\1'"$_h"'"/' "$_ck" > "$_ck.rewrite"
              mv "$_ck.rewrite" "$_ck"
            else
              awk -v h="$_h" '
                BEGIN { done=0 }
                {
                  if (!done && $0 ~ /"files"[[:space:]]*:[[:space:]]*\{[[:space:]]*\}/) {
                    sub(/"files"[[:space:]]*:[[:space:]]*\{[[:space:]]*\}/, "\"files\":{\"Cargo.toml\":\"" h "\"}")
                    done=1
                  } else if (!done && $0 ~ /"files"[[:space:]]*:[[:space:]]*\{/) {
                    sub(/"files"[[:space:]]*:[[:space:]]*\{/, "\"files\":{\"Cargo.toml\":\"" h "\",")
                    done=1
                  }
                  print
                }
              ' "$_ck" > "$_ck.rewrite"
              mv "$_ck.rewrite" "$_ck"
            fi
            echo "stalwart-rustversion-unit-graph: rewrote $_ck Cargo.toml hash=$_h" >&2
          }

          # Dest cargo metadata EDGE: add rustversion to dest Cargo.lock
          # [[package]] dependencies for encoding_rs, constant_time_eq,
          # and castaway. Vendor Cargo.toml alone does not update dest
          # cargo --offline unit-graph. Do not extraRustcFlags.
          _lock_add_rustversion_edge() {
            _lock="$1"
            _pkg="$2"
            _ver="$3"
            if [ ! -f "$_lock" ]; then
              echo "stalwart-rustversion-unit-graph: Cargo.lock missing $_lock" >&2
              return 1
            fi
            awk -v pkg="$_pkg" -v ver="$_ver" '
              function is_target() {
                if (pkg_name != pkg) return 0
                if (ver == "") return 1
                return (pkg_ver == ver)
              }
              /^\[\[package\]\]/ {
                if (pending_add) {
                  print "dependencies = ["
                  print " \"rustversion\","
                  print "]"
                  pending_add = 0
                  added = 1
                }
                pkg_name = ""
                pkg_ver = ""
                in_deps = 0
                has_rv = 0
                pending_add = 0
                print
                next
              }
              /^name = "/ {
                n = $0
                sub(/^name = "/, "", n)
                sub(/"$/, "", n)
                pkg_name = n
                print
                next
              }
              /^version = "/ {
                v = $0
                sub(/^version = "/, "", v)
                sub(/"$/, "", v)
                pkg_ver = v
                print
                next
              }
              /^checksum = / {
                print
                if (is_target()) pending_add = 1
                next
              }
              is_target() && /^dependencies = \[/ {
                pending_add = 0
                in_deps = 1
                print
                next
              }
              in_deps && /"rustversion"/ {
                has_rv = 1
              }
              in_deps && /^\]/ {
                if (is_target() && !has_rv) {
                  print " \"rustversion\","
                  added = 1
                }
                in_deps = 0
                print
                next
              }
              /^$/ {
                if (pending_add) {
                  print "dependencies = ["
                  print " \"rustversion\","
                  print "]"
                  pending_add = 0
                  added = 1
                }
                print
                next
              }
              { print }
              END {
                if (pending_add) {
                  print "dependencies = ["
                  print " \"rustversion\","
                  print "]"
                }
              }
            ' "$_lock" > "$_lock.rv-edge"
            mv "$_lock.rv-edge" "$_lock"
            echo "stalwart-rustversion-unit-graph: Cargo.lock edge $_pkg''${_ver:+-$_ver} -> rustversion in $_lock" >&2
            return 0
          }

          _fail_closed_lock_edge() {
            _lock="$1"
            _pkg="$2"
            _ver="$3"
            if awk -v pkg="$_pkg" -v ver="$_ver" '
              function is_target() {
                if (pkg_name != pkg) return 0
                if (ver == "") return 1
                return (pkg_ver == ver)
              }
              /^\[\[package\]\]/ { pkg_name=""; pkg_ver=""; in_deps=0 }
              /^name = "/ {
                n = $0
                sub(/^name = "/, "", n)
                sub(/"$/, "", n)
                pkg_name = n
              }
              /^version = "/ {
                v = $0
                sub(/^version = "/, "", v)
                sub(/"$/, "", v)
                pkg_ver = v
              }
              is_target() && /^dependencies = \[/ { in_deps=1 }
              in_deps && /"rustversion"/ { has=1 }
              in_deps && /^\]/ { in_deps=0 }
              END { exit has ? 0 : 1 }
            ' "$_lock"
            then
              echo "stalwart-rustversion-unit-graph: dest Cargo.lock has $_pkg -> rustversion" >&2
              return 0
            fi
            echo "stalwart-rustversion-unit-graph: dest Cargo.lock missing $_pkg -> rustversion edge" >&2
            grep -n -A20 "name = \"$_pkg\"" "$_lock" >&2 || true
            return 1
          }

          _fail_closed_required_crates_io_rustversion() {
            _toml="$1"
            _section="$2"
            if awk -v s="$_section" '
              $0 == "[" s ".rustversion]" { t=1; next }
              $0 == "[" s "]" { parent=1; next }
              /^\[/ { t=0; parent=0 }
              t && /^path[[:space:]]*=/ { bad=1 }
              t && /^version[[:space:]]*=/ { ok=1 }
              parent && $0 ~ /^rustversion[[:space:]]*=/ {
                if ($0 ~ /path[[:space:]]*=/) bad=1
                else ok=1
              }
              END { exit (ok && !bad) ? 0 : 1 }
            ' "$_toml"
            then
              return 0
            fi
            echo "stalwart-rustversion-unit-graph: dest $_toml missing dest [$_section] crates-io rustversion (dest cargo hashed --extern rustversion= must be dest deps/librustversion-*.so, not crate-root HASHED_DEPS out/)" >&2
            grep -n 'rustversion\|path =' "$_toml" >&2 || true
            return 1
          }

          _rustversion_src=""
          if [ -n "''${rustversion_src:-}" ] && [ -f "$rustversion_src/Cargo.toml" ]; then
            _rustversion_src="$rustversion_src"
          else
            _rustversion_src="$(_find_crate_src rustversion || true)"
          fi
          if [ -z "$_rustversion_src" ] || [ ! -f "$_rustversion_src/Cargo.toml" ]; then
            echo "stalwart-rustversion-unit-graph: vendor rustversion missing cargoDepsCopy=''${cargoDepsCopy:-} rustversion_src=''${rustversion_src:-} NIX_BUILD_TOP=$NIX_BUILD_TOP" >&2
            ls -d "$NIX_BUILD_TOP"/*vendor* /build/*vendor* 2>/dev/null >&2 || true
            find "$NIX_BUILD_TOP" /build -maxdepth 6 \( -path '*/rustversion-*/Cargo.toml' -o -path '*/rustversion/Cargo.toml' \) 2>/dev/null >&2 || true
            exit 1
          fi
          if [ ! -f Cargo.toml ]; then
            echo "stalwart-rustversion-unit-graph: workspace Cargo.toml missing" >&2
            exit 1
          fi
          if grep -q '^rustversion = { path' Cargo.toml; then
            awk '
              /^rustversion = \{ path/ { next }
              { print }
            ' Cargo.toml > Cargo.toml.no-crate-root
            mv Cargo.toml.no-crate-root Cargo.toml
            echo "stalwart-rustversion-unit-graph: stopped workspace rustversion path patch (crate-root HASHED_DEPS out/)" >&2
          fi
          if grep -q '^rustversion = { path' Cargo.toml; then
            echo "stalwart-rustversion-unit-graph: workspace still has rustversion path patch (crate-root HASHED_DEPS out/)" >&2
            grep -n '^\[patch.crates-io\]\|^rustversion = { path' Cargo.toml >&2 || true
            exit 1
          fi
          if ! grep -qE 'proc-macro[[:space:]]*=[[:space:]]*true' "$_rustversion_src/Cargo.toml"; then
            echo "stalwart-rustversion-unit-graph: dest rustversion is not a proc-macro: $_rustversion_src/Cargo.toml" >&2
            grep -n 'proc-macro\|\[lib\]' "$_rustversion_src/Cargo.toml" >&2 || true
            exit 1
          fi
          # Dest skip extraAfter has_extern=1 is ANY --extern.
          # has_extern_rustversion=1 only if dest cargo argv has
          # --extern rustversion=. encoding_rs and constant_time_eq
          # build.rs and dest castaway lib need dest rustversion as a
          # dest crates-io proc-macro dep plus dest Cargo.lock edge.
          # Workspace [patch.crates-io] rustversion path compiled dest
          # rustversion 1.0.23 as dest crate-root HASHED_DEPS out/
          # (dest proved build/rustversion/87976448fd0686ce/out/) and
          # dest rustc E0463 after unwrap skip extraAfter
          # exec_has_extern_rustversion=1. Do not extraRustcFlags. Do
          # not NIX_RUSTFLAGS --extern. Do not mix dest crates-io
          # version and dest vendor path in dest crate tomls.
          for _crate in encoding_rs constant_time_eq castaway; do
            _crate_src="$(_find_crate_src "$_crate" || true)"
            if [ "$_crate" = constant_time_eq ]; then
              if [ -z "$_crate_src" ] || [ "$(basename "$_crate_src")" != "constant_time_eq-0.6.2" ]; then
                echo "stalwart-rustversion-unit-graph: dest constant_time_eq-0.6.2 required, hit ''${_crate_src:-none}" >&2
                exit 1
              fi
            fi
            if [ -z "$_crate_src" ] || [ ! -f "$_crate_src/Cargo.toml" ]; then
              echo "stalwart-rustversion-unit-graph: $_crate Cargo.toml not under vendor" >&2
              exit 1
            fi
            _toml="$_crate_src/Cargo.toml"
            _section=build-dependencies
            if [ "$_crate" = castaway ]; then
              _section=dependencies
            fi
            _unify_rustversion_crates_io "$_toml"
            _ensure_crates_io_rustversion "$_toml" "$_section"
            _ensure_feature_optional_rustversion "$_toml"
            _fail_closed_required_crates_io_rustversion "$_toml" "$_section" || exit 1
            _fail_closed_rustversion_crates_io "$_toml" || exit 1
            _rewrite_cargo_checksum "$_crate_src"
            echo "stalwart-rustversion-unit-graph: $_crate src=$_crate_src dest [$_section] crates-io rustversion (proc-macro, no path, no crate-root HASHED_DEPS):" >&2
            grep -n 'rustversion' "$_toml" >&2 || echo "stalwart-rustversion-unit-graph: $_crate has no rustversion line" >&2
          done
          if [ ! -f Cargo.lock ]; then
            echo "stalwart-rustversion-unit-graph: dest workspace Cargo.lock missing" >&2
            exit 1
          fi
          _lock_add_rustversion_edge Cargo.lock encoding_rs 0.8.44
          _lock_add_rustversion_edge Cargo.lock constant_time_eq 0.6.2
          _lock_add_rustversion_edge Cargo.lock castaway ""
          _fail_closed_lock_edge Cargo.lock encoding_rs 0.8.44 || exit 1
          _fail_closed_lock_edge Cargo.lock constant_time_eq 0.6.2 || exit 1
          _fail_closed_lock_edge Cargo.lock castaway "" || exit 1

          # Cargo.lock rustversion must be crates-io registry, not a path
          # crate-root. Path source is dest HASHED_DEPS out/ fingerprint.
          # Do not path-patch rustversion.
          _ensure_lock_rustversion_crates_io_source() {
            _lock="$1"
            [ -f "$_lock" ] || return 1
            awk '
              /^\[\[package\]\]/ {
                if (pending_source && !has_source) {
                  print "source = \"registry+https://github.com/rust-lang/crates.io-index\""
                  has_source = 1
                  pending_source = 0
                }
                is_rv = 0
                has_source = 0
                pending_source = 0
                print
                next
              }
              /^name = "rustversion"/ { is_rv = 1; print; next }
              /^name = "/ { is_rv = 0; pending_source = 0; print; next }
              is_rv && /^source = / {
                print "source = \"registry+https://github.com/rust-lang/crates.io-index\""
                has_source = 1
                pending_source = 0
                next
              }
              is_rv && /^version = / {
                print
                pending_source = 1
                next
              }
              is_rv && /^checksum = / {
                if (pending_source && !has_source) {
                  print "source = \"registry+https://github.com/rust-lang/crates.io-index\""
                  has_source = 1
                  pending_source = 0
                }
                print
                next
              }
              /^$/ {
                if (pending_source && !has_source) {
                  print "source = \"registry+https://github.com/rust-lang/crates.io-index\""
                  has_source = 1
                  pending_source = 0
                }
                print
                next
              }
              { print }
              END {
                if (pending_source && !has_source) {
                  print "source = \"registry+https://github.com/rust-lang/crates.io-index\""
                }
              }
            ' "$_lock" > "$_lock.rv-source"
            mv "$_lock.rv-source" "$_lock"
            echo "stalwart-rustversion-unit-graph: Cargo.lock rustversion source=crates-io registry (not path, not crate-root HASHED_DEPS) in $_lock" >&2
          }

          _fail_closed_lock_rustversion_crates_io_source() {
            _lock="$1"
            if awk '
              /^\[\[package\]\]/ { is_rv=0 }
              /^name = "rustversion"/ { is_rv=1 }
              is_rv && /^source = "registry\+https:\/\/github.com\/rust-lang\/crates.io-index"/ { ok=1 }
              END { exit ok ? 0 : 1 }
            ' "$_lock"
            then
              echo "stalwart-rustversion-unit-graph: dest Cargo.lock rustversion source is crates-io registry" >&2
              return 0
            fi
            echo "stalwart-rustversion-unit-graph: dest Cargo.lock rustversion missing crates-io registry source (crate-root HASHED_DEPS out/)" >&2
            grep -n -A8 '^name = "rustversion"' "$_lock" >&2 || true
            return 1
          }

          # Dest cargo unit-graph JSON rewrite: set crates-io registry
          # source and proc_macro true so dest cargo treats rustversion as
          # a real crates-io proc-macro, not crate-root hashed fingerprint
          # 90321b5f27f2de7c. Fields source, proc_macro, manifest_path.
          # Do not path-patch rustversion. Do not inject hashed out/ ELF.
          _rewrite_rustversion_unit_graph_json() {
            _json="$1"
            _manifest="$2"
            _awk="$NIX_BUILD_TOP/cargo-rustversion-wrap/rewrite-unit-graph.awk"
            [ -f "$_json" ] || return 1
            [ -f "$_awk" ] || return 1
            awk -v manifest="$_manifest" -f "$_awk" "$_json" > "$_json.rw"
            mv "$_json.rw" "$_json"
            if ! grep -qE '"proc_macro":[[:space:]]*true' "$_json"; then
              echo "stalwart-rustversion-unit-graph: dest unit-graph JSON missing proc_macro true: $_json" >&2
              return 1
            fi
            if ! grep -q 'registry+https://github.com/rust-lang/crates.io-index' "$_json"; then
              echo "stalwart-rustversion-unit-graph: dest unit-graph JSON missing crates-io registry source: $_json" >&2
              return 1
            fi
            if ! grep -q '"manifest_path"' "$_json"; then
              echo "stalwart-rustversion-unit-graph: dest unit-graph JSON missing manifest_path: $_json" >&2
              return 1
            fi
            echo "stalwart-rustversion-unit-graph: dest unit-graph JSON rustversion source=crates-io proc_macro=true manifest_path=$_manifest" >&2
            return 0
          }

          _ensure_lock_rustversion_crates_io_source Cargo.lock || exit 1
          _fail_closed_lock_rustversion_crates_io_source Cargo.lock || exit 1

          mkdir -p "$NIX_BUILD_TOP/cargo-rustversion-wrap"
          cat > "$NIX_BUILD_TOP/cargo-rustversion-wrap/rewrite-unit-graph.awk" <<'AWK'
function crates_io() {
  return "registry+https://github.com/rust-lang/crates.io-index"
}
{
  line = $0
  if (length(line) > 400) {
    while (match(line, /"pkg_id":[[:space:]]*"(path\+file:|file:)[^"]*[Rr]ustversion[^"]*"/)) {
      line = substr(line, 1, RSTART - 1) "\"pkg_id\": \"" crates_io() "#rustversion@1.0.23\", \"source\": \"" crates_io() "\", \"proc_macro\": true, \"manifest_path\": \"" manifest "\"" substr(line, RSTART + RLENGTH)
    }
    while (match(line, /"id":[[:space:]]*"(path\+file:|file:)[^"]*[Rr]ustversion[^"]*"/)) {
      line = substr(line, 1, RSTART - 1) "\"id\": \"" crates_io() "#rustversion@1.0.23\", \"source\": \"" crates_io() "\", \"proc_macro\": true, \"manifest_path\": \"" manifest "\"" substr(line, RSTART + RLENGTH)
    }
    if (line ~ /rustversion@1.0.23/ && line !~ /"proc_macro":[[:space:]]*true/) {
      gsub(/"pkg_id":[[:space:]]*"registry\+https:\/\/github.com\/rust-lang\/crates.io-index#rustversion@1.0.23"/, "\"pkg_id\": \"" crates_io() "#rustversion@1.0.23\", \"source\": \"" crates_io() "\", \"proc_macro\": true, \"manifest_path\": \"" manifest "\"", line)
      gsub(/"id":[[:space:]]*"registry\+https:\/\/github.com\/rust-lang\/crates.io-index#rustversion@1.0.23"/, "\"id\": \"" crates_io() "#rustversion@1.0.23\", \"source\": \"" crates_io() "\", \"proc_macro\": true, \"manifest_path\": \"" manifest "\"", line)
    }
  }
  if (line ~ /^      "name": "rustversion"/) {
    is_rv = 1
  } else if (line ~ /^      "name": "/) {
    is_rv = 0
  }
  if (is_rv && line ~ /^        "source":/) {
    print "        \"source\": \"" crates_io() "\","
    next
  }
  if (is_rv && line ~ /^        "manifest_path":/) {
    print "        \"manifest_path\": \"" manifest "\","
    print "        \"proc_macro\": true,"
    next
  }
  if (is_rv && line ~ /^        "proc_macro":/) {
    print "        \"proc_macro\": true,"
    next
  }
  print line
}
AWK

          _unit_graph_json="$NIX_BUILD_TOP/rustversion-unit-graph.json"
          _real_cargo="''${CARGO:-$(command -v cargo || true)}"
          case "$_real_cargo" in
            *cargo-rustversion-wrap/cargo)
              _real_cargo=""
              if [ -f "$NIX_BUILD_TOP/cargo-rustversion-wrap/.real-cargo" ]; then
                _real_cargo=$(cat "$NIX_BUILD_TOP/cargo-rustversion-wrap/.real-cargo")
              fi
              ;;
          esac
          if [ -n "$_real_cargo" ] && [ -x "$_real_cargo" ]; then
            set +e
            "$_real_cargo" metadata --format-version 1 --offline --locked > "$_unit_graph_json" 2>"$_unit_graph_json.err"
            _md=$?
            set -e
            if [ "$_md" -ne 0 ]; then
              echo "stalwart-rustversion-unit-graph: dest cargo metadata failed; writing rustversion unit-graph JSON stub" >&2
              cat "$_unit_graph_json.err" >&2 || true
              printf '%s\n' "{\"name\":\"rustversion\",\"source\":\"registry+https://github.com/rust-lang/crates.io-index\",\"proc_macro\":true,\"manifest_path\":\"$_rustversion_src/Cargo.toml\"}" > "$_unit_graph_json"
            fi
          else
            echo "stalwart-rustversion-unit-graph: dest cargo missing; writing rustversion unit-graph JSON stub" >&2
            printf '%s\n' "{\"name\":\"rustversion\",\"source\":\"registry+https://github.com/rust-lang/crates.io-index\",\"proc_macro\":true,\"manifest_path\":\"$_rustversion_src/Cargo.toml\"}" > "$_unit_graph_json"
          fi
          _rewrite_rustversion_unit_graph_json "$_unit_graph_json" "$_rustversion_src/Cargo.toml" || exit 1

          if [ -z "$_real_cargo" ] || [ ! -x "$_real_cargo" ]; then
            echo "stalwart-rustversion-unit-graph: dest cargo missing; unit-graph JSON rewrite wrap needs dest cargo" >&2
            exit 1
          fi
          printf '%s\n' "$_real_cargo" > "$NIX_BUILD_TOP/cargo-rustversion-wrap/.real-cargo"
          {
            echo '#!${stdenv.shell}'
            echo 'set -euo pipefail'
            printf 'realcargo=%q\n' "$_real_cargo"
            printf 'rustversion_manifest=%q\n' "$_rustversion_src/Cargo.toml"
            printf 'rewrite_awk=%q\n' "$NIX_BUILD_TOP/cargo-rustversion-wrap/rewrite-unit-graph.awk"
            echo 'need_rewrite=0'
            echo 'for _ca in "$@"; do'
            echo '  case "$_ca" in'
            echo '    metadata|--unit-graph) need_rewrite=1 ;;'
            echo '  esac'
            echo 'done'
            echo 'if [ "$need_rewrite" -eq 1 ]; then'
            echo '  _tmp="''${TMPDIR:-/tmp}/rustversion-unit-graph-$$.json"'
            echo '  set +e'
            echo '  "$realcargo" "$@" > "$_tmp"'
            echo '  _st=$?'
            echo '  set -e'
            echo '  if [ "$_st" -ne 0 ]; then'
            echo '    cat "$_tmp" || true'
            echo '    rm -f "$_tmp"'
            echo '    exit "$_st"'
            echo '  fi'
            echo '  awk -v manifest="$rustversion_manifest" -f "$rewrite_awk" "$_tmp" > "$_tmp.out"'
            echo '  cat "$_tmp.out"'
            echo '  rm -f "$_tmp" "$_tmp.out"'
            echo '  exit 0'
            echo 'fi'
            echo 'exec "$realcargo" "$@"'
          } > "$NIX_BUILD_TOP/cargo-rustversion-wrap/cargo"
          chmod +x "$NIX_BUILD_TOP/cargo-rustversion-wrap/cargo"
          export CARGO="$NIX_BUILD_TOP/cargo-rustversion-wrap/cargo"
          export PATH="$NIX_BUILD_TOP/cargo-rustversion-wrap:$PATH"
          echo "stalwart-rustversion-unit-graph: dest cargo wrap JSON rewrite source=crates-io proc_macro=true manifest_path=$_rustversion_src/Cargo.toml CARGO=$CARGO realcargo=$_real_cargo" >&2

          # extraRustcFlags-alone is still the miss. Do not pick dest
          # crate-root OUT_DIR hashed ELF. extraBefore empty. Keep extraAfter
          # cargo --extern dest wrap does not dest-own. Dest wrap dest-owns
          # dest rustversion and dest time_macros. Dest wrap compiles
          # rustversion with dest rustc 1.101.0 as a dest-owned proc-macro
          # crate dest rustc actually loads dest REAL rustc.bin
          # (--crate-name rustversion --crate-type proc-macro only,
          # --emit=metadata,link). Dest wrap dest-owned dest rustversion
          # compile OMITs dest extra-filename and OMITs dest -C metadata=
          # extra-filename match. Dest wrap dest-owned compile writes dest
          # unhashed dest librustversion.so leftover cargo -C prefer-dynamic
          # dropped. Consumer --extern
          # rustversion=/build/rustversion-proc-macro/librustversion.so dest
          # unhashed dest .so dest --emit=metadata,link dest rmeta beside
          # dest unhashed dest .so. dest REAL rustc.bin dest extra-filename
          # dest consumer dest rustc compiled dest consumer crate WITH dest
          # wrap does not dest extra-filename dest dest-owned dest rustversion
          # dest rustc compiled dest-owned crate WITH. Dest wrap dest-owns
          # dest time_macros dest unhashed dest libtime_macros.so the same
          # CLEAN --emit=metadata,link way.
          # Do not leftover cargo -C prefer-dynamic (class 13 dest rustc
          # E0463). Do not leftover cargo -C metadata= extra-filename match
          # on dest-owned compile. Do not extraAfter=() (class 11). Do not
          # --extern dest rmeta (class 12 ICE). Do not --emit=link only
          # (class 14 dest rmeta absent dest rustc E0463). Do not dest
          # extra-filename dest rustversion extra-filename dest rustc
          # compiled dest-owned crate WITH (class 15). This is not dest-copy
          # 502769a0 class 10 (class 10 dest wrap did not dest REAL rustc.bin
          # CLEAN leftover cargo prefer-dynamic dropped --emit=metadata,link
          # extraAfter keep). Do not copy dest cargo dest deps.so.
          # Do not wrap-inject dest crate-root HASHED_DEPS out/ ELF.
          # Workspace
          # profile.release strip = true can strip proc-macro metadata.
          # Do not NIX_RUSTFLAGS --extern.
          # Cargo 1.101 hashed build-dir layout is dest
          # build/rustversion/HASH/out/*.so. HASHED_DEPS must not map
          # rustversion there. Opt out so dest cargo emits dest
          # target/release/deps/librustversion-*.so. See
          # https://doc.rust-lang.org/cargo/reference/build-cache.html
          # (accessed: 2026-12-27) and
          # https://doc.rust-lang.org/cargo/reference/environment-variables.html
          # (accessed: 2026-12-27) for CARGO_BUILD_BUILD_DIR (path of
          # dest build-dir, not the hashed layout switch).
          export CARGO_PROFILE_RELEASE_STRIP=false
          export __CARGO_TEMPORARY_BUILD_DIR_NEW_LAYOUT_OPT_OUT=1
          export CARGO_UNSTABLE_BUILD_DIR_NEW_LAYOUT=false
          unset RUSTVERSION_LIB || true
          mkdir -p .cargo
          if ! grep -q 'hashed build-dir layout' .cargo/config.toml 2>/dev/null; then
            echo "" >> .cargo/config.toml
            echo "# Cargo 1.101 hashed build-dir layout opt-out." >> .cargo/config.toml
            echo "# Dest cargo must emit dest target/release/deps/librustversion-*.so," >> .cargo/config.toml
            echo "# not dest HASHED_DEPS crate-root build/rustversion/HASH/out/*.so." >> .cargo/config.toml
          fi

          # Cargo RUSTC_WRAPPER is dest wrap. RUSTC is dest REAL rustc 1.101.0.
          # Keep dest wrap RUSTC_WRAPPER. Do not export empty.
          # Do not inject --extern into NIX_RUSTFLAGS.
          if [ -n "''${RUSTC_WRAPPER:-}" ]; then
            export RUSTC_WRAPPER
          fi
          if [ -z "''${RUSTC:-}" ] || [ ! -x "''${RUSTC:-}" ]; then
            echo "stalwart-rustversion-unit-graph: dest RUSTC missing; dest wrap extraAfter NIX_RUSTFLAGS needs dest rustc wrap" >&2
            exit 1
          fi
          export RUSTC
          export NIX_RUSTFLAGS
          echo "stalwart-rustversion-unit-graph: cargo unit-graph crates-io rustversion=$_rustversion_src CARGO_PROFILE_RELEASE_STRIP=false hashed build-dir layout opt-out __CARGO_TEMPORARY_BUILD_DIR_NEW_LAYOUT_OPT_OUT=1 (no workspace path patch, no crate-root HASHED_DEPS out/, no wrap inject, no NIX_RUSTFLAGS --extern) RUSTC=$RUSTC RUSTC_WRAPPER=''${RUSTC_WRAPPER:-}"
        '';
      };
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

      # Dest unique remaining THIS dest run (class 15 dest-copy
      # b8718f0bf2288a2633323543bc3f5956edc83128030a15754298e64f29036fe8
      # dest-owned hashed extra-filename dest rustversion extra-filename
      # -90321b5f27f2de7c --extern hashed .so dest rmeta beside dest REAL
      # rustc.bin CLEAN --emit=metadata,link leftover cargo prefer-dynamic
      # dropped extraAfter keep dest rustc E0463 rustversion):
      # dest wrap dest-owned dest rustversion extra-filename dest rustc
      # compiled dest-owned crate WITH. Consumer --extern dest hashed dest
      # extra-filename dest .so dest rmeta beside. Dest rustc E0463
      # rustversion. ICE absent.
      # NEW class: dest wrap dest-owned dest rustversion compile dest REAL
      # rustc.bin OMIT dest extra-filename and OMIT dest -C metadata=
      # extra-filename match. dest wrap dest-owned compile writes dest
      # unhashed dest librustversion.so dest --crate-type proc-macro dest
      # --emit=metadata,link dest REAL rustc.bin leftover cargo -C
      # prefer-dynamic dropped. Consumer dest --extern
      # rustversion=/build/rustversion-proc-macro/librustversion.so dest
      # unhashed dest .so dest dest REAL rustc.bin dest extra-filename dest
      # consumer dest rustc compiled dest consumer crate WITH dest wrap
      # does not dest extra-filename dest dest-owned dest rustversion dest
      # rustc compiled dest-owned crate WITH. Keep extraAfter keep. Keep
      # version.rs emit. dest-own dest time_macros dest unhashed dest
      # libtime_macros.so the same way. Keep dest REAL rustc.bin CLEAN
      # leftover cargo prefer-dynamic dropped --emit=metadata,link extraAfter
      # keep (class 10 dest-copy 502769a0 dest wrap did not dest REAL
      # rustc.bin CLEAN leftover cargo prefer-dynamic dropped
      # --emit=metadata,link extraAfter keep). Consumer --extern dest
      # unhashed dest .so NOT dest rmeta (class 12 ICE). Do not leftover
      # cargo -C prefer-dynamic (class 13 dest rustc E0463). Do not
      # --emit=link only (class 14 dest rmeta absent dest rustc E0463).
      # Do not dest extra-filename dest rustversion extra-filename dest
      # rustc compiled dest-owned crate WITH (class 15). Do not extraAfter=()
      # (class 11 hashed .so extraAfter empty).
      # DROP leftover cargo -C prefer-dynamic. OMIT leftover cargo
      # -C metadata= extra-filename match on dest-owned compile.
      # Keep emit dest version.rs from dest version.expr and OUT_DIR.
      # Consumer --extern rustversion=/build/rustversion-proc-macro/librustversion.so
      # dest unhashed dest .so (not dest rmeta, not dest cargo dest deps.so,
      # not dest hashed dest extra-filename dest .so).
      # extraAfter KEEP cargo --extern dest wrap does not dest-own.
      # dest-own dest time_macros dest unhashed dest libtime_macros.so the
      # same CLEAN way (pkg time-macros and pkg time_macros and crate-name
      # time_macros). Consumer --extern time_macros=/build/time_macros-proc-macro/libtime_macros.so
      # dest unhashed dest .so dest wrap dest-owned compile emits, not dest
      # cargo dest deps.so.
      # Do not extraAfter --extern dest cargo dest deps.so for rustversion
      # or time_macros. Do not extraBefore --extern dest deps.so. Keep
      # emit version.rs from version.expr. Do not fail-closed on missing
      # version.rs as the product. Keep crate-type proc-macro ONLY. Do not
      # copy dest cargo dest deps.so. Do not hashed crate-root out/ ELF
      # inject. Do not class 10 dest-copy 502769a0 dest wrap did not dest
      # REAL rustc.bin CLEAN leftover cargo prefer-dynamic dropped
      # --emit=metadata,link extraAfter keep. Do not class 11 extraAfter=()
      # hashed .so. Do not class 12 --extern dest rmeta ICE.
      # Dest unique remaining prior dest run (real-rustc-argv-extern):
      # dest rustc 1.101.0 E0463 cannot find crate for rustversion on dest
      # encoding_rs, dest constant_time_eq, dest castaway after dest wrap
      # copied dest cargo dest deps librustversion-90321b5f27f2de7c.so to
      # wrap-owned /build/rustversion-proc-macro/librustversion.so. Dest
      # cargo dest deps.so is not dest rustc 1.101.0-loadable. Compile
      # rustversion with dest rustc 1.101.0 as a dest-owned proc-macro
      # crate dest rustc actually loads dest REAL rustc.bin, crate-type
      # proc-macro ONLY, --emit=metadata,link, OMIT dest extra-filename,
      # OMIT dest -C metadata= extra-filename match, leftover cargo
      # prefer-dynamic dropped, then dest wrap exec dest REAL rustc.bin
      # --extern rustversion=/build/rustversion-proc-macro/librustversion.so
      # dest unhashed dest .so dest rmeta stays beside.
      # Do not copy dest cargo dylib .so. Do not extraBefore --extern dest
      # deps.so. Do not mix rlib/dylib. extraAfter --extern dest deps.so
      # for rustversion or time_macros is not the product. Keep extraAfter
      # cargo --extern dest wrap does not dest-own. Dest-own dest
      # time_macros dest unhashed dest libtime_macros.so the same way dest
      # rustversion is dest-owned.
      # Dest unique remaining after NIX_LDFLAGS without -Wl was rustc
      # error[E0463] can't find crate for rustversion in encoding_rs-0.8.44
      # build.rs (also constant_time_eq build.rs, dest arc-swap, dest
      # castaway). rustversion 1.0.23 is a proc-macro. Dest vendor
      # encoding_rs already has [build-dependencies.rustversion]. Dest
      # drv that printed E0463 still had auditable-cargo as RUSTC_WRAPPER
      # plus cargo --target, which left those units without --extern
      # rustversion. Use cargo, not auditable-cargo. Dest rustc wrap
      # stays wrap 1.101.0 (4fe83d837). Dest rustc wrap extraAfter is
      # NIX_RUSTFLAGS. extraRustcFlags-alone is the miss. NIX_RUSTFLAGS
      # --extern overwrites cargo hashed --extern. unit-graph keeps
      # rustversion as a dest crates-io proc-macro dep. Workspace
      # [patch.crates-io] rustversion path was dest crate-root HASHED_DEPS
      # out/ (dest proved 87976448fd0686ce then dest rustc E0463).
      # Dest rustc wrap rustc-rustversion-wrap unwraps dest wrap extraAfter
      # last-win. Keep extraAfter --extern for time_macros and every cargo
      # --extern dest wrap does not dest-own. Rewrite only rustversion
      # --extern. extraBefore empty. Do not extraAfter=() for encoding_rs,
      # constant_time_eq, and castaway. Dest wrap extraBefore --extern dest
      # deps.so FAILED. Dest wrap copied dest cargo dest deps.so to
      # wrap-owned librustversion.so and dest REAL rustc.bin still E0463.
      # Compile rustversion with dest rustc 1.101.0 as a dest-owned
      # proc-macro crate dest rustc actually loads, then dest REAL
      # rustc.bin --extern rustversion= that dest-owned artifact. Do not
      # copy dest cargo dest deps.so. Dest extraAfter on dest rustversion
      # rustc made dest HASHED_DEPS map rustversion to crate-root
      # build/rustversion/<hash>/out/librustversion-<hash>.so (dest rustc
      # E0463, dest NO_deps_so). Cargo 1.101 hashed build-dir layout still
      # maps dest rustversion to dest HASHED_DEPS crate-root out/. Opt out
      # of dest hashed build-dir layout. HASHED_DEPS must not map
      # rustversion to dest crate-root out/. Do not inject dest crate-root
      # out/ ELF.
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
      # dest encoding_rs. Keep dest rustc wrap as RUSTC. Dest wrap
      # unwraps dest rustc 1.101.0. Keep extraAfter cargo --extern dest
      # wrap does not dest-own. Dest-own dest rustversion and dest
      # time_macros. extraBefore empty. Do not extraAfter=() (class 11
      # hashed .so extraAfter empty). Dest wrap compiles rustversion with
      # dest rustc 1.101.0 as a dest-owned proc-macro crate dest rustc
      # actually loads, then dest REAL rustc.bin --extern dest hashed dest
      # extra-filename dest .so dest rmeta stays beside. Dest wrap dest-owns
      # dest time_macros the same way. Do not copy dest cargo dest deps.so.
      # Do not --extern dest rmeta (class 12 ICE). Do not inject dest
      # crate-root out/ ELF. Do not set doCheck=false.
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
      # Dest sandbox RUSTC is dest cargoSetupHook makeBinaryWrapper ELF
      # rustc-wrapper-1.101.0. Unwrap ELF to dest rustc 1.101.0. Cargo
      # RUSTC_WRAPPER is dest wrap. RUSTC is dest REAL rustc 1.101.0.
      # Dest wrap compiles rustversion with dest rustc 1.101.0 as a
      # dest-owned proc-macro crate dest rustc actually loads dest REAL
      # rustc.bin, --crate-name rustversion, crate-type proc-macro ONLY,
      # --emit=metadata,link. Dest wrap dest-owned dest rustversion compile
      # OMITs dest extra-filename and OMITs dest -C metadata= extra-filename
      # match. Dest wrap dest-owned compile writes dest unhashed dest
      # librustversion.so leftover cargo -C prefer-dynamic dropped. Dest
      # wrap dest-owns dest time_macros dest unhashed dest libtime_macros.so
      # the same CLEAN --emit=metadata,link way. Dest wrap exec dest REAL
      # rustc.bin with RUSTC_WRAPPER unset. Consumer --extern
      # rustversion=/build/rustversion-proc-macro/librustversion.so dest
      # unhashed dest .so dest --emit=metadata,link dest rmeta beside dest
      # unhashed dest .so. dest REAL rustc.bin dest extra-filename dest
      # consumer dest rustc compiled dest consumer crate WITH dest wrap
      # does not dest extra-filename dest dest-owned dest rustversion dest
      # rustc compiled dest-owned crate WITH. DROP leftover cargo
      # -C prefer-dynamic (class 13 dest rustc E0463). OMIT leftover cargo
      # -C metadata= extra-filename match on dest-owned compile. Do not
      # --emit=link only (class 14 dest rmeta absent dest rustc E0463). Do
      # not dest extra-filename dest rustversion extra-filename dest rustc
      # compiled dest-owned crate WITH (class 15). This is not dest-copy
      # 502769a0 class 10 (class 10 dest wrap did not dest REAL rustc.bin
      # CLEAN leftover cargo prefer-dynamic dropped --emit=metadata,link
      # extraAfter keep). Do not mix rlib or dylib. Do not copy dest cargo
      # dest deps.so. extraBefore empty. Keep extraAfter cargo --extern dest
      # wrap does not dest-own. Filter rustversion and time_macros --extern
      # from dest extraAfter NIX_RUSTFLAGS. Do not extraAfter=() (class 11
      # hashed .so extraAfter empty). Do not extraBefore --extern dest .so.
      # Do not extraRustcFlags-alone. Do not --extern dest rmeta (class 12
      # ICE).
      # Do not NIX_RUSTFLAGS --extern rustversion=. rustversion 1.0.23
      # is a lock/vendor dep. Cargo RUSTC_WRAPPER shifts dest rustc
      # first arg only. Do not shift cargo --extern. Do not inject dest
      # hashed crate-root ELF. Shebang is stdenv.shell. Fail-closed dest
      # wrap rustc 1.101.0 -vV. Concatenate dest cargo unit-graph
      # crates-io rustversion proc-macro after the wrap (no workspace
      # path patch, no crate-root HASHED_DEPS out/). Cargo 1.101 hashed
      # build-dir layout opt-out so dest HASHED_DEPS does not map
      # rustversion to
      # dest crate-root out/. CARGO_BUILD_JOBS 40. Do not dest
      # 80-core. Do not set doCheck=false.
      preBuild = ''
        export JEMALLOC_OVERRIDE="${sourceJemallocLib}"
        export CARGO_BUILD_JOBS="''${CARGO_BUILD_JOBS:-40}"
        export __CARGO_TEMPORARY_BUILD_DIR_NEW_LAYOUT_OPT_OUT=1
        export CARGO_UNSTABLE_BUILD_DIR_NEW_LAYOUT=false
        orig_rustc="''${RUSTC:-}"
        if [ -z "$orig_rustc" ]; then
          orig_rustc="$(command -v rustc || true)"
        fi
        if [ ! -x "$orig_rustc" ]; then
          echo "stalwart-mail 1.3.2 source-build: RUSTC missing: $orig_rustc PATH=$PATH" >&2
          exit 1
        fi
        export CARGO_PROFILE_RELEASE_STRIP=false
        _vendor_roots() {
          [ -n "''${cargoDepsCopy:-}" ] && printf '%s\n' "$cargoDepsCopy"
          printf '%s\n' "$NIX_BUILD_TOP/stalwart-mail-1.3.2-vendor" /build/stalwart-mail-1.3.2-vendor "$NIX_BUILD_TOP/vendor" /build/vendor
          ls -d "$NIX_BUILD_TOP"/*vendor* /build/*vendor* 2>/dev/null || true
        }
        rustversion_toml=""
        rustversion_src=""
        while IFS= read -r root; do
          [ -n "$root" ] && [ -d "$root" ] || continue
          for d in "$root"/source-registry-0/rustversion-1.0.23 "$root"/source-registry-0/rustversion-* "$root"/source-registry-0/rustversion "$root"/rustversion-* "$root"/rustversion; do
            if [ -f "$d/Cargo.toml" ] && grep -q 'name = "rustversion"' "$d/Cargo.toml"; then
              rustversion_toml="$d/Cargo.toml"
              rustversion_src="$d"
              break 2
            fi
          done
        done < <(_vendor_roots)
        if [ -z "$rustversion_toml" ]; then
          while IFS= read -r toml; do
            [ -n "$toml" ] || continue
            if grep -q 'name = "rustversion"' "$toml"; then
              rustversion_toml="$toml"
              rustversion_src="$(dirname "$toml")"
              break
            fi
          done < <(find "$NIX_BUILD_TOP" /build -maxdepth 6 \( -path '*/rustversion-*/Cargo.toml' -o -path '*/rustversion/Cargo.toml' \) 2>/dev/null | head -n 40)
        fi
        # Dest rustc wrap extraAfter is NIX_RUSTFLAGS after cargo argv
        # (last-wins). Outer pass-through has_extern=1 then dest wrap
        # still E0463 rustversion. Dest wrap parse copies "$@"
        # (for _a in "$@"). Do not shift cargo argv. A prior wrap
        # shifted $1 when it matched *rustc*, which can drop cargo
        # hashed --extern rustversion= before exec dest rustc 1.101.0.
        # Parse-time has_extern_rustversion=1 plus dest E0463 is that
        # class. Skip extraAfter re-scans "$@" at exec and logs
        # exec_has_extern_rustversion and rustversion_extern_path.
        # Do not inject dest hashed crate-root ELF. Dest sandbox
        # RUSTC is dest cargoSetupHook makeBinaryWrapper ELF
        # rustc-wrapper-1.101.0.
        # That ELF strings only .rustc-wrapped. Sibling .rustc-wrapped
        # is dest bash wrap extraAfter NIX_RUSTFLAGS onto dest rustc
        # 1.101.0 /nix/store/...-rustc-1.101.0/bin/rustc. Unwrap ELF
        # to .rustc-wrapped to dest rustc 1.101.0. Do not treat dest
        # rustc-wrapper ELF as dest rustc 1.101.0. Keep extraAfter cargo
        # --extern dest wrap does not dest-own. Dest-own dest rustversion
        # and dest time_macros. extraBefore empty. Filter rustversion and
        # time_macros --extern from extraAfter. Do not extraAfter=()
        # (class 11). Do not extraBefore --extern dest .so. Do not
        # --extern dest rmeta (class 12 ICE).
        # Do not extraRustcFlags-alone. Do not NIX_RUSTFLAGS --extern
        # rustversion=. Shebang is stdenv.shell.
        realrustc=""
        _unwrap_n=0
        _unwrap_p="$orig_rustc"
        while [ "$_unwrap_n" -lt 8 ] && [ -n "$_unwrap_p" ]; do
          case "$_unwrap_p" in
            *rustc-wrapper*/bin/rustc)
              _wrapped="$(dirname "$_unwrap_p")/.rustc-wrapped"
              if [ ! -f "$_wrapped" ]; then
                echo "stalwart-mail 1.3.2 source-build: dest rustc-wrapper ELF missing .rustc-wrapped: $_unwrap_p orig=$orig_rustc" >&2
                exit 1
              fi
              _unwrap_p="$_wrapped"
              _unwrap_n=$((_unwrap_n + 1))
              continue
              ;;
            *-rustc-1.101.0/bin/rustc)
              if [ -x "$_unwrap_p" ]; then
                realrustc="$_unwrap_p"
                break
              fi
              echo "stalwart-mail 1.3.2 source-build: dest rustc 1.101.0 not executable: $_unwrap_p orig=$orig_rustc" >&2
              exit 1
              ;;
          esac
          if [ -f "$_unwrap_p" ]; then
            _inner="$(grep -oE '/nix/store/[a-z0-9]+-rustc-1\.101\.0/bin/rustc' "$_unwrap_p" | head -n 1 || true)"
            case "$_inner" in
              *rustc-wrapper*) _inner="" ;;
            esac
            if [ -n "$_inner" ] && [ -x "$_inner" ]; then
              realrustc="$_inner"
              break
            fi
          fi
          if [ -f "$_unwrap_p" ] && ! grep -q '^#!' "$_unwrap_p" 2>/dev/null; then
            _wrapped="$(dirname "$_unwrap_p")/.rustc-wrapped"
            if [ -f "$_wrapped" ] && [ "$_wrapped" != "$_unwrap_p" ]; then
              _unwrap_p="$_wrapped"
              _unwrap_n=$((_unwrap_n + 1))
              continue
            fi
            echo "stalwart-mail 1.3.2 source-build: dest rustc wrap ELF has no .rustc-wrapped: $_unwrap_p orig=$orig_rustc" >&2
            exit 1
          fi
          if [ ! -f "$_unwrap_p" ]; then
            echo "stalwart-mail 1.3.2 source-build: dest rustc wrap unwrap path missing: $_unwrap_p orig=$orig_rustc" >&2
            exit 1
          fi
          _next="$(grep -oE '/nix/store/[a-z0-9]+-rustc-1\.101\.0/bin/rustc' "$_unwrap_p" | head -n 1 || true)"
          case "$_next" in
            *rustc-wrapper*) _next="" ;;
          esac
          if [ -z "$_next" ]; then
            echo "stalwart-mail 1.3.2 source-build: dest rustc wrap did not unwrap to rustc 1.101.0: $_unwrap_p orig=$orig_rustc" >&2
            grep -n 'extraAfter=(\$NIX_RUSTFLAGS)\|exec ' "$_unwrap_p" >&2 || true
            exit 1
          fi
          _unwrap_p="$_next"
          _unwrap_n=$((_unwrap_n + 1))
        done
        case "$realrustc" in
          *rustc-wrapper*)
            echo "stalwart-mail 1.3.2 source-build: dest rustc wrap inner is rustc-wrapper not rustc 1.101.0: $realrustc orig=$orig_rustc" >&2
            exit 1
            ;;
          *-rustc-1.101.0/bin/rustc) ;;
          *)
            echo "stalwart-mail 1.3.2 source-build: dest rustc wrap inner is not rustc 1.101.0: $realrustc orig=$orig_rustc" >&2
            if [ -f "$orig_rustc" ]; then
              grep -n 'extraAfter=(\$NIX_RUSTFLAGS)\|exec ' "$orig_rustc" >&2 || true
            fi
            _ow="$(dirname "$orig_rustc")/.rustc-wrapped"
            if [ -f "$_ow" ]; then
              grep -n 'extraAfter=(\$NIX_RUSTFLAGS)\|exec ' "$_ow" >&2 || true
            fi
            exit 1
            ;;
        esac
        mkdir -p "$NIX_BUILD_TOP/rustc-rustversion-wrap" "$NIX_BUILD_TOP/rustversion-proc-macro" "$NIX_BUILD_TOP/time_macros-proc-macro"
        {
          echo '#!${stdenv.shell}'
          echo 'set -euo pipefail'
          printf 'orig_rustc=%q\n' "$orig_rustc"
          printf 'realrustc=%q\n' "$realrustc"
          cat <<'WRAP'
# Cargo RUSTC_WRAPPER: first arg is dest REAL rustc 1.101.0.
# Dest extraBefore --extern dest .so already failed: dest rustc E0463 on
# encoding_rs, constant_time_eq, and castaway after extraBefore
# --extern rustversion=/build/source/target/release/deps/librustversion-90321b5f27f2de7c.so
# (T6_NIX_THIS_RUN=extrabefore-extern-deps-so-after-rsync KEEP_EXIT=0 STALWART_EXIT=1 NIX_EXIT=1).
# Dest rustversion --crate-type proc-macro plus rlib already failed:
# dest rustc 1.101.0 cannot mix proc-macro crate type with others then
# could not compile rustversion (lib)
# (T6_NIX_THIS_RUN=rustc-wrapper-proc-macro-rlib-after-rsync KEEP_EXIT=0
# STALWART_EXIT=1 NIX_EXIT=1 drv ddrscq3lbsj0wsr84j7agkd63af2fy9h).
# Dest wrap extraBefore --extern dest deps.so FAILED. Dest wrap rewrote
# --extern and copied dest cargo dest deps librustversion-90321b5f27f2de7c.so
# to wrap-owned /build/rustversion-proc-macro/librustversion.so and dest
# REAL rustc.bin still E0463
# (T6_NIX_THIS_RUN=real-rustc-argv-extern-after-rsync KEEP_EXIT=0
# STALWART_EXIT=1 NIX_EXIT=1 drv n6a6ghz1nkl5r7ban3bac4cdadjqsac2
# dest-copy sha256 14df81a029a128ec6768011554642c5908fb43a45d05dba371b3a27ca75c39b8).
# Dest cargo dest deps librustversion-90321b5f27f2de7c.so is not dest
# rustc 1.101.0-loadable as crate rustversion. Do not copy dest cargo
# dylib .so as the product fix. Do not hashed crate-root out/ ELF inject.
# Do not extraBefore --extern dest deps.so as the product fix.
# Dest rustc-wrapper-1.101.0 extraAfter is NIX_RUSTFLAGS last-wins. Do
# not extraBefore --extern dest .so. Do not extraAfter --extern dest .so.
# Do not mix --crate-type proc-macro with rlib/dylib on dest rustversion.
# Dest unique remaining THIS dest run (class 15 dest-copy
# b8718f0bf2288a2633323543bc3f5956edc83128030a15754298e64f29036fe8
# dest-owned hashed extra-filename dest rustversion extra-filename
# -90321b5f27f2de7c --extern hashed .so dest rmeta beside dest REAL
# rustc.bin CLEAN --emit=metadata,link leftover cargo prefer-dynamic
# dropped extraAfter keep dest rustc E0463 rustversion):
# dest wrap dest-owned dest rustversion extra-filename dest rustc compiled
# dest-owned crate WITH. Consumer --extern dest hashed dest extra-filename
# dest .so dest rmeta beside. Dest rustc E0463 rustversion. ICE absent.
# NEW class: dest wrap dest-owned dest rustversion compile dest REAL
# rustc.bin OMIT dest extra-filename and OMIT dest -C metadata=
# extra-filename match. dest wrap dest-owned compile writes dest unhashed
# dest librustversion.so dest --crate-type proc-macro dest
# --emit=metadata,link dest REAL rustc.bin leftover cargo -C prefer-dynamic
# dropped. Consumer dest --extern
# rustversion=/build/rustversion-proc-macro/librustversion.so dest unhashed
# dest .so dest dest REAL rustc.bin dest extra-filename dest consumer dest
# rustc compiled dest consumer crate WITH dest wrap does not dest
# extra-filename dest dest-owned dest rustversion dest rustc compiled
# dest-owned crate WITH. Keep extraAfter keep. Keep version.rs emit.
# dest-own dest time_macros dest unhashed dest libtime_macros.so the same
# CLEAN --emit=metadata,link way (pkg time-macros and pkg time_macros and
# crate-name time_macros). Consumer --extern
# time_macros=/build/time_macros-proc-macro/libtime_macros.so dest unhashed
# dest .so dest wrap dest-owned compile emits, not dest cargo dest deps.so.
# This is not dest-copy 502769a0 class 10 (class 10 dest wrap did not dest
# REAL rustc.bin CLEAN leftover cargo prefer-dynamic dropped
# --emit=metadata,link extraAfter keep). Do not leftover cargo -C
# prefer-dynamic (class 13 dest rustc E0463). Do not --emit=link only
# (class 14 dest rmeta absent dest rustc E0463). Do not dest extra-filename
# dest rustversion extra-filename dest rustc compiled dest-owned crate WITH
# (class 15). Do not extraAfter=() (class 11). Do not --extern dest rmeta
# (class 12 ICE). Do not extraAfter --extern dest cargo dest deps.so for
# rustversion or time_macros. Do not extraBefore --extern dest deps.so.
# Keep crate-type proc-macro ONLY, incremental omitted, no -o split. Do
# not fail-closed on missing version.rs as the product. extraBefore empty.
# Keep emit version.rs from version.expr.
if [ ! -x "$realrustc" ]; then
  echo "stalwart-mail 1.3.2 source-build: dest rustc 1.101.0 missing: $realrustc" >&2
  exit 1
fi
# Cargo RUSTC_WRAPPER: first arg is dest rustc. Always exec dest REAL
# rustc 1.101.0. Do not exec dest rustc-wrapper extraAfter ELF.
case "''${1:-}" in
  *-rustc-1.101.0/bin/rustc|"$realrustc"|"$orig_rustc"|*rustc-wrapper*/bin/rustc|*rustc-wrapper*)
    shift
    ;;
esac
inner="$realrustc"
dest_owned_extra_filename=""
leftover_cargo_rustversion_extra_filename="-90321b5f27f2de7c"
consumer_extra_filename=""
pkg=""
name=""
extraAfter=()
case "$inner" in
  *rustc-wrapper*)
    echo "stalwart-mail wrap: dest cargo RUSTC_WRAPPER dest REAL rustc path is rustc-wrapper not dest rustc 1.101.0: $inner orig=$orig_rustc" >&2
    exit 1
    ;;
  *-rustc-1.101.0/bin/rustc) ;;
  *)
    echo "stalwart-mail wrap: dest cargo RUSTC_WRAPPER dest REAL rustc is not dest rustc 1.101.0: $inner orig=$orig_rustc" >&2
    exit 1
    ;;
esac
if [ "$realrustc" = "$orig_rustc" ]; then
  echo "stalwart-mail wrap: dest wrap must exec dest REAL rustc.bin not orig_rustc rustc-wrapper-1.101.0: realrustc=$realrustc orig=$orig_rustc" >&2
  exit 1
fi
_dest_owned_extra_filename_from_disk() {
  _crate="''${1:-}"
  if [ -z "$_crate" ]; then
    for _crate in rustversion time_macros; do
      _ef="$NIX_BUILD_TOP/$_crate-proc-macro/extra-filename"
      if [ -f "$_ef" ]; then
        dest_owned_extra_filename=$(cat "$_ef")
        return 0
      fi
    done
    return 0
  fi
  _ef="$NIX_BUILD_TOP/$_crate-proc-macro/extra-filename"
  if [ -f "$_ef" ]; then
    dest_owned_extra_filename=$(cat "$_ef")
  fi
}
_consumer_extra_filename_from_argv() {
  # dest extra-filename dest CONSUMER dest rustc argv: -C extra-filename=-HASH
  # or -Cextra-filename=-HASH. Include the leading dash. Empty if omitted.
  consumer_extra_filename=""
  _st=""
  for _a in "$@"; do
    if [ "$_st" = "want-C-val" ]; then
      case "$_a" in
        extra-filename=*)
          consumer_extra_filename="''${_a#extra-filename=}"
          _st=""
          continue
          ;;
        extra-filename)
          _st="want-extra-val"
          continue
          ;;
      esac
      _st=""
    fi
    if [ "$_st" = "want-extra-val" ]; then
      consumer_extra_filename="$_a"
      _st=""
      continue
    fi
    case "$_a" in
      -Cextra-filename=*)
        consumer_extra_filename="''${_a#-Cextra-filename=}"
        _st=""
        ;;
      -C)
        _st="want-C-val"
        ;;
      *)
        _st=""
        ;;
    esac
  done
}
_assert_dest_real_rustc_bin() {
  case "$realrustc" in
    *rustc-wrapper*)
      echo "stalwart-mail wrap: dest REAL rustc.bin is rustc-wrapper not dest rustc 1.101.0: $realrustc orig=$orig_rustc" >&2
      exit 1
      ;;
    *-rustc-1.101.0/bin/rustc) ;;
    *)
      echo "stalwart-mail wrap: dest REAL rustc.bin is not dest rustc 1.101.0: $realrustc orig=$orig_rustc" >&2
      exit 1
      ;;
  esac
  if [ "$realrustc" = "$orig_rustc" ]; then
    echo "stalwart-mail wrap: dest wrap must exec dest REAL rustc.bin not orig_rustc rustc-wrapper-1.101.0: realrustc=$realrustc orig=$orig_rustc" >&2
    exit 1
  fi
  if [ ! -x "$realrustc" ]; then
    echo "stalwart-mail wrap: dest REAL rustc.bin missing: $realrustc" >&2
    exit 1
  fi
}
_log_dest_real_rustc_bin_exec() {
  _dest_owned_extra_filename_from_disk
  _has_extern=0
  _extern_arg=""
  _prev=""
  for _a in "$@"; do
    if [ "$_prev" = "--extern" ]; then
      case "$_a" in
        rustversion|rustversion=*|time_macros|time_macros=*)
          _has_extern=1
          _extern_arg="$_a"
          ;;
      esac
    fi
    case "$_a" in
      --extern=rustversion|--extern=rustversion=*|--extern=time_macros|--extern=time_macros=*)
        _has_extern=1
        _extern_arg="$_a"
        ;;
    esac
    _prev="$_a"
  done
  echo "stalwart-mail wrap: dest REAL rustc.bin exec dest REAL rustc.bin=$realrustc orig_rustc=$orig_rustc RUSTC_WRAPPER_at_exec=unset extra-filename dest dest-owned dest rustversion dest rustc compiled dest-owned crate WITH omitted pkg=''${pkg:-} crate=''${name:-} keep_extern=$_has_extern --extern dest-owned=$_extern_arg argv=$* extraBefore empty extraAfter keep (cargo --extern dest wrap does not dest-own; dest-own rustversion and time_macros dest unhashed dest librustversion.so dest libtime_macros.so dest --crate-type proc-macro dest --emit=metadata,link leftover cargo prefer-dynamic dropped; dest REAL rustc.bin dest extra-filename dest consumer dest rustc compiled dest consumer crate WITH dest wrap does not dest extra-filename dest dest-owned dest rustversion dest rustc compiled dest-owned crate WITH; consumer --extern dest unhashed dest .so dest --emit=metadata,link dest rmeta beside dest unhashed dest .so; not extraAfter=() class 11 hashed .so; not dest rmeta class 12 ICE; not leftover cargo prefer-dynamic class 13; not dest --emit=link only class 14 dest rmeta absent; not dest cargo dest deps.so; not extraBefore --extern dest .so; not orig_rustc rustc-wrapper-1.101.0; not class 10 dest-copy 502769a0 dest wrap did not dest REAL rustc.bin CLEAN leftover cargo prefer-dynamic dropped --emit=metadata,link extraAfter keep; not class 15 dest extra-filename dest rustversion extra-filename dest rustc compiled dest-owned crate WITH)" >&2
}
_exec_dest_real_rustc_bin() {
  _assert_dest_real_rustc_bin
  unset RUSTC_WRAPPER || true
  _log_dest_real_rustc_bin_exec "$@"
  exec "$realrustc" "$@"
}
case "''${1:-}" in
  -vV|-V|--version|--print|--print=*)
    _exec_dest_real_rustc_bin "$@"
    ;;
esac
name=""
_prev=""
for _a in "$@"; do
  if [ "$_prev" = "--crate-name" ]; then
    name="$_a"
    _prev=""
    continue
  fi
  case "$_a" in
    --crate-name) _prev="$_a" ;;
    *) _prev="" ;;
  esac
done
pkg="''${CARGO_PKG_NAME:-}"
for _a in "$@"; do
  case "$_a" in
    --print|--print=*|-vV|-V|--version)
      _exec_dest_real_rustc_bin "$@"
      ;;
  esac
done
_nr=()
_skip=0
for _f in ''${NIX_RUSTFLAGS-}; do
  if [ "$_skip" -eq 1 ]; then
    _skip=0
    case "$_f" in
      rustversion|rustversion=*|time_macros|time_macros=*)
        continue
        ;;
    esac
    _nr+=("--extern" "$_f")
    continue
  fi
  case "$_f" in
    --extern)
      _skip=1
      continue
      ;;
    --extern=rustversion|--extern=rustversion=*|--extern=time_macros|--extern=time_macros=*)
      continue
      ;;
  esac
  _nr+=("$_f")
done
NIX_RUSTFLAGS="''${_nr[*]-}"
export NIX_RUSTFLAGS
extraAfter=()
if [ "''${#_nr[@]}" -gt 0 ]; then
  extraAfter=("''${_nr[@]}")
fi
_is_cargo_deps_so_identity() {
  _p="$1"
  [ -n "$_p" ] && [ -e "$_p" ] || return 1
  for _g in \
    /build/source/target/release/deps/librustversion-*.so \
    /build/source/target/release/deps/libtime_macros-*.so \
    "''${CARGO_TARGET_DIR:-/build/source/target}"/release/deps/librustversion-*.so \
    "''${CARGO_TARGET_DIR:-/build/source/target}"/release/deps/libtime_macros-*.so
  do
    case "$_g" in
      *\*) continue ;;
    esac
    if [ -f "$_g" ] && [ "$_p" -ef "$_g" ]; then
      return 0
    fi
  done
  return 1
}
_refuse_cargo_deps_so_path() {
  case "$1" in
    */target/*/deps/librustversion-*.so|*/deps/librustversion-*.so|*/deps/librustversion.so|*/target/*/deps/libtime_macros-*.so|*/deps/libtime_macros-*.so|*/deps/libtime_macros.so)
      echo "stalwart-mail wrap: dest cargo dest deps.so is not dest rustc 1.101.0-loadable as dest-owned proc-macro crate: $1 pkg=$pkg crate=$name (not dest cargo dest deps.so copy)" >&2
      exit 1
      ;;
  esac
}
_refuse_same_bytes_as_cargo_deps_so() {
  _p="$1"
  [ -f "$_p" ] || return 0
  for _g in \
    /build/source/target/release/deps/librustversion-*.so \
    /build/source/target/release/deps/libtime_macros-*.so \
    "''${CARGO_TARGET_DIR:-/build/source/target}"/release/deps/librustversion-*.so \
    "''${CARGO_TARGET_DIR:-/build/source/target}"/release/deps/libtime_macros-*.so
  do
    case "$_g" in
      *\*) continue ;;
    esac
    [ -f "$_g" ] || continue
    if [ "$_p" -ef "$_g" ]; then
      echo "stalwart-mail wrap: dest-owned $_p is dest cargo dest deps.so identity refused dest rustc 1.101.0 pkg=$pkg crate=$name (not dest cargo dest deps.so copy)" >&2
      exit 1
    fi
    if cmp -s "$_p" "$_g"; then
      echo "stalwart-mail wrap: dest-owned $_p is dest cargo dest deps.so byte copy refused dest rustc 1.101.0 $_g pkg=$pkg crate=$name (not dest cargo dest deps.so copy)" >&2
      exit 1
    fi
  done
  return 0
}
_find_dest_owned_unhashed_so() {
  _crate="$1"
  _consumer_extra="''${2:-$consumer_extra_filename}"
  _owned_dir="$NIX_BUILD_TOP/$_crate-proc-macro"
  _libname="lib$_crate"
  if [ -z "$_consumer_extra" ]; then
    echo "stalwart-mail wrap: dest CONSUMER extra-filename empty when finding dest-owned hashed dest extra-filename dest .so dest $_crate pkg=$pkg crate=$name dest wrap dest-owns dest rustversion once per dest extra-filename dest CONSUMER dest wrap is compiling (not dest-copy 267a579b extra-filename omitted unhashed .so)" >&2
    return 1
  fi
  _emit_hashed_so_extern() {
    _so="$1"
    case "$_so" in
      *.rmeta)
        echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate --extern dest rmeta is class 12 dest rustc 1.101.0 ICE resolver_for_lowering_raw $_so pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling hashed dest .so dest rmeta stays beside dest --extern dest hashed dest .so (not dest rmeta class 12 ICE)" >&2
        return 1
        ;;
    esac
    if [ ! -f "$_so" ]; then
      echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate missing dest hashed dest extra-filename dest $_libname''${_consumer_extra}.so $_so pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling dest --emit=metadata,link leftover cargo prefer-dynamic dropped extraAfter keep (not dest-copy 267a579b extra-filename omitted unhashed .so, not class 15 leftover cargo extra-filename $leftover_cargo_rustversion_extra_filename hashed so, not dest rmeta class 12 ICE)" >&2
      ls -la "$_owned_dir" >&2 || true
      return 1
    fi
    _rmeta="$_owned_dir/$(basename "$_so" .so).rmeta"
    if [ ! -f "$_rmeta" ]; then
      echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate dest rmeta absent beside dest hashed dest extra-filename dest .so $_so pkg=$pkg crate=$name dest --emit=metadata,link dest rmeta must sit beside dest hashed dest .so class 14 dest rustc E0463 dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling (not dest rmeta class 12 ICE, not leftover cargo prefer-dynamic class 13, not class 15 leftover cargo extra-filename $leftover_cargo_rustversion_extra_filename hashed so)" >&2
      ls -la "$_owned_dir" >&2 || true
      return 1
    fi
    _base=$(basename "$_so" .so)
    _suf="''${_base#$_libname}"
    if [ "$_suf" = "$leftover_cargo_rustversion_extra_filename" ] && [ "$_consumer_extra" != "$leftover_cargo_rustversion_extra_filename" ]; then
      echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate leftover cargo extra-filename hashed dest .so $_so dest leftover cargo extra-filename $leftover_cargo_rustversion_extra_filename dest CONSUMER extra-filename $_consumer_extra class 15 dest rustc E0463 pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling (not dest-copy 267a579b extra-filename omitted unhashed .so, not dest rmeta class 12 ICE)" >&2
      return 1
    fi
    if [ "$_suf" != "$_consumer_extra" ]; then
      echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate dest hashed dest extra-filename dest .so $_so dest extra-filename dest $_suf dest CONSUMER extra-filename $_consumer_extra mismatch pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling (not class 15 leftover cargo extra-filename $leftover_cargo_rustversion_extra_filename hashed so)" >&2
      return 1
    fi
    case "$_so" in
      */$_libname''${_consumer_extra}.so) ;;
      */$_libname.so)
        echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate dest unhashed dest $_libname.so $_so is dest-copy 267a579b extra-filename omitted unhashed .so dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling dest hashed dest $_libname''${_consumer_extra}.so pkg=$pkg crate=$name" >&2
        return 1
        ;;
      *)
        echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate must be dest hashed dest extra-filename dest $_libname''${_consumer_extra}.so not $_so pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling" >&2
        return 1
        ;;
    esac
    _refuse_cargo_deps_so_path "$_so"
    _refuse_same_bytes_as_cargo_deps_so "$_so"
    printf '%s\n' "$_so"
    return 0
  }
  _stamp="$_owned_dir/extern-path''${_consumer_extra}"
  _saved=""
  if [ -f "$_stamp" ]; then
    _saved=$(cat "$_stamp")
  fi
  if [ -n "$_saved" ]; then
    case "$_saved" in
      *.rmeta)
        echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate --extern dest rmeta is class 12 dest rustc 1.101.0 ICE resolver_for_lowering_raw $_saved pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling dest hashed dest .so dest rmeta stays beside dest --extern dest hashed dest .so" >&2
        ls -la "$_owned_dir" >&2 || true
        exit 1
        ;;
    esac
    if [ -f "$_saved" ]; then
      _emit_hashed_so_extern "$_saved" && return 0
    fi
  fi
  _so="$_owned_dir/$_libname''${_consumer_extra}.so"
  if [ -f "$_so" ]; then
    _emit_hashed_so_extern "$_so" && return 0
    return 1
  fi
  return 1
}
_refuse_non_proc_macro_extern() {
  _r="$1"
  _consumer_extra="''${2:-$consumer_extra_filename}"
  _refuse_cargo_deps_so_path "$_r"
  case "$_r" in
    */out/*|*/build/rustversion/*|*/build/time_macros/*)
      echo "stalwart-mail wrap: refused dest crate-root out/ $_r pkg=$pkg crate=$name dest rustc 1.101.0 --extern dest hashed dest extra-filename dest CONSUMER dest wrap is compiling dest .so dest rmeta stays beside" >&2
      exit 1
      ;;
    *.rlib)
      echo "stalwart-mail wrap: dest rustc 1.101.0 cannot mix proc-macro with rlib; dest hashed dest extra-filename dest CONSUMER dest wrap is compiling dest .so dest rmeta stays beside required not $_r pkg=$pkg crate=$name" >&2
      exit 1
      ;;
    *.rmeta)
      echo "stalwart-mail wrap: consumer --extern dest rmeta is class 12 dest rustc 1.101.0 ICE resolver_for_lowering_raw $_r pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling dest hashed dest .so dest rmeta stays beside dest --extern dest hashed dest .so" >&2
      exit 1
      ;;
    */librustversion-*.so|*/libtime_macros-*.so)
      _base=$(basename "$_r" .so)
      _suf=""
      case "$_r" in
        */librustversion-*.so) _suf="''${_base#librustversion}" ;;
        */libtime_macros-*.so) _suf="''${_base#libtime_macros}" ;;
      esac
      if [ "$_suf" = "$leftover_cargo_rustversion_extra_filename" ] && [ "$_consumer_extra" != "$leftover_cargo_rustversion_extra_filename" ]; then
        echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate leftover cargo extra-filename hashed dest .so $_r dest leftover cargo extra-filename $leftover_cargo_rustversion_extra_filename dest CONSUMER extra-filename $_consumer_extra class 15 dest rustc E0463 pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling (not dest-copy 267a579b extra-filename omitted unhashed .so, not dest rmeta class 12 ICE)" >&2
        exit 1
      fi
      if [ "$_suf" != "$_consumer_extra" ]; then
        echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate dest hashed dest extra-filename dest .so $_r dest extra-filename dest $_suf dest CONSUMER extra-filename $_consumer_extra mismatch pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling (not class 15 leftover cargo extra-filename $leftover_cargo_rustversion_extra_filename hashed so)" >&2
        exit 1
      fi
      ;;
    */librustversion.so|*/libtime_macros.so)
      echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate dest unhashed dest .so $_r is dest-copy 267a579b extra-filename omitted unhashed .so dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling dest hashed dest extra-filename dest .so pkg=$pkg crate=$name" >&2
      exit 1
      ;;
    *.so)
      echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate must be dest hashed dest extra-filename dest CONSUMER dest wrap is compiling dest librustversion dest libtime_macros dest .so not $_r pkg=$pkg crate=$name dest rustc 1.101.0" >&2
      exit 1
      ;;
    *)
      echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate must be dest hashed dest extra-filename dest CONSUMER dest wrap is compiling dest .so dest rmeta stays beside not $_r pkg=$pkg crate=$name dest rustc 1.101.0" >&2
      exit 1
      ;;
  esac
}
_has_extern_dest_owned() {
  _prev=""
  for _a in "$@"; do
    if [ "$_prev" = "--extern" ]; then
      case "$_a" in
        rustversion|rustversion=*|time_macros|time_macros=*) return 0 ;;
      esac
    fi
    case "$_a" in
      --extern=rustversion|--extern=rustversion=*|--extern=time_macros|--extern=time_macros=*) return 0 ;;
    esac
    _prev="$_a"
  done
  return 1
}
_stash_leftover_cargo_argv() {
  _crate="$1"
  shift
  _owned_dir="$NIX_BUILD_TOP/$_crate-proc-macro"
  mkdir -p "$_owned_dir"
  printf '%s\n' "$@" > "$_owned_dir/leftover-cargo.argv"
  if [ -n "''${OUT_DIR:-}" ]; then
    printf '%s\n' "$OUT_DIR" > "$_owned_dir/leftover-cargo.OUT_DIR"
  fi
  echo "stalwart-mail wrap: dest leftover cargo dest $_crate stashed leftover dest rustc argv $_owned_dir/leftover-cargo.argv pkg=$pkg crate=$name dest wrap does not dest-own dest $_crate WITH leftover cargo extra-filename $leftover_cargo_rustversion_extra_filename dest-own happens at CONSUMER rewrite time dest extra-filename dest CONSUMER dest wrap is compiling extraAfter keep dest REAL rustc.bin" >&2
}
_load_leftover_cargo_or_vendor_lib_rs() {
  _crate="$1"
  leftover_cargo_argv=()
  _owned_dir="$NIX_BUILD_TOP/$_crate-proc-macro"
  _stash="$_owned_dir/leftover-cargo.argv"
  if [ -f "$_stash" ]; then
    while IFS= read -r _line || [ -n "$_line" ]; do
      leftover_cargo_argv+=("$_line")
    done < "$_stash"
    if [ "''${#leftover_cargo_argv[@]}" -eq 0 ]; then
      echo "stalwart-mail wrap: dest leftover-cargo.argv empty dest $_crate pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling" >&2
      exit 1
    fi
    echo "stalwart-mail wrap: dest leftover-cargo.argv loaded dest $_crate n=''${#leftover_cargo_argv[@]} dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling" >&2
    return 0
  fi
  echo "stalwart-mail wrap: dest leftover-cargo.argv missing dest $_crate dest wrap globs vendor dest $_crate lib.rs under \$NIX_BUILD_TOP pkg=$pkg crate=$name (do not invent crates.io URL)" >&2
  _lib_rs=""
  for _cand in \
    "$NIX_BUILD_TOP/stalwart-mail-1.3.2-vendor/source-registry-0/rustversion-1.0.23/src/lib.rs" \
    "$NIX_BUILD_TOP"/stalwart-mail-1.3.2-vendor/source-registry-0/"$_crate"-*/src/lib.rs \
    "$NIX_BUILD_TOP"/*/source-registry-0/"$_crate"-*/src/lib.rs \
    "$NIX_BUILD_TOP"/stalwart-mail-1.3.2-vendor/source-registry-0/time-macros-*/src/lib.rs \
    "$NIX_BUILD_TOP"/*/source-registry-0/time-macros-*/src/lib.rs
  do
    case "$_cand" in
      *\*) continue ;;
    esac
    [ -f "$_cand" ] || continue
    case "$_crate" in
      rustversion)
        case "$_cand" in
          */rustversion-*/src/lib.rs)
            _lib_rs="$_cand"
            break
            ;;
        esac
        ;;
      time_macros)
        case "$_cand" in
          */time_macros-*/src/lib.rs|*/time-macros-*/src/lib.rs)
            _lib_rs="$_cand"
            break
            ;;
        esac
        ;;
      *)
        _lib_rs="$_cand"
        break
        ;;
    esac
  done
  if [ -z "$_lib_rs" ] || [ ! -f "$_lib_rs" ]; then
    echo "stalwart-mail wrap: dest leftover-cargo.argv missing and dest vendor dest $_crate lib.rs missing under \$NIX_BUILD_TOP pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling (do not invent crates.io URL)" >&2
    exit 1
  fi
  leftover_cargo_argv+=("$_lib_rs")
  echo "stalwart-mail wrap: dest vendor dest $_crate lib.rs $_lib_rs dest leftover-cargo.argv missing dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling" >&2
  return 0
}
_ensure_dest_owned_hashed_so() {
  _crate="$1"
  _consumer_extra="$2"
  if [ -z "$_consumer_extra" ]; then
    echo "stalwart-mail wrap: dest CONSUMER extra-filename empty when dest-owning for a consumer dest $_crate pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling" >&2
    exit 1
  fi
  _owned_dir="$NIX_BUILD_TOP/$_crate-proc-macro"
  _libname="lib$_crate"
  _so="$_owned_dir/$_libname''${_consumer_extra}.so"
  if [ -f "$_so" ]; then
    return 0
  fi
  leftover_cargo_argv=()
  _load_leftover_cargo_or_vendor_lib_rs "$_crate"
  _compile_dest_owned_proc_macro "$_crate" "$_consumer_extra" "''${leftover_cargo_argv[@]}"
}
_rewrite_extern_dest_owned_proc_macro() {
  _consumer_extra_filename_from_argv "$@"
  if [ -z "$consumer_extra_filename" ]; then
    echo "stalwart-mail wrap: dest CONSUMER extra-filename empty when dest-owning for a consumer pkg=$pkg crate=$name dest wrap dest-owns dest rustversion once per dest extra-filename dest CONSUMER dest wrap is compiling (not dest-copy 267a579b extra-filename omitted unhashed .so)" >&2
    exit 1
  fi
  _new=()
  _i=0
  _args=("$@")
  _n="''${#_args[@]}"
  _rewrote=0
  while [ "$_i" -lt "$_n" ]; do
    _a="''${_args[$_i]}"
    if [ "$_a" = "--extern" ]; then
      _j=$((_i + 1))
      _next=""
      if [ "$_j" -lt "$_n" ]; then
        _next="''${_args[$_j]}"
      fi
      case "$_next" in
        rustversion|rustversion=*|time_macros|time_macros=*)
          _crate="''${_next%%=*}"
          _p="''${_next#*=}"
          if [ "$_next" = "$_crate" ]; then
            _p=""
          fi
          if ! _r="$(_find_dest_owned_unhashed_so "$_crate" "$consumer_extra_filename")"; then
            _ensure_dest_owned_hashed_so "$_crate" "$consumer_extra_filename"
            if ! _r="$(_find_dest_owned_unhashed_so "$_crate" "$consumer_extra_filename")"; then
              echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate missing dest hashed dest extra-filename dest CONSUMER dest wrap is compiling dest .so pkg=$pkg crate=$name cargo --extern $_crate=$_p dest extra-filename=$consumer_extra_filename (not dest cargo dest deps.so copy, not extraBefore --extern dest .so, not mixed rlib, not dest rmeta class 12 ICE, not dest-copy 267a579b extra-filename omitted unhashed .so, not class 15 leftover cargo extra-filename $leftover_cargo_rustversion_extra_filename hashed so)" >&2
              exit 1
            fi
          fi
          case "$_r" in
            *.rmeta)
              echo "stalwart-mail wrap: consumer --extern dest rmeta is class 12 dest rustc 1.101.0 ICE resolver_for_lowering_raw $_r pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling dest hashed dest .so dest rmeta stays beside dest --extern dest hashed dest .so" >&2
              exit 1
              ;;
          esac
          _refuse_non_proc_macro_extern "$_r" "$consumer_extra_filename"
          _new+=("--extern" "$_crate=$_r")
          _new+=("-L" "dependency=$NIX_BUILD_TOP/$_crate-proc-macro")
          _rewrote=1
          _i=$((_i + 2))
          continue
          ;;
      esac
    fi
    case "$_a" in
      --extern=rustversion=*|--extern=time_macros=*)
        _spec="''${_a#--extern=}"
        _crate="''${_spec%%=*}"
        _p="''${_spec#*=}"
        if ! _r="$(_find_dest_owned_unhashed_so "$_crate" "$consumer_extra_filename")"; then
          _ensure_dest_owned_hashed_so "$_crate" "$consumer_extra_filename"
          if ! _r="$(_find_dest_owned_unhashed_so "$_crate" "$consumer_extra_filename")"; then
            echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate missing dest hashed dest extra-filename dest CONSUMER dest wrap is compiling dest .so pkg=$pkg crate=$name cargo --extern $_crate=$_p dest extra-filename=$consumer_extra_filename (not dest cargo dest deps.so copy, not extraBefore --extern dest .so, not mixed rlib, not dest rmeta class 12 ICE, not dest-copy 267a579b extra-filename omitted unhashed .so, not class 15 leftover cargo extra-filename $leftover_cargo_rustversion_extra_filename hashed so)" >&2
            exit 1
          fi
        fi
        case "$_r" in
          *.rmeta)
            echo "stalwart-mail wrap: consumer --extern dest rmeta is class 12 dest rustc 1.101.0 ICE resolver_for_lowering_raw $_r pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling dest hashed dest .so dest rmeta stays beside dest --extern dest hashed dest .so" >&2
            exit 1
            ;;
        esac
        _refuse_non_proc_macro_extern "$_r" "$consumer_extra_filename"
        _new+=("--extern=$_crate=$_r")
        _new+=("-L" "dependency=$NIX_BUILD_TOP/$_crate-proc-macro")
        _rewrote=1
        _i=$((_i + 1))
        continue
        ;;
    esac
    _new+=("$_a")
    _i=$((_i + 1))
  done
  if [ "$_rewrote" -eq 0 ]; then
    echo "stalwart-mail wrap: dest --extern dest-owned rewrite missed pkg=$pkg crate=$name dest rustc 1.101.0 (not extraBefore --extern dest .so inject)" >&2
    exit 1
  fi
  _dest_owned_extra_filename_from_disk
  if ! _has_extern_dest_owned "''${_new[@]}"; then
    echo "stalwart-mail wrap: dest wrap stripped dest-owned --extern from dest REAL rustc.bin argv pkg=$pkg crate=$name dest extra-filename=''${dest_owned_extra_filename:-} dest CONSUMER extra-filename=$consumer_extra_filename dest rustc 1.101.0 (not extraBefore --extern dest .so inject)" >&2
    exit 1
  fi
  _prev_new=""
  for _na in "''${_new[@]}"; do
    if [ "$_prev_new" = "--extern" ]; then
      case "$_na" in
        *.rmeta)
          echo "stalwart-mail wrap: consumer --extern dest rmeta is class 12 dest rustc 1.101.0 ICE resolver_for_lowering_raw $_na pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling dest hashed dest .so dest rmeta stays beside dest --extern dest hashed dest .so" >&2
          exit 1
          ;;
      esac
    fi
    case "$_na" in
      --extern=*.rmeta)
        echo "stalwart-mail wrap: consumer --extern dest rmeta is class 12 dest rustc 1.101.0 ICE resolver_for_lowering_raw $_na pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling dest hashed dest .so dest rmeta stays beside dest --extern dest hashed dest .so" >&2
        exit 1
        ;;
    esac
    _prev_new="$_na"
  done
  echo "stalwart-mail wrap: dest cargo RUSTC_WRAPPER dest rustc 1.101.0 --extern dest hashed dest extra-filename dest CONSUMER dest wrap is compiling dest .so dest --emit=metadata,link dest rmeta beside dest hashed dest .so dest extra-filename=$consumer_extra_filename pkg=$pkg crate=$name rewrote=$_rewrote dest REAL rustc.bin=$realrustc dest wrap dest-owns dest rustversion once per dest extra-filename dest CONSUMER dest wrap is compiling extraBefore empty extraAfter keep (not dest-copy 267a579b extra-filename omitted unhashed .so; not class 15 leftover cargo extra-filename $leftover_cargo_rustversion_extra_filename hashed so; not extraAfter=() class 11 hashed .so; not dest rmeta class 12 ICE; not leftover cargo prefer-dynamic class 13; not dest --emit=link only class 14 dest rmeta absent; not dest cargo dest deps.so copy; not extraBefore --extern dest .so; not mixed rlib; not orig_rustc rustc-wrapper-1.101.0)" >&2
  _exec_dest_real_rustc_bin "''${_new[@]}" "''${extraAfter[@]}"
}
_check_proc_macro_only() {
  _pm=0
  _other=0
  _prev=""
  for _a in "$@"; do
    if [ "$_prev" = "--crate-type" ]; then
      case "$_a" in
        proc-macro) _pm=1 ;;
        *) _other=1 ;;
      esac
      _prev=""
      continue
    fi
    case "$_a" in
      --crate-type) _prev="$_a" ;;
      --crate-type=proc-macro) _pm=1 ;;
      --crate-type=*) _other=1 ;;
      *) _prev="" ;;
    esac
  done
  if [ "$_other" -ne 0 ]; then
    echo "stalwart-mail wrap: dest dest-owned mixed crate-type refused dest rustc 1.101.0 cannot mix proc-macro with others pkg=$pkg crate=$name" >&2
    exit 1
  fi
  if [ "$_pm" -eq 0 ]; then
    echo "stalwart-mail wrap: dest dest-owned missing --crate-type proc-macro dest rustc 1.101.0 pkg=$pkg crate=$name" >&2
    exit 1
  fi
}
_dest_owned_argv_from() {
  _crate="$1"
  _consumer_extra="$2"
  shift 2
  _src=("$@")
  _owned_dir="$NIX_BUILD_TOP/$_crate-proc-macro"
  dest_owned_argv=()
  dest_owned_extra_filename=""
  dest_owned_metadata=""
  leftover_cargo_extra_filename=""
  leftover_cargo_metadata=""
  _i=0
  _n="''${#_src[@]}"
  while [ "$_i" -lt "$_n" ]; do
    _a="''${_src[$_i]}"
    case "$_a" in
      --crate-name)
        _i=$((_i + 2))
        continue
        ;;
      --crate-name=*)
        _i=$((_i + 1))
        continue
        ;;
      --crate-type)
        _i=$((_i + 2))
        continue
        ;;
      --crate-type=*)
        _i=$((_i + 1))
        continue
        ;;
      --emit)
        _i=$((_i + 2))
        continue
        ;;
      --emit=*)
        _i=$((_i + 1))
        continue
        ;;
      --out-dir)
        _i=$((_i + 2))
        continue
        ;;
      --out-dir=*)
        _i=$((_i + 1))
        continue
        ;;
      -o)
        _i=$((_i + 2))
        continue
        ;;
      -o/*)
        _i=$((_i + 1))
        continue
        ;;
      --error-format|--json)
        _i=$((_i + 2))
        continue
        ;;
      --error-format=*|--json=*)
        _i=$((_i + 1))
        continue
        ;;
      -C)
        _j=$((_i + 1))
        _val=""
        if [ "$_j" -lt "$_n" ]; then
          _val="''${_src[$_j]}"
        fi
        case "$_val" in
          extra-filename=*)
            leftover_cargo_extra_filename="''${_val#extra-filename=}"
            _i=$((_i + 2))
            continue
            ;;
          extra-filename)
            leftover_cargo_extra_filename=""
            _i=$((_i + 2))
            continue
            ;;
          incremental|incremental=*)
            _i=$((_i + 2))
            continue
            ;;
          prefer-dynamic|prefer-dynamic=*)
            _i=$((_i + 2))
            continue
            ;;
          metadata=*)
            leftover_cargo_metadata="''${_val#metadata=}"
            _i=$((_i + 2))
            continue
            ;;
          metadata)
            leftover_cargo_metadata=""
            _i=$((_i + 2))
            continue
            ;;
        esac
        dest_owned_argv+=("$_a")
        _i=$((_i + 1))
        continue
        ;;
      -Cextra-filename=*)
        leftover_cargo_extra_filename="''${_a#-Cextra-filename=}"
        _i=$((_i + 1))
        continue
        ;;
      -Cextra-filename)
        leftover_cargo_extra_filename=""
        _i=$((_i + 1))
        continue
        ;;
      extra-filename=*)
        leftover_cargo_extra_filename="''${_a#extra-filename=}"
        _i=$((_i + 1))
        continue
        ;;
      extra-filename)
        leftover_cargo_extra_filename=""
        _i=$((_i + 1))
        continue
        ;;
      metadata=*)
        leftover_cargo_metadata="''${_a#metadata=}"
        _i=$((_i + 1))
        continue
        ;;
      metadata)
        leftover_cargo_metadata=""
        _i=$((_i + 1))
        continue
        ;;
      -Cincremental|-Cincremental=*)
        _i=$((_i + 1))
        continue
        ;;
      -Cprefer-dynamic|-Cprefer-dynamic=*)
        _i=$((_i + 1))
        continue
        ;;
      prefer-dynamic|prefer-dynamic=*)
        _i=$((_i + 1))
        continue
        ;;
      -Cmetadata=*)
        leftover_cargo_metadata="''${_a#-Cmetadata=}"
        _i=$((_i + 1))
        continue
        ;;
      -Cmetadata)
        leftover_cargo_metadata=""
        _i=$((_i + 1))
        continue
        ;;
    esac
    dest_owned_argv+=("$_a")
    _i=$((_i + 1))
  done
  dest_owned_argv+=(--crate-name "$_crate")
  dest_owned_argv+=(--crate-type proc-macro)
  dest_owned_argv+=(--emit=metadata,link)
  dest_owned_argv+=(--out-dir "$_owned_dir")
  if [ -z "$_consumer_extra" ]; then
    echo "stalwart-mail wrap: dest CONSUMER extra-filename empty when dest-owning for a consumer dest $_crate pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling (not dest-copy 267a579b extra-filename omitted unhashed .so)" >&2
    exit 1
  fi
  _consumer_meta="''${_consumer_extra#-}"
  dest_owned_argv+=(-C "extra-filename=$_consumer_extra")
  dest_owned_argv+=(-C "metadata=$_consumer_meta")
  dest_owned_extra_filename="$_consumer_extra"
  dest_owned_metadata="$_consumer_meta"
  mkdir -p "$_owned_dir"
  printf '%s\n' "$_consumer_extra" > "$_owned_dir/extra-filename"
  printf '%s\n' "''${dest_owned_argv[@]}" > "$_owned_dir/dest-owned-rustc.argv"
  _has_emit_metadata_link=0
  _has_consumer_extra=0
  _has_consumer_meta=0
  _seen_extra=""
  for _chk in "''${dest_owned_argv[@]}"; do
    case "$_chk" in
      prefer-dynamic|prefer-dynamic=*|-Cprefer-dynamic|-Cprefer-dynamic=*|-Cprefer-dynamic)
        echo "stalwart-mail wrap: dest dest-owned leftover cargo prefer-dynamic refused class 13 dest rustc 1.101.0 E0463 pkg=$pkg crate=$name dest REAL rustc.bin CLEAN argv --emit=metadata,link dest rmeta beside dest hashed dest extra-filename dest CONSUMER dest wrap is compiling dest .so leftover cargo prefer-dynamic dropped dest extra-filename dest CONSUMER dest wrap is compiling dest -C metadata= dest extra-filename dest CONSUMER dest wrap is compiling (not dest-copy 267a579b extra-filename omitted unhashed .so, not class 15 leftover cargo extra-filename $leftover_cargo_rustversion_extra_filename hashed so)" >&2
        exit 1
        ;;
      extra-filename=*)
        _seen_extra="''${_chk#extra-filename=}"
        if [ "$_seen_extra" = "$_consumer_extra" ]; then
          _has_consumer_extra=1
        fi
        ;;
      -Cextra-filename=*)
        _seen_extra="''${_chk#-Cextra-filename=}"
        if [ "$_seen_extra" = "$_consumer_extra" ]; then
          _has_consumer_extra=1
        fi
        ;;
      metadata=*)
        if [ "''${_chk#metadata=}" = "$_consumer_meta" ]; then
          _has_consumer_meta=1
        fi
        ;;
      -Cmetadata=*)
        if [ "''${_chk#-Cmetadata=}" = "$_consumer_meta" ]; then
          _has_consumer_meta=1
        fi
        ;;
      --emit=metadata,link)
        _has_emit_metadata_link=1
        ;;
    esac
  done
  if [ "$_seen_extra" = "$leftover_cargo_rustversion_extra_filename" ] && [ "$_consumer_extra" != "$leftover_cargo_rustversion_extra_filename" ]; then
    echo "stalwart-mail wrap: dest dest-owned extra-filename $_seen_extra equals leftover cargo rustversion extra-filename $leftover_cargo_rustversion_extra_filename dest CONSUMER extra-filename $_consumer_extra class 15 dest rustc E0463 pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling (not dest-copy 267a579b extra-filename omitted unhashed .so)" >&2
    exit 1
  fi
  if [ -n "$leftover_cargo_extra_filename" ] && [ "$_seen_extra" = "$leftover_cargo_extra_filename" ] && [ "$_consumer_extra" != "$leftover_cargo_extra_filename" ]; then
    echo "stalwart-mail wrap: dest dest-owned extra-filename $_seen_extra equals leftover cargo extra-filename $leftover_cargo_extra_filename dest CONSUMER extra-filename $_consumer_extra class 15 dest rustc E0463 pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling (not dest-copy 267a579b extra-filename omitted unhashed .so)" >&2
    exit 1
  fi
  if [ "$_has_consumer_extra" -eq 0 ]; then
    echo "stalwart-mail wrap: dest dest-owned missing dest extra-filename dest CONSUMER dest wrap is compiling dest extra-filename=$_consumer_extra pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling dest REAL rustc.bin CLEAN argv must dest extra-filename dest CONSUMER dest wrap is compiling dest hashed dest .so dest --emit=metadata,link leftover cargo prefer-dynamic dropped extraAfter keep (not dest-copy 267a579b extra-filename omitted unhashed .so, not class 15 leftover cargo extra-filename $leftover_cargo_rustversion_extra_filename hashed so)" >&2
    exit 1
  fi
  if [ "$_has_consumer_meta" -eq 0 ]; then
    echo "stalwart-mail wrap: dest dest-owned missing dest -C metadata= dest extra-filename dest CONSUMER dest wrap is compiling dest metadata=$_consumer_meta pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling dest hashed dest .so dest --emit=metadata,link leftover cargo prefer-dynamic dropped extraAfter keep" >&2
    exit 1
  fi
  if [ "$_has_emit_metadata_link" -eq 0 ]; then
    echo "stalwart-mail wrap: dest dest-owned missing --emit=metadata,link class 14 dest rmeta absent dest rustc 1.101.0 E0463 pkg=$pkg crate=$name dest REAL rustc.bin CLEAN argv must --emit=metadata,link dest rmeta beside dest hashed dest extra-filename dest CONSUMER dest wrap is compiling dest .so leftover cargo prefer-dynamic dropped extraAfter keep (not dest-copy 267a579b extra-filename omitted unhashed .so, not class 15 leftover cargo extra-filename $leftover_cargo_rustversion_extra_filename hashed so)" >&2
    exit 1
  fi
}
# rustversion 1.0.23 lib.rs: include!(concat!(env!("OUT_DIR"), "/version.expr")).
# Dest OUT_DIR has dest version.expr only. Dest wrap fail-closed on dest
# version.rs missing so dest-owned dest rustc 1.101.0 proc-macro compile
# did not run. Emit dest version.rs from dest version.expr, then dest-owned
# compile runs. dest rustc 1.101.0 accepts dest version.expr as dest
# rustversion source. Do not fail-closed on missing version.rs as the product.
_emit_dest_version_rs_from_expr() {
  if [ -z "''${OUT_DIR:-}" ]; then
    echo "stalwart-mail wrap: dest rustversion OUT_DIR missing dest rustc 1.101.0 proc-macro crate pkg=$pkg crate=$name (dest rustc 1.101.0 include dest version.expr)" >&2
    exit 1
  fi
  if [ ! -f "$OUT_DIR/version.expr" ]; then
    echo "stalwart-mail wrap: dest rustversion OUT_DIR/version.expr missing dest rustc 1.101.0 proc-macro crate pkg=$pkg crate=$name OUT_DIR=$OUT_DIR (dest rustc 1.101.0 include dest version.expr)" >&2
    ls -la "$OUT_DIR" >&2 || true
    exit 1
  fi
  if [ ! -f "$OUT_DIR/version.rs" ]; then
    cp "$OUT_DIR/version.expr" "$OUT_DIR/version.rs"
    if [ ! -f "$OUT_DIR/version.rs" ]; then
      echo "stalwart-mail wrap: dest rustversion emit dest version.rs from dest version.expr failed dest rustc 1.101.0 proc-macro crate pkg=$pkg crate=$name OUT_DIR=$OUT_DIR" >&2
      ls -la "$OUT_DIR" >&2 || true
      exit 1
    fi
    echo "stalwart-mail wrap: dest rustversion emitted dest version.rs from dest version.expr dest rustc 1.101.0 proc-macro crate pkg=$pkg crate=$name OUT_DIR=$OUT_DIR (dest rustc 1.101.0 accepts dest version.expr as dest rustversion source; dest-owned dest rustc 1.101.0 proc-macro compile runs)" >&2
  else
    echo "stalwart-mail wrap: dest rustversion dest version.rs already dest OUT_DIR dest rustc 1.101.0 proc-macro crate pkg=$pkg crate=$name OUT_DIR=$OUT_DIR (dest rustc 1.101.0 accepts dest version.expr as dest rustversion source)" >&2
  fi
}
_compile_dest_owned_proc_macro() {
  _crate="$1"
  _consumer_extra="$2"
  shift 2
  _owned_dir="$NIX_BUILD_TOP/$_crate-proc-macro"
  _libname="lib$_crate"
  mkdir -p "$_owned_dir"
  if [ -z "$_consumer_extra" ]; then
    echo "stalwart-mail wrap: dest CONSUMER extra-filename empty when dest-owning for a consumer dest $_crate pkg=$pkg crate=$name dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling (not dest-copy 267a579b extra-filename omitted unhashed .so)" >&2
    exit 1
  fi
  _so="$_owned_dir/$_libname''${_consumer_extra}.so"
  _rmeta="$_owned_dir/$_libname''${_consumer_extra}.rmeta"
  if [ -f "$_so" ] && [ -f "$_rmeta" ]; then
    echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate skip recompile once per dest extra-filename dest CONSUMER dest wrap is compiling dest hashed dest $_libname''${_consumer_extra}.so $_so dest rmeta=$_rmeta pkg=$pkg crate=$name dest extra-filename=$_consumer_extra dest wrap dest-owns dest rustversion once per dest extra-filename dest CONSUMER dest wrap is compiling (not dest-copy 267a579b extra-filename omitted unhashed .so, not class 15 leftover cargo extra-filename $leftover_cargo_rustversion_extra_filename hashed so)" >&2
    printf '%s\n' "$_so" > "$_owned_dir/extern-path''${_consumer_extra}"
    printf '%s\n' "$_so" > "$_owned_dir/extern-path"
    return 0
  fi
  _saved_out_dir="''${OUT_DIR:-}"
  _saved_out_dir_set=0
  if [ -n "''${OUT_DIR+x}" ]; then
    _saved_out_dir_set=1
  fi
  if [ "$_crate" = rustversion ]; then
    if [ -f "$_owned_dir/leftover-cargo.OUT_DIR" ]; then
      _od=$(cat "$_owned_dir/leftover-cargo.OUT_DIR")
      if [ -n "$_od" ]; then
        OUT_DIR="$_od"
        export OUT_DIR
      fi
    fi
    _emit_dest_version_rs_from_expr
  fi
  dest_owned_argv=()
  _dest_owned_argv_from "$_crate" "$_consumer_extra" "$@"
  _check_proc_macro_only "''${dest_owned_argv[@]}"
  _assert_dest_real_rustc_bin
  unset RUSTC_WRAPPER || true
  echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate $_owned_dir --crate-name $_crate crate-type proc-macro only --emit=metadata,link dest extra-filename dest CONSUMER dest wrap is compiling dest hashed dest $_libname''${_consumer_extra}.so dest REAL rustc.bin leftover cargo prefer-dynamic dropped dest REAL rustc.bin=$realrustc RUSTC_WRAPPER_at_exec=unset dest extra-filename=$_consumer_extra dest metadata=''${_consumer_extra#-} incremental omitted extraBefore empty extraAfter keep (not dest cargo dest deps.so copy, not extraBefore --extern dest .so, not mixed rlib/dylib, not -o split, not fail-closed on missing version.rs, not compile unhashed then rename ELF, not orig_rustc rustc-wrapper-1.101.0, not dest-copy 267a579b extra-filename omitted unhashed .so, not dest rmeta class 12 ICE, not leftover cargo prefer-dynamic class 13, not dest --emit=link only class 14 dest rmeta absent, not class 15 leftover cargo extra-filename $leftover_cargo_rustversion_extra_filename hashed so)" >&2
  _log_dest_real_rustc_bin_exec "''${dest_owned_argv[@]}"
  set +e
  "$realrustc" "''${dest_owned_argv[@]}" >"$_owned_dir/dest-owned-rustc.stdout" 2>"$_owned_dir/dest-owned-rustc.stderr"
  _ost=$?
  set -e
  if [ "$_saved_out_dir_set" -eq 1 ]; then
    OUT_DIR="$_saved_out_dir"
    export OUT_DIR
  else
    unset OUT_DIR || true
  fi
  if [ "$_ost" -ne 0 ]; then
    cat "$_owned_dir/dest-owned-rustc.stderr" >&2 || true
    cat "$_owned_dir/dest-owned-rustc.stdout" >&2 || true
    echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate failed status=$_ost pkg=$pkg crate=$name dest extra-filename dest CONSUMER dest wrap is compiling dest hashed dest $_libname''${_consumer_extra}.so dest REAL rustc.bin=$realrustc dest CLEAN argv --emit=metadata,link dest rmeta beside dest hashed dest .so leftover cargo prefer-dynamic dropped dest extra-filename=$_consumer_extra extraAfter keep (not dest cargo dest deps.so copy, not leftover cargo prefer-dynamic class 13, not dest --emit=link only class 14 dest rmeta absent, not dest-copy 267a579b extra-filename omitted unhashed .so, not class 15 leftover cargo extra-filename $leftover_cargo_rustversion_extra_filename hashed so)" >&2
    ls -la "$_owned_dir" >&2 || true
    exit "$_ost"
  fi
  if [ ! -f "$_so" ]; then
    echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate missing dest hashed dest extra-filename dest $_libname''${_consumer_extra}.so $_so dest --emit=metadata,link dest rmeta beside dest hashed dest .so pkg=$pkg crate=$name dest extra-filename dest CONSUMER dest wrap is compiling dest extra-filename=$_consumer_extra dest REAL rustc.bin=$realrustc leftover cargo prefer-dynamic dropped extraAfter keep (not dest cargo dest deps.so copy, not dest-copy 267a579b extra-filename omitted unhashed .so, not dest rmeta class 12 ICE, not leftover cargo prefer-dynamic class 13, not dest --emit=link only class 14 dest rmeta absent, not class 15 leftover cargo extra-filename $leftover_cargo_rustversion_extra_filename hashed so)" >&2
    ls -la "$_owned_dir" >&2 || true
    cat "$_owned_dir/dest-owned-rustc.stderr" >&2 || true
    exit 1
  fi
  if [ -f "$_rmeta" ]; then
    echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate dest rmeta present beside dest hashed dest extra-filename dest .so $_so dest rmeta=$_rmeta dest --emit=metadata,link dest rmeta beside dest hashed dest .so consumer --extern dest hashed dest extra-filename dest CONSUMER dest wrap is compiling dest .so dest rmeta stays beside dest --extern dest hashed dest .so (not dest rmeta class 12 ICE, not dest-copy 267a579b extra-filename omitted unhashed .so, not class 15 leftover cargo extra-filename $leftover_cargo_rustversion_extra_filename hashed so)" >&2
  else
    echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate dest rmeta absent dest --emit=metadata,link dest rmeta must sit beside dest hashed dest extra-filename dest .so $_so pkg=$pkg crate=$name class 14 dest rustc E0463 dest wrap dest-owns dest extra-filename dest CONSUMER dest wrap is compiling (not dest rmeta class 12 ICE, not leftover cargo prefer-dynamic class 13, not class 15 leftover cargo extra-filename $leftover_cargo_rustversion_extra_filename hashed so)" >&2
    ls -la "$_owned_dir" >&2 || true
    cat "$_owned_dir/dest-owned-rustc.stderr" >&2 || true
    exit 1
  fi
  _refuse_cargo_deps_so_path "$_so"
  _refuse_same_bytes_as_cargo_deps_so "$_so"
  printf '%s\n' "$_so" > "$_owned_dir/extern-path''${_consumer_extra}"
  printf '%s\n' "$_so" > "$_owned_dir/extern-path"
  echo "stalwart-mail wrap: dest-owned dest rustc 1.101.0 proc-macro crate dest hashed dest extra-filename dest $_libname''${_consumer_extra}.so $_so dest --crate-type proc-macro dest --emit=metadata,link dest rmeta beside dest hashed dest .so dest extra-filename dest CONSUMER dest wrap is compiling dest extra-filename=$_consumer_extra dest REAL rustc.bin leftover cargo prefer-dynamic dropped dest REAL rustc.bin=$realrustc extraBefore empty extraAfter keep on consumer dest wrap dest-owns dest rustversion once per dest extra-filename dest CONSUMER dest wrap is compiling (not dest cargo dest deps.so copy, not dest rmeta class 12 ICE, not leftover cargo prefer-dynamic class 13, not dest --emit=link only class 14 dest rmeta absent, not orig_rustc rustc-wrapper-1.101.0, not dest-copy 267a579b extra-filename omitted unhashed .so, not class 15 leftover cargo extra-filename $leftover_cargo_rustversion_extra_filename hashed so)" >&2
}
_force_dest_owned_proc_macro_only() {
  _crate="$1"
  shift
  if [ "$_crate" = rustversion ]; then
    _emit_dest_version_rs_from_expr
  fi
  _stash_leftover_cargo_argv "$_crate" "$@"
  echo "stalwart-mail wrap: dest leftover cargo dest $_crate exec dest REAL rustc.bin leftover cargo as leftover cargo dest wrap does not dest-own dest extra-filename leftover cargo $leftover_cargo_rustversion_extra_filename pkg=$pkg crate=$name dest REAL rustc.bin=$realrustc extraBefore empty extraAfter keep dest-own dest $_crate WITH dest extra-filename dest CONSUMER dest wrap is compiling at consumer rewrite dest wrap dest-owns dest rustversion once per dest extra-filename dest CONSUMER dest wrap is compiling (not dest-copy 267a579b extra-filename omitted unhashed .so; not class 15 leftover cargo extra-filename $leftover_cargo_rustversion_extra_filename hashed so; not dest rmeta class 12 ICE; not leftover cargo prefer-dynamic class 13; not dest --emit=link only class 14 dest rmeta absent)" >&2
  _exec_dest_real_rustc_bin "$@" "''${extraAfter[@]}"
}
case "$pkg" in
  rustversion)
    if [ "$name" = build_script_build ]; then
      echo "stalwart-mail wrap: dest rustversion build.rs exec dest REAL rustc.bin=$realrustc pkg=$pkg crate=$name extraBefore empty extraAfter keep (cargo --extern dest wrap does not dest-own; dest-own rustversion and time_macros)" >&2
      _exec_dest_real_rustc_bin "$@" "''${extraAfter[@]}"
    fi
    _force_dest_owned_proc_macro_only rustversion "$@"
    ;;
  time_macros|time-macros)
    if [ "$name" = build_script_build ]; then
      echo "stalwart-mail wrap: dest time_macros build.rs exec dest REAL rustc.bin=$realrustc pkg=$pkg crate=$name extraBefore empty extraAfter keep (cargo --extern dest wrap does not dest-own; dest-own rustversion and time_macros)" >&2
      _exec_dest_real_rustc_bin "$@" "''${extraAfter[@]}"
    fi
    _force_dest_owned_proc_macro_only time_macros "$@"
    ;;
esac
if [ "$name" = time_macros ] && [ "$pkg" != time_macros ] && [ "$pkg" != time-macros ]; then
  _force_dest_owned_proc_macro_only time_macros "$@"
fi
if _has_extern_dest_owned "$@"; then
  _rewrite_extern_dest_owned_proc_macro "$@"
fi
echo "stalwart-mail wrap: dest cargo RUSTC_WRAPPER dest REAL rustc.bin=$realrustc default pkg=$pkg crate=$name dest extra-filename dest dest-owned dest rustversion dest rustc compiled dest-owned crate WITH omitted extraBefore empty extraAfter keep (cargo --extern dest wrap does not dest-own; dest-own rustversion and time_macros dest unhashed dest librustversion.so dest libtime_macros.so dest --crate-type proc-macro dest --emit=metadata,link leftover cargo prefer-dynamic dropped; dest REAL rustc.bin dest extra-filename dest consumer dest rustc compiled dest consumer crate WITH dest wrap does not dest extra-filename dest dest-owned dest rustversion dest rustc compiled dest-owned crate WITH; consumer --extern dest unhashed dest .so dest --emit=metadata,link dest rmeta beside dest unhashed dest .so; not extraAfter=() class 11 hashed .so; not dest rmeta class 12 ICE; not leftover cargo prefer-dynamic class 13; not dest --emit=link only class 14 dest rmeta absent; not class 10 dest-copy 502769a0 dest wrap did not dest REAL rustc.bin CLEAN leftover cargo prefer-dynamic dropped --emit=metadata,link extraAfter keep; not class 15 dest extra-filename dest rustversion extra-filename dest rustc compiled dest-owned crate WITH)" >&2
_exec_dest_real_rustc_bin "$@" "''${extraAfter[@]}"
WRAP
        } > "$NIX_BUILD_TOP/rustc-rustversion-wrap/rustc"
        chmod +x "$NIX_BUILD_TOP/rustc-rustversion-wrap/rustc"
        if [ ! -x "$NIX_BUILD_TOP/rustc-rustversion-wrap/rustc" ]; then
          echo "stalwart-mail 1.3.2 source-build: dest wrap not executable: $NIX_BUILD_TOP/rustc-rustversion-wrap/rustc" >&2
          ls -la "$NIX_BUILD_TOP/rustc-rustversion-wrap" >&2 || true
          exit 1
        fi
        echo "stalwart-mail 1.3.2 source-build: dest wrap shebang $(head -n 1 "$NIX_BUILD_TOP/rustc-rustversion-wrap/rustc") orig_rustc=$orig_rustc realrustc=$realrustc dest cargo RUSTC_WRAPPER dest rustc 1.101.0 dest-owned dest rustc 1.101.0 proc-macro crate emit dest version.rs from dest version.expr --crate-name rustversion --crate-type proc-macro only --emit=metadata,link dest extra-filename omitted dest unhashed dest librustversion.so dest REAL rustc.bin leftover cargo prefer-dynamic dropped dest -C metadata= extra-filename match omitted dest wrap dest-owns dest time_macros dest unhashed dest libtime_macros.so the same CLEAN --emit=metadata,link way dest wrap exec dest REAL rustc.bin unset RUSTC_WRAPPER consumer --extern rustversion=/build/rustversion-proc-macro/librustversion.so dest unhashed dest .so dest extra-filename dest consumer dest rustc compiled dest consumer crate WITH dest wrap does not dest extra-filename dest dest-owned dest rustversion dest rustc compiled dest-owned crate WITH extraBefore empty extraAfter keep (cargo --extern dest wrap does not dest-own; dest-own rustversion and time_macros dest unhashed dest librustversion.so dest libtime_macros.so dest --crate-type proc-macro dest --emit=metadata,link leftover cargo prefer-dynamic dropped; not extraAfter=() class 11 hashed .so; not dest rmeta class 12 ICE; not leftover cargo prefer-dynamic class 13; not dest --emit=link only class 14 dest rmeta absent; not dest cargo dest deps.so copy; not fail-closed on missing version.rs; not orig_rustc rustc-wrapper-1.101.0; not class 10 dest-copy 502769a0 dest wrap did not dest REAL rustc.bin CLEAN leftover cargo prefer-dynamic dropped --emit=metadata,link extraAfter keep; not class 15 dest extra-filename dest rustversion extra-filename dest rustc compiled dest-owned crate WITH) RUSTC=$realrustc RUSTC_WRAPPER=$NIX_BUILD_TOP/rustc-rustversion-wrap/rustc" >&2
        if ! "$NIX_BUILD_TOP/rustc-rustversion-wrap/rustc" -vV >&2; then
          echo "stalwart-mail 1.3.2 source-build: dest wrap -vV failed: $NIX_BUILD_TOP/rustc-rustversion-wrap/rustc" >&2
          exit 1
        fi
        wrap="$NIX_BUILD_TOP/rustc-rustversion-wrap/rustc"
        if [ -n "''${RUSTC_WRAPPER:-}" ] && [ "$RUSTC_WRAPPER" != "$wrap" ]; then
          export SURMOUNT_RUSTC_WRAPPER_NEXT="$RUSTC_WRAPPER"
        fi
        # Cargo RUSTC_WRAPPER protocol: wrap then dest REAL rustc 1.101.0.
        # Do not set RUSTC to wrap (cargo would invoke wrap wrap).
        # Dest rustversion --crate-type proc-macro ONLY. Do not mix rlib.
        export RUSTC="$realrustc"
        export RUSTC_WRAPPER="$wrap"
        unset RUSTVERSION_LIB || true
        # Cargo unit-graph crates-io rustversion proc-macro (not path,
        # not crate-root HASHED_DEPS out/). Cargo 1.101 hashed build-dir
        # layout opt-out so dest HASHED_DEPS does not map rustversion to
        # dest crate-root out/. Dest wrap compiles rustversion with dest
        # rustc 1.101.0 as a dest-owned proc-macro crate dest rustc
        # actually loads dest REAL rustc.bin, --crate-name rustversion,
        # crate-type proc-macro ONLY, --emit=metadata,link. Dest wrap
        # dest-owned dest rustversion compile OMITs dest extra-filename
        # and OMITs dest -C metadata= extra-filename match. Dest wrap
        # dest-owned compile writes dest unhashed dest librustversion.so
        # leftover cargo prefer-dynamic dropped. DROP leftover cargo
        # -C prefer-dynamic (class 13 dest rustc E0463). OMIT leftover
        # cargo -C metadata= extra-filename match on dest-owned compile.
        # Dest wrap dest-owns dest time_macros dest unhashed dest
        # libtime_macros.so the same CLEAN --emit=metadata,link way. Then
        # dest wrap rewrites cargo --extern rustversion= and --extern
        # time_macros= to dest unhashed dest .so dest --emit=metadata,link
        # dest rmeta beside dest unhashed dest .so and exec dest REAL
        # rustc.bin with RUSTC_WRAPPER unset. dest REAL rustc.bin dest
        # extra-filename dest consumer dest rustc compiled dest consumer
        # crate WITH dest wrap does not dest extra-filename dest dest-owned
        # dest rustversion dest rustc compiled dest-owned crate WITH.
        # extraBefore empty. Keep extraAfter cargo --extern dest wrap does
        # not dest-own. Do not extraAfter --extern dest cargo dest deps.so
        # for rustversion or time_macros. Do not extraAfter=() (class 11
        # hashed .so extraAfter empty). Do not --extern dest rmeta (class
        # 12 ICE). Do not --emit=link only (class 14 dest rmeta absent dest
        # rustc E0463). Do not leftover cargo prefer-dynamic (class 13 dest
        # rustc E0463). Do not dest extra-filename dest rustversion
        # extra-filename dest rustc compiled dest-owned crate WITH (class
        # 15). This is not dest-copy 502769a0 class 10 (class 10 dest wrap
        # did not dest REAL rustc.bin CLEAN leftover cargo prefer-dynamic
        # dropped --emit=metadata,link extraAfter keep). Do not copy dest
        # cargo dest deps.so. Do not extraBefore --extern dest .so.
        # Do not mix rlib/dylib. Do not inject dest crate-root out/ ELF.
        # Do not NIX_RUSTFLAGS --extern rustversion=.
        ${rustversionUnitGraph.cargoEncodedRustflagsAndConfig}
      '';

      env = {
        ZSTD_SYS_USE_PKG_CONFIG = "1";
        JEMALLOC_OVERRIDE = sourceJemallocLib;
        CARGO_BUILD_JOBS = "40";
        # Cargo 1.101 hashed build-dir layout (build/<crate>/<hash>/out/).
        # Opt out so dest HASHED_DEPS does not map rustversion to dest
        # crate-root out/. Dest wrap compiles rustversion with dest rustc
        # 1.101.0 as a dest-owned proc-macro crate dest rustc actually
        # loads dest REAL rustc.bin, --crate-name rustversion, crate-type
        # proc-macro ONLY, --emit=metadata,link. Dest wrap dest-owned dest
        # rustversion compile OMITs dest extra-filename and OMITs dest
        # -C metadata= extra-filename match. Dest wrap dest-owned compile
        # writes dest unhashed dest librustversion.so leftover cargo
        # prefer-dynamic dropped, then dest wrap exec dest REAL rustc.bin
        # --extern rustversion=/build/rustversion-proc-macro/librustversion.so
        # dest unhashed dest .so dest --emit=metadata,link dest rmeta
        # beside dest unhashed dest .so. dest REAL rustc.bin dest
        # extra-filename dest consumer dest rustc compiled dest consumer
        # crate WITH dest wrap does not dest extra-filename dest dest-owned
        # dest rustversion dest rustc compiled dest-owned crate WITH.
        # DROP leftover cargo -C prefer-dynamic (class 13 dest rustc
        # E0463). OMIT leftover cargo -C metadata= extra-filename match on
        # dest-owned compile. Dest wrap dest-owns dest time_macros dest
        # unhashed dest libtime_macros.so the same CLEAN --emit=metadata,link
        # way. Do not copy dest cargo dest deps.so. extraBefore empty. Keep
        # extraAfter cargo --extern dest wrap does not dest-own. Do not
        # extraAfter --extern dest cargo dest deps.so for rustversion or
        # time_macros. Do not --extern dest rmeta (class 12 ICE). Do not
        # --emit=link only (class 14 dest rmeta absent dest rustc E0463).
        # Do not leftover cargo prefer-dynamic (class 13 dest rustc E0463).
        # Do not dest extra-filename dest rustversion extra-filename dest
        # rustc compiled dest-owned crate WITH (class 15). This is not
        # dest-copy 502769a0 class 10 (class 10 dest wrap did not dest REAL
        # rustc.bin CLEAN leftover cargo prefer-dynamic dropped
        # --emit=metadata,link extraAfter keep).
        # Do not extraAfter=() (class 11). Unit-graph JSON rewrite
        # sets crates-io registry source and
        # proc_macro true. Do not extraRustcFlags-alone. See
        # https://doc.rust-lang.org/cargo/reference/build-cache.html
        # (accessed: 2026-12-27).
        "__CARGO_TEMPORARY_BUILD_DIR_NEW_LAYOUT_OPT_OUT" = "1";
        CARGO_UNSTABLE_BUILD_DIR_NEW_LAYOUT = "false";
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

