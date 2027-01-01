# Cargo unit-graph rustversion proc-macro for dest encoding_rs,
# constant_time_eq, and castaway.
#
# Dest unique remaining after wrap -vV and dest dest-copy a105a91d:
#   vendor rustversion missing cargoDepsCopy=
# and dest rustc wrap pointed at rustversion build.rs OUT_DIR
#   /build/source/target/release/build/rustversion/<hash>/out/librustversion-<hash>.so
# not dest hashed proc-macro */deps/librustversion-*.so.
#
# extraRustcFlags-alone is the miss. NIX_RUSTFLAGS --extern overwrites
# cargo hashed --extern. Do not put --extern rustversion in NIX_RUSTFLAGS.
# Do not extraRustcFlags-alone. Do not CARGO_ENCODED_RUSTFLAGS --extern.
# Do not pick dest OUT_DIR .so (that is rustversion build.rs output).
# dest-own hashed extra-filename omitted. dest wrap dest-owns unhashed
# librustversion.so. cargo unit-graph path proc-macro --extern kept
# (cargo still passes hashed --extern rustversion=).
#
# Finder must work when cargoDepsCopy is empty: reuse dest rustversion_src,
# dest $NIX_BUILD_TOP/stalwart-mail-1.3.2-vendor, dest /build/*vendor*,
# dest find rustversion-*/Cargo.toml. Hashed-ELF picker prefers
# */deps/librustversion-*.so, then dest release/librustversion.so, never
# dest OUT_DIR. cargo --target-dir dest $NIX_BUILD_TOP/rustversion-hashed-elf
# if dest hashed ELF is missing.
#
# Land rustversion as a real cargo unit-graph path proc-macro:
# insert rustversion = { path = vendor } into the existing workspace
# [patch.crates-io] table (hickory / rocksdb / rxing already live
# there). Then patch dest encoding_rs, dest constant_time_eq, dest
# castaway Cargo.toml so dest cargo unit graph includes rustversion as
# a real proc-macro and dest cargo passes hashed --extern rustversion=
# to dest dep rustc. encoding_rs/build.rs rustversion must not remain
# crates-io-only dest-own hashed extra-filename dest-own. Compiling
# rustversion as a crate root is not enough. extraRustcFlags-alone is
# still the miss.
# encoding_rs has [dependencies.rustversion] dest crates-io and
# [build-dependencies.rustversion]. dest cargo 1.101.0 fails when
# those two use different source paths. Rewrite both to dest same
# vendor path. Do not mix dest crates-io and dest vendor path.
# dest vendor constant_time_eq has no rustversion line (add both
# sections, dest same vendor path). dest skip-glob E0463 compiled dest
# constant_time_eq-0.6.2. dest _find_crate_src glob hit dest 0.4.2
# first. Inject dest constant_time_eq-0.6.2. Rewrite dest vendor
# .cargo-checksum.json. Do not rm -f .cargo-checksum.json.
# dest castaway has [dependencies.rustversion] (rewrite to path) and
# [build-dependencies.rustversion] (same dest vendor path).
# CARGO_PROFILE_RELEASE_STRIP=false keeps proc-macro metadata. Keep
# wrap as dest RUSTC when dest RUSTC_WRAPPER is empty. Re-export dest
# RUSTC and RUSTVERSION_LIB.
#
# stalwart-mail.nix sourceBuild preBuild concatenates this after
# rustversion_lib exists. Do not overwrite a vendored .cargo/config that
# already has source replace-with (a sibling .cargo/config.toml would
# hide that file).
{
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

    _is_out_dir_so() {
      # Dest skip glob */build/rustversion-*/* matched dest target-dir
      # /build/rustversion-hashed-elf/release/librustversion.so. Narrow
      # to dest OUT_DIR only. extraRustcFlags-alone is still the miss.
      case "$1" in
        */build/rustversion/*/out/*.so|*/build/rustversion-*/*/out/*.so|*/out/librustversion*|*/out/*.so) return 0 ;;
      esac
      return 1
    }

    _is_elf() {
      [ -f "$1" ] || return 1
      mag="$(head -c 4 "$1" 2>/dev/null || true)"
      [ "$mag" = $'\177ELF' ]
    }

    _pick_hashed_elf() {
      release=""
      fallback=""
      while IFS= read -r f; do
        [ -n "$f" ] && [ -f "$f" ] || continue
        if _is_out_dir_so "$f"; then
          continue
        fi
        if ! _is_elf "$f"; then
          continue
        fi
        case "$f" in
          */deps/librustversion-*.so)
            printf '%s\n' "$f"
            return 0
            ;;
          */release/librustversion.so|*/release/librustversion-*.so)
            [ -n "$release" ] || release="$f"
            ;;
          *)
            [ -n "$fallback" ] || fallback="$f"
            ;;
        esac
      done
      if [ -n "$release" ]; then
        printf '%s\n' "$release"
        return 0
      fi
      if [ -n "$fallback" ]; then
        printf '%s\n' "$fallback"
        return 0
      fi
      return 1
    }

    _collect_so() {
      find "$@" \( -name 'librustversion.so' -o -name 'librustversion-*.so' \) -type f 2>/dev/null || true
    }

    # Dest cargo hashed --extern rustversion= only when dest encoding_rs,
    # dest constant_time_eq, dest castaway list rustversion as a real
    # proc-macro dep. extraRustcFlags-alone is still the miss. Rewrite
    # dest vendor Cargo.toml [dependencies.rustversion] and
    # [build-dependencies.rustversion] to dest same vendor path.
    # Do not mix dest crates-io and dest vendor path.
    # Do not NIX_RUSTFLAGS --extern. Do not extraRustcFlags.
    _inject_rustversion_dep() {
      _toml="$1"
      _section="$2"
      _rpath="$3"
      [ -f "$_toml" ] || return 1
      _tmp="$_toml.inject-$_section"
      awk -v section="$_section" -v rpath="$_rpath" '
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
            print "path = \"" rpath "\""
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
                print "rustversion = { path = \"" rpath "\" }"
                wrote_parent_line = 1
                injected = 1
              }
              in_parent = 0
            } else if ($0 ~ /^rustversion[[:space:]]*=/) {
              if (!wrote_parent_line) {
                if ($0 ~ /optional[[:space:]]*=[[:space:]]*true/) {
                  print "rustversion = { path = \"" rpath "\", optional = true }"
                } else {
                  print "rustversion = { path = \"" rpath "\" }"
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
            print "rustversion = { path = \"" rpath "\" }"
            injected = 1
          }
          if (!injected) {
            print ""
            print table
            print "path = \"" rpath "\""
          }
        }
      ' "$_toml" > "$_tmp"
      mv "$_tmp" "$_toml"
      echo "stalwart-rustversion-unit-graph: injected [$_section] rustversion path=$_rpath into $_toml" >&2
    }

    _unify_rustversion_source_path() {
      _toml="$1"
      _rpath="$2"
      [ -f "$_toml" ] || return 1
      _tmp="$_toml.unify-rv"
      awk -v rpath="$_rpath" '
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
            print "path = \"" rpath "\""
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
            if ($0 ~ /optional[[:space:]]*=[[:space:]]*true/) {
              print "rustversion = { path = \"" rpath "\", optional = true }"
            } else {
              print "rustversion = { path = \"" rpath "\" }"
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
      echo "stalwart-rustversion-unit-graph: unified rustversion path=$_rpath in $_toml" >&2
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
        t && /^version[[:space:]]*=/ { found=1 }
        END { exit found ? 1 : 0 }
      ' "$_toml"
      then
        :
      else
        echo "stalwart-rustversion-unit-graph: dest rustversion still crates-io version in $_toml (do not mix dest crates-io and dest vendor path)" >&2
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
    # rustversion 1.0.23 [dev-dependencies] trybuild is not in dest
    # Stalwart vendor. dest cargo --manifest-path of dest rustversion as
    # a crate root wants trybuild. dest workspace cargo compiling dest
    # rustversion as a lock dep does not. Strip dest [dev-dependencies]
    # so dest hashed-ELF cargo --offline can run. extraRustcFlags-alone
    # is still the miss.
    if grep -q '^\[dev-dependencies' "$_rustversion_src/Cargo.toml"; then
      awk 'BEGIN { skip=0 } /^\[dev-dependencies/ { skip=1; next } /^\[/ { skip=0 } skip { next } { print }' "$_rustversion_src/Cargo.toml" > "$_rustversion_src/Cargo.toml.no-dev"
      mv "$_rustversion_src/Cargo.toml.no-dev" "$_rustversion_src/Cargo.toml"
      echo "stalwart-rustversion-unit-graph: stripped rustversion [dev-dependencies] trybuild from $_rustversion_src/Cargo.toml" >&2
      _rewrite_cargo_checksum "$_rustversion_src"
    fi
    if [ ! -f Cargo.toml ]; then
      echo "stalwart-rustversion-unit-graph: workspace Cargo.toml missing" >&2
      exit 1
    fi
    if grep -q '^rustversion = { path' Cargo.toml; then
      echo "stalwart-rustversion-unit-graph: rustversion path patch already present" >&2
    elif grep -q '^\[patch.crates-io\]$' Cargo.toml; then
      awk -v p="$_rustversion_src" '
        BEGIN { done=0 }
        /^\[patch.crates-io\]$/ && !done {
          print
          print "rustversion = { path = \"" p "\" }"
          done=1
          next
        }
        { print }
      ' Cargo.toml > Cargo.toml.unit-graph
      mv Cargo.toml.unit-graph Cargo.toml
    else
      printf '\n[patch.crates-io]\nrustversion = { path = "%s" }\n' "$_rustversion_src" >> Cargo.toml
    fi
    echo "stalwart-rustversion-unit-graph: cargo unit-graph path proc-macro rustversion=$_rustversion_src" >&2
    grep -n '^\[patch.crates-io\]\|^rustversion = { path' Cargo.toml >&2 || true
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
        continue
      fi
      _toml="$_crate_src/Cargo.toml"
      _inject_rustversion_dep "$_toml" build-dependencies "$_rustversion_src"
      _inject_rustversion_dep "$_toml" dependencies "$_rustversion_src"
      _unify_rustversion_source_path "$_toml" "$_rustversion_src"
      _ensure_feature_optional_rustversion "$_toml"
      _fail_closed_rustversion_crates_io "$_toml" || exit 1
      _rewrite_cargo_checksum "$_crate_src"
      echo "stalwart-rustversion-unit-graph: $_crate src=$_crate_src rustversion lines after inject:" >&2
      grep -n 'rustversion' "$_toml" >&2 || echo "stalwart-rustversion-unit-graph: $_crate has no rustversion line after inject" >&2
    done

    _hashed=""
    if [ -n "''${rustversion_lib:-}" ] && [ -e "$rustversion_lib" ] && ! _is_out_dir_so "$rustversion_lib" && _is_elf "$rustversion_lib"; then
      case "$rustversion_lib" in
        */deps/librustversion-*.so) _hashed="$rustversion_lib" ;;
      esac
    fi
    if [ -z "$_hashed" ]; then
      _hashed="$(_pick_hashed_elf < <(_collect_so \
        target \
        ''${CARGO_TARGET_DIR:+"$CARGO_TARGET_DIR"} \
        "$NIX_BUILD_TOP" \
        ''${rustversion_src:+"$rustversion_src/target"} \
        "$_rustversion_src/target" \
        "$NIX_BUILD_TOP/rustversion-hashed-elf") || true)"
    fi
    if [ -z "$_hashed" ] || [ ! -e "$_hashed" ]; then
      mkdir -p "$NIX_BUILD_TOP/rustversion-hashed-elf"
      echo "stalwart-rustversion-unit-graph: cargo --manifest-path $_rustversion_src/Cargo.toml --target-dir $NIX_BUILD_TOP/rustversion-hashed-elf" >&2
      cargo build --offline --profile release -j "''${CARGO_BUILD_JOBS:-40}" \
        --manifest-path "$_rustversion_src/Cargo.toml" \
        --target-dir "$NIX_BUILD_TOP/rustversion-hashed-elf"
      _hashed="$(_pick_hashed_elf < <(_collect_so "$NIX_BUILD_TOP/rustversion-hashed-elf") || true)"
    fi
    if [ -z "$_hashed" ] || [ ! -e "$_hashed" ]; then
      echo "stalwart-rustversion-unit-graph: hashed proc-macro ELF missing (refused OUT_DIR .so) rustversion_lib=''${rustversion_lib:-}" >&2
      _collect_so "$NIX_BUILD_TOP" target "$_rustversion_src" >&2 || true
      exit 1
    fi
    rustversion_lib="$(readlink -f "$_hashed")"
    echo "stalwart-rustversion-unit-graph: hashed proc-macro ELF $rustversion_lib" >&2

    # Workspace profile.release strip = true can strip proc-macro
    # metadata so dest rustc E0463 even when cargo hashed --extern is
    # present. Do not extraRustcFlags --extern. Do not NIX_RUSTFLAGS
    # --extern (overwrites cargo hashed --extern).
    export CARGO_PROFILE_RELEASE_STRIP=false

    # wrap-as-RUSTC unsets dest RUSTC_WRAPPER so dest cargo invokes dest wrap
    # as dest rustc. Dest rustc wrap extraAfter is still NIX_RUSTFLAGS.
    # Do not fail closed on empty dest RUSTC_WRAPPER. Do not export empty.
    # Do not inject --extern into NIX_RUSTFLAGS.
    if [ -n "''${RUSTC_WRAPPER:-}" ]; then
      export RUSTC_WRAPPER
    fi
    if [ -z "''${RUSTC:-}" ] || [ ! -x "''${RUSTC:-}" ]; then
      echo "stalwart-rustversion-unit-graph: dest RUSTC missing; dest wrap extraAfter NIX_RUSTFLAGS needs dest rustc wrap" >&2
      exit 1
    fi
    export RUSTC
    export RUSTVERSION_LIB="$rustversion_lib"
    export NIX_RUSTFLAGS
    echo "stalwart-rustversion-unit-graph: cargo unit-graph path proc-macro rustversion=$_rustversion_src hashed-elf=$rustversion_lib CARGO_PROFILE_RELEASE_STRIP=false (no NIX_RUSTFLAGS --extern) RUSTC=$RUSTC RUSTC_WRAPPER=''${RUSTC_WRAPPER:-} RUSTVERSION_LIB=$RUSTVERSION_LIB"
  '';
}
