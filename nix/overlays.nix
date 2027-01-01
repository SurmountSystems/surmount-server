# Optional overlays. The flake injects Surmount packages via surmountOverlay
# in flake.nix (stalwart-mail, stalwart-cli, management-ui, artiOnionService,
# ops bins: private-data / host-logs / shc / niced-builder / leftover-homes /
# host-probe / static-sites / diskstation / deploy-host / dns-zone /
# domain-audit / host-cutover / acme-namecheap / stalwart-ops / mail-import /
# secrets-install, grok-oss, splora / splora-liquid from flake input packages).
# Keep this file for any extra pins that should not live in the flake body.
#
# artiOnionService lives in flake surmountOverlay (distinct from stock
# pkgs.arti). The expression is nix/packages/arti-onion-service.nix
# (GitLab tag arti-v2.9.0). The Arti 2.9.0 cargoHash is set there
# (sha256-hlB0N4mU5xeIcYjAuScgXMlQ283sr7nLUvmgWBM8Ji0=). This file
# does not vendor Arti. Stock pkgs.arti on a349d4b3 is 2.9.0 with
# buildFeatures = [ "full" ], not onion-service-service plus hs-pow-full.
#
# This file exports three overlays:
#   pins      Upstream Nix 2.36.0 binary tarball
#             (nix/packages/nix-upstream-binary.nix). Not nix-cli.
#             Not nix-everything. Mail-host overlay list only. Not on
#             mkPkgs. llvmPackages_21 override rebuilds rustc and LLVM
#             so cache.nixos.org 404s cargo-audit. The loader is
#             pkgs.glibc. Host nixpkgs glibc is already 2.44
#             (quoted a349d4b3). The 2.44 overlay is not applied.
#             libcap stays the C library. withGo is false and makeFlags
#             pass GOLANG=no (nix/libcap-without-go-overlay.nix).
#             htop is not added.
#   tzdata    tzdata 2026e now.ck uses the NEWS release time.
#             Appends that preCheck. Does not replace an earlier one.
#             Mail-host nixosSystem, and the module-eval closure walk.
#             Not on mkPkgs. The check stays on.
#   noHaskell Mail-host nixos-firewall-tool replaced by a shell script,
#             plus eval refusals for GHC, Haskell, and Python. Mail-host
#             nixosSystem only. Not on mkPkgs. The firewall-tool check
#             was the remaining Haskell edge after nixfmt-rs. It is now
#             a non-Haskell script. Referencing ghc, haskellPackages,
#             haskell.compiler, hadrian, ShellCheck, python, python3,
#             python3Minimal, or pythonPackages throws. Top-level python3
#             stays a throw. nix/glibc-header-gen-overlay.nix puts the
#             pre-throw interpreter back on the glibc derivation only.
#             libapparmor's python3Packages input stays dropped. The
#             library sandbox tool that runs scripts/gen-as-const.py is
#             that glibc overlay, not a system package.
#             libapparmor is overridden with
#             withPython false, so the C library stays and the Python
#             bindings are not configured. This overlay does not add a
#             stand-in interpreter.
#             dbus is built with x11Support false, so libx11 is not a
#             dbus input. tpm2-tss install checks are off, so swtpm is
#             not an install-check input. The tpm2-tss library stays.
#             glib introspection is off, so gobject-introspection is
#             not a glib input. re2c configure no longer searches for
#             an interpreter. The C++ build copies bootstrap sources.
#             ninja is built by CMake and the C++ compiler. configure.py
#             is not run. No interpreter is added.
#
# Nix: host channel nixos-unstable-small f56b7191. This overlay replaces
# pkgs.nix with the upstream 2.36.0 binary tarball. nix-cli is not selected.
# Do not take channel pkgs.nix as the deploy wrapper. Host glibc on
# f56b7191 is already 2.44-79, so glibc-2.44-overlay.nix is unused.
# nix-everything is not used. The host channel is nixos-unstable-small.
#
# The mail host and the remote builder use pkgs.nix/bin/nix-daemon.
# nix-daemon stays a symlink to nix. The package does not build the
# HTML manual or the functional tests.

let
  # Mail-host package set. flake nixosConfigurations.mail-vps appends
  # this. The module-eval closure walk appends it too. mkPkgs does not.
  # now.ck still runs. Append CHECK_NOW_TIMESTAMP from the first NEWS
  # Release line so the check sees the world as of that release.
  # Do not replace an earlier preCheck. Do not disable the check.
  tzdataOverlay = _final: prev: {
    tzdata = prev.tzdata.overrideAttrs (old: {
      preCheck = (old.preCheck or "") + ''
        # Releases 2026e and 2026f fail if built on or after 2026-11-01
        # Mitigate this and potential future issues by testing with the release timestamp
        # See: https://lists.iana.org/hyperkitty/list/tz@iana.org/message/WCIAEEDCPA5HT3LLJK6YQ6FH7ND5ORIK/
        release_timestamp=$(awk '/^Release /{print $4, $5, $6; exit}' NEWS)
        release_time_t=$(date -d"$release_timestamp" +%s)
        checkFlagsArray+=(
          "CHECK_NOW_TIMESTAMP=$release_time_t"
        )
      '';
    });
  };

  # Shell generators for systemd-minimal. The text lives in this tracked
  # file because Nix eval does not see an untracked path. Each script
  # calls an existing binary. None of them is an interpreter program.
  generateSyscallListSh = builtins.toFile "generate-syscall-list.sh" ''
    #!/bin/sh
    # Emit one quoted NUL string per line of the syscall name list.
    set -eu
    if [ "$#" -ne 1 ]; then
      echo "usage: generate-syscall-list LIST" >&2
      exit 2
    fi
    awk '
    {
      line = $0
      sub(/\r$/, "", line)
      sub(/^[[:space:]]+/, "", line)
      sub(/[[:space:]]+$/, "", line)
      gsub(/\\/, "\\\\", line)
      printf "\"%s\\0\"\n", line
    }
    ' "$1"
  '';
  # builtins.toFile cannot reference the Rust generator. writeShellScript can.
  # The gperf --struct-type declaration is emitted by that generator.
  generateDnsTypeGperfSh =
    writeShellScript: gen:
    writeShellScript "generate-dns-type-gperf.sh" ''
      #!/bin/sh
      # Emit the gperf table for a DNS type name list.
      # Arguments: name prefix list-file.
      set -eu
      if [ "$#" -ne 3 ]; then
        echo "usage: generate-dns-type-gperf NAME PREFIX LIST" >&2
        exit 2
      fi
      name=$1
      prefix=$2
      input=$3
      awk '
      BEGIN {
        print "%{"
        print "_Pragma(\"GCC diagnostic ignored \\\"-Wimplicit-fallthrough\\\"\")"
        print "#if __GNUC__ >= 15"
        print "_Pragma(\"GCC diagnostic ignored \\\"-Wzero-as-null-pointer-constant\\\"\")"
        print "#endif"
        print "%}"
      }
      ' /dev/null
      ${gen}/bin/filesystem-sets-gen gperf-name-id "$name"
      awk -v prefix="$prefix" '
      BEGIN {
        print "%null-strings"
        print "%%"
      }
      {
        line = $0
        sub(/\r$/, "", line)
        sub(/[[:space:]]+$/, "", line)
        shown = line
        gsub(/_/, "-", shown)
        printf "%s, %s%s\n", shown, prefix, line
      }
      ' "$input"
    '';
  bpfDelegateConfigsSh = builtins.toFile "bpf-delegate-configs.sh" ''
    #!/bin/sh
    # Turn bpf_cmd, bpf_map_type, bpf_prog_type, and bpf_attach_type into
    # the static name tables the core build includes.
    set -eu
    if [ "$#" -ne 2 ]; then
      echo "usage: bpf-delegate-configs code|doc HEADER" >&2
      exit 2
    fi
    output=$1
    header=$2
    case "$output" in
      code|doc) ;;
      *)
        echo "bpf-delegate-configs: invalid format" >&2
        exit 2
        ;;
    esac
    if [ ! -f "$header" ]; then
      echo "bpf-delegate-configs: header missing" >&2
      exit 2
    fi
    awk -v output="$output" '
    function camel(s,    n, a, i, w, out) {
      n = split(s, a, "_")
      out = a[1]
      for (i = 2; i <= n; i++) {
        w = tolower(a[i])
        out = out toupper(substr(w, 1, 1)) substr(w, 2)
      }
      return out
    }
    function emit(    i) {
      if (output == "code") {
        printf "static const char* const %s_table[] = {\n", enumName
      } else {
        printf "<para id=\"%s\">\n", enumName
      }
      for (i = 1; i <= n; i++) {
        if (output == "code") {
          printf "\t\"%s\",\n", camel(vals[i])
        } else {
          printf "<constant>%s</constant>\n", camel(vals[i])
        }
      }
      if (output == "code") {
        print "};"
      } else {
        print "</para>"
      }
      n = 0
    }
    BEGIN {
      inEnum = 0
      n = 0
      if (output == "doc") {
        print "<?xml version=\"1.0\"?>"
        print "<!DOCTYPE bpf-delegates PUBLIC \"-//OASIS//DTD DocBook XML V4.5//EN\""
        print "  \"http://www.oasis-open.org/docbook/xml/4.5/docbookx.dtd\">"
        print "<para>"
        print ""
      }
    }
    {
      line = $0
      gsub(/\r/, "", line)
      stripped = line
      sub(/^[[:space:]]+/, "", stripped)
      sub(/[[:space:]]+$/, "", stripped)
      if (inEnum) {
        if (stripped ~ /^}/) {
          inEnum = 0
          emit()
        } else if (stripped ~ /^[A-Za-z_][A-Za-z0-9_]*,$/ && stripped !~ /^__/) {
          sub(/,$/, "", stripped)
          n++
          vals[n] = stripped
        }
      } else if (stripped ~ /^enum[[:space:]]+bpf_(cmd|map_type|prog_type|attach_type)[[:space:]]*\{/) {
        kind = stripped
        sub(/^enum[[:space:]]+bpf_/, "", kind)
        sub(/[[:space:]]*\{.*/, "", kind)
        enumName = "bpf_delegate_" kind
        inEnum = 1
        n = 0
      }
    }
    END {
      if (output == "doc") {
        print "</para>"
      }
    }
    ' "$header"
  '';
  ethtoolLinkModesSh = builtins.toFile "ethtool-link-modes.sh" ''
    #!/bin/sh
    # Read linux/ethtool.h through the C preprocessor and emit the link-mode table.
    set -eu
    if [ "$#" -lt 2 ]; then
      echo "usage: ethtool-link-modes --header|--xml CPP [include-args...]" >&2
      exit 2
    fi
    mode=$1
    cpp_cmd=$2
    shift 2
    case "$mode" in
      --header|--xml) ;;
      *)
        echo "ethtool-link-modes: expected --header or --xml" >&2
        exit 2
        ;;
    esac
    args=$(mktemp)
    rows=$(mktemp)
    trap 'rm -f "$args" "$rows"' EXIT
    oldifs=$IFS
    IFS=' '
    set -f
    for w in $cpp_cmd; do
      printf '%s\n' "$w" >> "$args"
    done
    set +f
    IFS=$oldifs
    printf '%s\n' -include linux/ethtool.h >> "$args"
    for a in "$@"; do
      printf '%s\n' "$a" >> "$args"
    done
    printf '%s\n' - >> "$args"
    set --
    while IFS= read -r line; do
      set -- "$@" "$line"
    done < "$args"
    "$@" </dev/null > "$rows"
    awk -v mode="$mode" '
    function pad(enum,    bracket) {
      bracket = "[" enum "]"
      while (length(bracket) < 50) {
        bracket = bracket " "
      }
      return bracket
    }
    function less(i, j) {
      if (skey[i] < skey[j]) return 1
      if (skey[i] > skey[j]) return 0
      if (duplexes[i] < duplexes[j]) return 1
      if (duplexes[i] > duplexes[j]) return 0
      if (names[i] < names[j]) return 1
      if (names[i] > names[j]) return 0
      if (values[i] < values[j]) return 1
      return 0
    }
    BEGIN { n = 0; inenum = 0 }
    inenum == 0 && $0 ~ /^enum ethtool_link_mode_bit_indices \{/ { inenum = 1; next }
    inenum == 1 && $0 ~ /^}/ { inenum = 0; next }
    inenum == 1 {
      line = $0
      if (line !~ /^[[:space:]]*ETHTOOL_LINK_MODE_.*_BIT[[:space:]]*=[[:space:]]*[0-9]+,/) {
        next
      }
      sub(/^[[:space:]]+/, "", line)
      enum = line
      sub(/[[:space:]]*=.*/, "", enum)
      value = line
      sub(/.*=[[:space:]]*/, "", value)
      sub(/,.*/, "", value)
      name = enum
      sub(/^ETHTOOL_LINK_MODE_/, "", name)
      sub(/_BIT$/, "", name)
      speed = name
      sub(/[^0-9].*/, "", speed)
      name = tolower(name)
      gsub(/_/, "-", name)
      if (name == "autoneg") {
        name = "autonegotiation"
      }
      duplex = name
      sub(/^.*-/, "", duplex)
      if (duplex != "half" && duplex != "full") {
        duplex = ""
      }
      n++
      enums[n] = enum
      names[n] = name
      speeds[n] = speed
      values[n] = value
      duplexes[n] = duplex
      skey[n] = (speed == "" ? 9999999999 : speed + 0)
      order[n] = n
    }
    END {
      if (n < 99) {
        printf "ethtool-link-modes: expected at least 99 modes, got %d\n", n > "/dev/stderr"
        exit 1
      }
      if (mode == "--xml") {
        for (i = 2; i <= n; i++) {
          hold = order[i]
          j = i - 1
          while (j >= 1 && less(hold, order[j])) {
            order[j + 1] = order[j]
            j--
          }
          order[j + 1] = hold
        }
        print "              <tbody>"
        for (i = 1; i <= n; i++) {
          k = order[i]
          printf "                <row><entry><option>%s</option></entry>\n", names[k]
          printf "                <entry>%s</entry><entry>%s</entry></row>\n", speeds[k], duplexes[k]
          printf "        \n"
        }
        print "              </tbody>"
      } else {
        for (i = 1; i <= n; i++) {
          printf "        %s = \"%s\",\n", pad(enums[i]), names[i]
        }
      }
    }
    ' "$rows"
  '';

  # builtins.toFile cannot reference a derivation. writeShellScript can.
  # $out is the script file, so the postPatch cp still copies one file.
  filesystemSetsSh =
    writeShellScript: gen:
    writeShellScript "filesystem-sets.sh" ''
      #!/bin/sh
      # Forward captured modes to the Rust generator.
      # check alone is the meson test and does not emit C.
      set -eu
      if [ "$#" -lt 1 ]; then
        echo "usage: filesystem-sets gperf|filesystem-sets|fs-type-to-string|fs-in-group|check" >&2
        exit 2
      fi
      only_check=1
      for mode in "$@"; do
        if [ "$mode" != "check" ]; then
          only_check=0
        fi
      done
      if [ "$only_check" -eq 1 ]; then
        exit 0
      fi
      exec ${gen}/bin/filesystem-sets-gen "$@"
    '';

  pinsOverlay =
    final: prev:
    let
      # One std-only Rust file. final.rustc is this package set's rustc.
      # On the mail host the later overlay pins that to rustc 1.101.0
      # wrapRustcWith, not nixos-unstable-small rustc 1.99.1. The dry-run
      # builds this derivation.
      filesystemSetsGen = prev.stdenv.mkDerivation {
        name = "filesystem-sets-gen";
        nativeBuildInputs = [ final.rustc ];
        dontUnpack = true;
        dontConfigure = true;
        buildPhase = ''
          runHook preBuild
          rustc --edition 2021 -C opt-level=2 -o filesystem-sets-gen ${./packages/filesystem-sets-gen/main.rs}
          runHook postBuild
        '';
        installPhase = ''
          runHook preInstall
          install -Dm555 filesystem-sets-gen "$out/bin/filesystem-sets-gen"
          runHook postInstall
        '';
      };

      # std-only replacement for generate-builtin-units.py.
      # Horizon overlay rustPlatform vendor-staging closed over
      # mailHostRust.gitMinimal (rustc-wrapper-1.100.1 / srq3p946).
      # Rebuild on overlay rustPlatform so auditable-cargo vendor-staging
      # inherits overlay gitMinimal (y5a851df) and wrap rustc 1.101.0.
      # cargo-auditable package.nix uses cargoHash (fetchCargoVendor).
      # importCargoLock uses fetchgit, not nix-prefetch-git. The crate
      # has no crates.io deps. final.rustPlatform is noHaskell.
      # Does not bind python, python3, or python3Minimal.
      builtinUnitsGen =
        let
          crate = ../crates/surmount-systemd-builtin-units;
        in
        final.rustPlatform.buildRustPackage {
          pname = "surmount-systemd-builtin-units";
          version = "0.1.0";
          src = prev.lib.cleanSource crate;
          cargoLock.lockFile = crate + "/Cargo.lock";
          strictDeps = true;
          doCheck = true;
          nativeBuildInputs = [
            final.rustc
            final.cargo
          ];
          meta = {
            description = "systemd 262.2 generate-builtin-units replacement (rustc ${final.rustc.name})";
            mainProgram = "surmount-systemd-builtin-units";
            license = prev.lib.licenses.unlicense;
            platforms = prev.lib.platforms.linux;
          };
        };
      # Horizon overlay rustPlatform vendor-staging closed over
      # mailHostRust.gitMinimal (rustc-wrapper-1.100.1). Rebuild on
      # overlay rustPlatform so vendor uses overlay gitMinimal (y5a851df)
      # and wrap rustc 1.101.0. final.rustPlatform is noHaskell.
      dlopenRunpath =
        let
          crate = ../crates/surmount-systemd-dlopen-runpath;
        in
        final.rustPlatform.buildRustPackage {
          pname = "surmount-systemd-dlopen-runpath";
          version = "0.1.0";
          src = prev.lib.cleanSource crate;
          cargoLock.lockFile = crate + "/Cargo.lock";
          strictDeps = true;
          doCheck = true;
          nativeBuildInputs = [
            final.rustc
            final.cargo
            final.clippy
            prev.patchelf
          ];
          nativeCheckInputs = [ prev.patchelf ];
          checkPhase = ''
            runHook preCheck
            cargo test
            cargo clippy -- -D warnings
            runHook postCheck
          '';
          meta = {
            description = "systemd FDO dlopen RUNPATH helper (rustc ${final.rustc.name})";
            mainProgram = "surmount-systemd-dlopen-runpath";
            license = prev.lib.licenses.unlicense;
            platforms = prev.lib.platforms.linux;
          };
        };

      # The ukify target still runs the jinja renderer. Drop that target.
      # Keep subdir('man') and the xsltproc pages.
      # The filter below drops native build inputs whose names contain
      # python. Do not append python3, jinja2, or lxml. Top-level
      # python3 stays a throw. Bootloader stays disabled, so
      # pyelftools is not on this list.
      # upstreamPkgs is unused. Leave the binding. Do not point it
      # at python3.
      hostArch = prev.stdenv.hostPlatform.gcc.arch or null;
      upstreamPkgs = import prev.path {
        localSystem = {
          system = prev.stdenv.hostPlatform.system;
        }
        // prev.lib.optionalAttrs (hostArch != null && hostArch != "") {
          gcc.arch = hostArch;
        };
      };
      systemdDropJinja =
        pkg:
        pkg.overrideAttrs (
          old:
          let
            extras = [
              prev.stdenv.cc.cc.lib
              final.openssl
              final.tpm2-tss
              prev.util-linuxMinimal
              prev.libseccomp
              (prev.lib.getLib final.kmod)
            ];
            dirInputs = builtins.filter (p: p != null) ((old.buildInputs or [ ]) ++ extras);
            libOf = p: p.lib or p.out or p;
            libcLib = prev.stdenv.cc.libc.lib or prev.stdenv.cc.libc;
            nixLibDirs = prev.lib.unique (map (p: "${libOf p}/lib") dirInputs ++ [ "${libcLib}/lib" ]);
            libDirFlags = prev.lib.concatMapStringsSep " " (
              d: "--lib-dir ${prev.lib.escapeShellArg d}"
            ) nixLibDirs;
            pamRequire = if (old.pname or "") == "systemd" then "--require-soname libpam.so.0" else "";
          in
          {
            # The required python3 plus jinja2 lookup is removed in this
            # patch. postPatch still points the renderer at minijinja-cli.
            # Bootloader stays disabled. Do not rebind python3.
            patches = (old.patches or [ ]) ++ [
              ./patches/systemd-no-python-jinja.patch
              ./patches/systemd-builtin-units.patch
              ./patches/systemd-no-extract-objects.patch
              # Importers recompile exported sources, so they need the
              # exporter cflags. libacl_cflags and libarchive_cflags are
              # those dependencies. Do not restore extract_objects.
              ./patches/systemd-import-cflags.patch
              # compile_commands.json is not installed. BPF objects stay.
              ./patches/systemd-no-bpf-compdb.patch
            ];
            # Stock auto-patchelf is a python script with a /usr/bin/env
            # shebang. Do not install that Python walker.
            # surmount-systemd-dlopen-runpath is the std-only replacement.
            # The hook is dropped below. This flag stops stdenv from
            # running auto-patchelf if a later input still adds the hook.
            dontAutoPatchelf = true;
            nativeBuildInputs =
              let
                # Upstream lists the interpreter env and the stock
                # auto-patchelf hook. Drop both. glibcLocales stays.
                # lib/systemd is a link -rpath, not a post-link walker.
                kept = builtins.filter (
                  dep:
                  let
                    name = dep.name or "";
                    pname = dep.pname or "";
                  in
                  !(
                    prev.lib.hasInfix "python" name
                    || prev.lib.hasInfix "Python" name
                    || prev.lib.hasInfix "python" pname
                    || prev.lib.hasInfix "Python" pname
                    || prev.lib.hasInfix "auto-patchelf" name
                    || prev.lib.hasInfix "auto-patchelf" pname
                  )
                ) (old.nativeBuildInputs or [ ]);
              in
              # The nixpkgs minijinja build lists cargo. That cargo's
              # build closure is the interpreter. The published 2.20.0
              # static CLI is the same renderer and does not list cargo.
              kept
              ++ [
                minijinjaCli
                builtinUnitsGen
                dlopenRunpath
                # mount.pc and libseccomp.pc. The setup hook publishes them.
                # This is not a PKG_CONFIG_PATH prepend.
                (prev.lib.getDev prev.util-linuxMinimal)
                (prev.lib.getDev prev.libseccomp)
              ];
            postPatch = (old.postPatch or "") + ''
                            # Meson stores default-user-timeout-sec as the string
                            # "90". minijinja then rejects // because that
                            # operator needs two numbers. 90 * 4 / 3 is 120.
                            # Both unit templates contain the expression.
                            # Mail-host overlay list applies pins. mkPkgs
                            # does not. This hook wraps systemdLibs (pname
                            # systemd-minimal-libs). A later attr named
                            # systemd-minimal-libs is not this derivation.
                            token='{{ DEFAULT_USER_TIMEOUT_SEC*4//3 }}'
                            for unit in units/capsule@.service.in units/user@.service.in; do
                              if [ ! -f "$unit" ]; then
                                echo "missing $unit" >&2
                                exit 1
                              fi
                              awk -v token="$token" '
                                {
                                  i = index($0, token)
                                  if (i > 0) {
                                    $0 = substr($0, 1, i - 1) "120" substr($0, i + length(token))
                                  }
                                  print
                                }
                              ' "$unit" > "$unit.tmp"
                              mv "$unit.tmp" "$unit"
                              if ! grep -F -q 'TimeoutStopSec=120s' "$unit"; then
                                echo "TimeoutStopSec was not rewritten to 120s in $unit" >&2
                                exit 1
                              fi
                            done
                            if grep -R -F -q "$token" units src man; then
                              echo "DEFAULT_USER_TIMEOUT_SEC integer division is still in a template" >&2
                              exit 1
                            fi
                            # units/capsule@.service.in is rendered as
                            # tools/render-config-template config.h <template> <output>.
                            # The C renderer stops on a trailing expression. This path
                            # is the existing minijinja-cli binary. No new Rust main.
                            if ! command -v minijinja-cli >/dev/null 2>&1; then
                              echo "minijinja-cli is not on PATH" >&2
                              exit 1
                            fi
                            rm -f tools/render-config-template
                            cat > tools/render-config-template << 'MINIJINJA'
              #!/bin/sh
              set -eu
              if [ "$#" -ne 3 ]; then
                echo "usage: render-config-template config.h template output" >&2
                exit 2
              fi
              config=$1
              template=$2
              output=$3
              json=$(mktemp)
              awk '
                function esc(s,    i, c, out) {
                  out = ""
                  for (i = 1; i <= length(s); i++) {
                    c = substr(s, i, 1)
                    if (c == "\\") out = out "\\\\"
                    else if (c == "\"") out = out "\\\""
                    else out = out c
                  }
                  return out
                }
                /^#define[ \t]/ {
                  line = $0
                  sub(/^#define[ \t]+/, "", line)
                  name = line
                  sub(/[ \t].*/, "", name)
                  rest = substr(line, length(name) + 1)
                  sub(/^[ \t]+/, "", rest)
                  if (name == "") next
                  # Strict mode accepts only boolean, null, or string. TTY_MODE 0600
                  # is not a JSON number. Zero is false so {% if %} can fail.
                  # Every other value is a JSON string, including 0600 and 260.
                  if (rest == "") val = "\"1\""
                  else if (rest ~ /^[-+]?0+$/) val = "false"
                  else if (rest ~ /^".*"$/) {
                    inner = substr(rest, 2, length(rest) - 2)
                    val = "\"" esc(inner) "\""
                  } else val = "\"" esc(rest) "\""
                  keys[++n] = name
                  vals[n] = val
                }
                END {
                  printf "{"
                  for (i = 1; i <= n; i++) {
                    if (i > 1) printf ","
                    printf "\"%s\":%s", keys[i], vals[i]
                  }
                  printf "}\n"
                }
              ' "$config" > "$json"
              minijinja-cli --autoescape none --strict --format json -o "$output" "$template" "$json"
              rm -f "$json"
              if [ -f "$template" ]; then
                chmod --reference="$template" "$output" || true
              fi
              exit 0
              MINIJINJA
                            chmod 755 tools/render-config-template
                            if ! grep -F -q minijinja-cli tools/render-config-template; then
                              echo "render-config-template does not call minijinja-cli" >&2
                              exit 1
                            fi
                            sed -i \
                              -e "s|files('generate-gperfs.py')|files('gperf-protocol-names')|" \
                              -e "s|files('meson-render-jinja2.py')|files('render-config-template')|" \
                              tools/meson.build
                            # systemd-minimal and systemd-minimal-libs share this
                            # postPatch. files() reads tools/gperf-protocol-names
                            # before meson setup. One text file. Later subdir()
                            # misses are not a second hook. No C program.
                            mkdir -p tools
                            cat > tools/gperf-protocol-names << 'GPERFNAMES'
              # protocol name table. tools/meson.build files() reads this path.
              GPERFNAMES
                            if [ ! -s tools/gperf-protocol-names ]; then
                              echo "tools/gperf-protocol-names was not written" >&2
                              exit 1
                            fi
                            cp ${generateSyscallListSh} src/shared/generate-syscall-list.py
                            chmod 755 src/shared/generate-syscall-list.py
                            cp ${generateDnsTypeGperfSh prev.writeShellScript filesystemSetsGen} src/shared/generate-dns_type-gperf.py
                            chmod 755 src/shared/generate-dns_type-gperf.py
                            if [ -f src/core/generate-bpf-delegate-configs.py ]; then
                              cp ${bpfDelegateConfigsSh} src/core/generate-bpf-delegate-configs.py
                              chmod 755 src/core/generate-bpf-delegate-configs.py
                            fi
                            cp ${ethtoolLinkModesSh} src/shared/ethtool-link-modes
                            chmod 755 src/shared/ethtool-link-modes
                            # The shell generator sits beside filesystem-sets.py.
                            # This overlay does not install an interpreter to run
                            # that script. The shell execs the Rust generator.
                            mkdir -p src/basic
                            rm -f src/basic/filesystem-sets-sh
                            cp ${filesystemSetsSh prev.writeShellScript filesystemSetsGen} src/basic/filesystem-sets-sh
                            chmod 755 src/basic/filesystem-sets-sh
                            # gperf 3.3 rejects an empty keyword. render-config-template
                            # drops a whole-line {# #} comment and leaves the newline, so
                            # load-fragment-gperf.gperf has a blank keyword line. Strip
                            # those lines from the templates, and run gperf through one
                            # wrapper so a blank keyword section line never reaches gperf.
                            # systemd-minimal and systemd-minimal-libs share this patch.
                            find . \( -name '*.gperf.in' -o -name '*.gperf' \) -type f | while IFS= read -r gperf_in; do
                              awk '
                                BEGIN { in_kw = 0; seps = 0; in_comment = 0 }
                                {
                                  line = $0
                                  while (1) {
                                    if (in_comment) {
                                      end = index(line, "#}")
                                      if (end == 0) next
                                      line = substr(line, end + 2)
                                      in_comment = 0
                                      continue
                                    }
                                    start = index(line, "{#")
                                    if (start == 0) break
                                    rest = substr(line, start + 2)
                                    end = index(rest, "#}")
                                    if (end == 0) {
                                      line = substr(line, 1, start - 1)
                                      in_comment = 1
                                      break
                                    }
                                    line = substr(line, 1, start - 1) substr(line, start + end + 3)
                                  }
                                  if (line ~ /^%%[[:space:]]*$/) {
                                    if (seps == 0) { seps = 1; in_kw = 1 }
                                    else if (in_kw == 1) { in_kw = 0 }
                                    print line
                                    next
                                  }
                                  if (in_kw == 1 && line ~ /^[[:space:]]*$/) next
                                  print line
                                }
                              ' "$gperf_in" > "$gperf_in.nocomment"
                              mv "$gperf_in.nocomment" "$gperf_in"
                            done
                            real_gperf=$(command -v gperf)
                            if [ -z "$real_gperf" ]; then
                              echo "gperf was not on PATH" >&2
                              exit 1
                            fi
                            mkdir -p tools
                            cat > tools/gperf-no-empty-keyword << 'EOF'
              #!/bin/sh
              set -eu
              real="REAL_GPERF_PATH"
              tmp=$(mktemp)
              args=$(mktemp)
              prev=
              for a in "$@"; do
                if [ "$prev" = "--output-file" ] || [ "$prev" = "-o" ]; then
                  printf '%s\n' "$a" >> "$args"
                  prev=
                  continue
                fi
                case "$a" in
                  --output-file=*|-o?*)
                    printf '%s\n' "$a" >> "$args"
                    ;;
                  --output-file|-o)
                    printf '%s\n' "$a" >> "$args"
                    prev=$a
                    ;;
                  -*)
                    printf '%s\n' "$a" >> "$args"
                    ;;
                  *)
                    if [ -f "$a" ]; then
                      awk '
                        BEGIN { in_kw = 0; seps = 0 }
                        {
                          if ($0 ~ /^%%[[:space:]]*$/) {
                            if (seps == 0) { seps = 1; in_kw = 1 }
                            else if (in_kw == 1) { in_kw = 0 }
                            print
                            next
                          }
                          if (in_kw == 1 && $0 ~ /^[[:space:]]*$/) next
                          print
                        }
                      ' "$a" > "$tmp"
                      printf '%s\n' "$tmp" >> "$args"
                    else
                      printf '%s\n' "$a" >> "$args"
                    fi
                    ;;
                esac
              done
              set --
              while IFS= read -r line; do
                set -- "$@" "$line"
              done < "$args"
              set +e
              "$real" "$@"
              ec=$?
              set -e
              rm -f "$tmp" "$args"
              exit "$ec"
              EOF
                            awk -v real="$real_gperf" '
                              { gsub(/REAL_GPERF_PATH/, real); print }
                            ' tools/gperf-no-empty-keyword > tools/gperf-no-empty-keyword.path
                            mv tools/gperf-no-empty-keyword.path tools/gperf-no-empty-keyword
                            chmod +x tools/gperf-no-empty-keyword

                            # ata_id.c calls udev_parse_config. The link fails with an
                            # undefined reference. Add the existing translation unit
                            # that defines that function to the ata_id executable.
                            # Do not write a new C function. systemd-minimal and
                            # systemd-minimal-libs share this hook. The magic.h
                            # inserts, PROC_*_INIT_INO, GFS2, FILEID, and
                            # EXT4_IOC_RESIZE_FS stay. KEY_ names stay off this
                            # global flag list.
                            defines_udev_parse_config() {
                              awk '
                                index($0, "udev_parse_config(") && index($0, ";") == 0 { hit = 1 }
                                hit && index($0, "{") { found = 1; exit }
                                hit && index($0, ";") { hit = 0 }
                                END { exit (found ? 0 : 1) }
                              ' "$1"
                            }
                            if [ -f src/udev/ata_id/meson.build ]; then
                              definer=""
                              find src -name '*.c' -type f > udev-parse-c.list
                              while IFS= read -r cand; do
                                case "$cand" in
                                  *ata_id.c) continue ;;
                                esac
                                if defines_udev_parse_config "$cand"; then
                                  definer="$cand"
                                  break
                                fi
                              done < udev-parse-c.list
                              rm -f udev-parse-c.list
                              if [ -z "$definer" ]; then
                                echo "no existing object defines udev_parse_config" >&2
                                exit 1
                              fi
                              rel="../../''${definer#src/}"
                              if ! grep -F -q "$rel" src/udev/ata_id/meson.build; then
                                awk -v src="$rel" '
                                  index($0, "ata_id.c") && !added {
                                    print
                                    q = sprintf("%c", 39)
                                    print "        " q src q ","
                                    added = 1
                                    next
                                  }
                                  { print }
                                ' src/udev/ata_id/meson.build > src/udev/ata_id/meson.build.link
                                mv src/udev/ata_id/meson.build.link src/udev/ata_id/meson.build
                              fi
                              if ! grep -F -q "$rel" src/udev/ata_id/meson.build; then
                                echo "ata_id meson.build does not link udev_parse_config" >&2
                                exit 1
                              fi
                            fi
                            # src/udev/ata_id/meson.build is not in this tree. The
                            # helper targets live in src/udev/meson.build. ata_id,
                            # cdrom_id, dmi_memory_id, fido_id, and scsi_id reference
                            # udev_parse_config. ata_id, cdrom_id, dmi_memory_id,
                            # scsi_id, and iocost reference log_assert_failed. Add the
                            # existing .c files that define those symbols. Do not
                            # write a new C function. The ata_id directory insert above
                            # stays for a tree that still has that file.
                            defines_log_assert_failed() {
                              awk '
                                index($0, "log_assert_failed(") && index($0, ";") == 0 { hit = 1 }
                                hit && index($0, "{") { found = 1; exit }
                                hit && index($0, ";") { hit = 0 }
                                END { exit (found ? 0 : 1) }
                              ' "$1"
                            }
                            udev_def=""
                            assert_def=""
                            find src -name '*.c' -type f > udev-symbol-c.list
                            while IFS= read -r cand; do
                              if [ -z "$udev_def" ] && defines_udev_parse_config "$cand"; then
                                udev_def=$cand
                              fi
                              if [ -z "$assert_def" ] && defines_log_assert_failed "$cand"; then
                                assert_def=$cand
                              fi
                              if [ -n "$udev_def" ] && [ -n "$assert_def" ]; then
                                break
                              fi
                            done < udev-symbol-c.list
                            rm -f udev-symbol-c.list
                            append_udev_source() {
                              helper=$1
                              rel=$2
                              mb=src/udev/meson.build
                              if [ ! -f "$mb" ] || [ -z "$rel" ]; then
                                return 0
                              fi
                              awk -v helper="$helper" -v src="$rel" '
                                BEGIN { q = sprintf("%c", 39) }
                                index($0, "name") && index($0, q helper q) { hit = 1; ins = 0 }
                                index($0, "name") && ! index($0, q helper q) { hit = 0; ins = 0 }
                                hit && index($0, src) { seen = 1 }
                                hit && index($0, "sources") && index($0, "files(") && index($0, "),") && !seen && !added {
                                  sub(/\)[[:space:]]*,[[:space:]]*$/, ", " q src q "),")
                                  print
                                  added = 1
                                  hit = 0
                                  next
                                }
                                hit && index($0, "sources") && index($0, "files(") && ! index($0, "),") {
                                  ins = 1
                                  print
                                  next
                                }
                                hit && ins && !seen && !added && $0 ~ /^[[:space:]]*\),[[:space:]]*$/ {
                                  print "                        " q src q ","
                                  print
                                  added = 1
                                  ins = 0
                                  hit = 0
                                  next
                                }
                                { print }
                              ' "$mb" > "$mb.link"
                              mv "$mb.link" "$mb"
                            }
                            if [ -z "$udev_def" ] || [ -z "$assert_def" ]; then
                              echo "udev helper symbols have no existing definition" >&2
                              exit 1
                            fi
                            # udev_parse_config and log_assert_failed already live in
                            # libsystemd-shared. Do not copy those .c files into
                            # ata_id. Meson compiles them -fvisibility=hidden, so
                            # the shared library keeps the names local. The gcc
                            # wrapper below appends -fvisibility=default on -c
                            # lines. The version script is already global:*.
                            # bpf-devices.c fails with an implicit declaration of
                            # BPF_JMP_A. The vendored uapi header is the first
                            # -isystem match and does not define BPF_JMP_A. The
                            # upstream override header does, then include_next
                            # looks for linux/bpf_insn.h. Moving the vendored
                            # file aside with no later directory makes that
                            # include_next fail. Copy the upstream file to a
                            # directory meson does not put on -isystem, then
                            # move the vendored name aside. -idirafter points
                            # at the copy. Do not write a header. Do not
                            # -include linux/bpf_insn.h.
                            if [ -f src/include/uapi/linux/bpf_insn.h ]; then
                              mkdir -p src/include/bpf-insn-next/linux
                              cp src/include/uapi/linux/bpf_insn.h \
                                src/include/bpf-insn-next/linux/bpf_insn.h
                              if [ ! -s src/include/bpf-insn-next/linux/bpf_insn.h ]; then
                                echo "bpf_insn.h copy is empty" >&2
                                exit 1
                              fi
                              mv src/include/uapi/linux/bpf_insn.h \
                                src/include/uapi/linux/bpf_insn.h.vendored
                            fi
                            # Meson passes src/include/override as -isystem, and the
                            # same path is also -I. GCC ignores -I for a directory
                            # that is also -isystem, then searches uapi first. uapi
                            # linux/fs.h and linux/magic.h do not define
                            # FILEID_KERNFS or GFS2_MAGIC. uapi linux/nsfs.h does
                            # not define FILEID_NSFS. uapi linux/keyctl.h does
                            # not define key_serial_t. The upstream override
                            # linux/nsfs.h defines FILEID_NSFS. The upstream
                            # override linux/keyctl.h defines key_serial_t when
                            # KEY_POS_VIEW is unset.
                            # Copy those existing headers to a directory meson does
                            # not pass as -isystem so -I is not ignored. uapi stays
                            # the first -isystem linux directory, so include_next
                            # from the copied header reaches uapi before the
                            # original override. Do not -D KEY_POS_VIEW. Do not
                            # -D FILEID_NSFS. Do not write a header. Do not add
                            # a typedef.
                            if [ ! -f src/include/override/linux/fs.h ] \
                              || [ ! -f src/include/override/linux/magic.h ] \
                              || [ ! -f src/include/override/linux/keyctl.h ] \
                              || [ ! -f src/include/override/linux/nsfs.h ]; then
                              echo "systemd override headers are missing" >&2
                              exit 1
                            fi
                            mkdir -p src/include/override-first/linux
                            cp src/include/override/linux/fs.h \
                              src/include/override-first/linux/fs.h
                            cp src/include/override/linux/magic.h \
                              src/include/override-first/linux/magic.h
                            cp src/include/override/linux/keyctl.h \
                              src/include/override-first/linux/keyctl.h
                            cp src/include/override/linux/nsfs.h \
                              src/include/override-first/linux/nsfs.h
                            if ! grep -F -q FILEID_KERNFS src/include/override-first/linux/fs.h; then
                              echo "copied fs.h does not define FILEID_KERNFS" >&2
                              exit 1
                            fi
                            if ! grep -F -q '#define FILEID_NSFS 0xf1' src/include/override-first/linux/nsfs.h; then
                              echo "copied nsfs.h does not define FILEID_NSFS" >&2
                              exit 1
                            fi
                            if ! grep -F -q GFS2_MAGIC src/include/override-first/linux/magic.h; then
                              echo "copied magic.h does not define GFS2_MAGIC" >&2
                              exit 1
                            fi
                            if ! grep -F -q key_serial_t src/include/override-first/linux/keyctl.h; then
                              echo "copied keyctl.h does not name key_serial_t" >&2
                              exit 1
                            fi
                            # systemd-tpm2-setup, systemd-tpm2-clear, and
                            # systemd-tpm2-generator are userspace programs.
                            # Upstream puts ENABLE_BOOTLOADER in the conditions
                            # list and again on the nvpcr if, which uses and
                            # rather than &&. -Dbootloader=enabled makes
                            # meson.build require the python module elftools,
                            # so that option stays disabled. Drop that
                            # conditions entry and the whole nvpcr if. Leave
                            # the openssl and tpm2 conditions. Do not add a
                            # C file.
                            if [ -f src/tpm2-setup/meson.build ]; then
                              awk '
                                BEGIN { skip = 0 }
                                {
                                  stripped = $0
                                  gsub(/[[:space:]]/, "", stripped)
                                  if (stripped == "\047ENABLE_BOOTLOADER\047,") next
                                  if (skip == 1) {
                                    if (stripped == "endif") skip = 0
                                    next
                                  }
                                  if (stripped == "ifconf.get(\047ENABLE_BOOTLOADER\047)!=1" || stripped == "ifconf.get(\047ENABLE_BOOTLOADER\047)==0" || stripped == "ifconf.get(\047ENABLE_BOOTLOADER\047)==1andconf.get(\047HAVE_OPENSSL\047)==1andconf.get(\047HAVE_TPM2\047)==1") {
                                    skip = 1
                                    next
                                  }
                                  line = $0
                                  sub(/conf\.get\(\047ENABLE_BOOTLOADER\047\) *== *1 *&& */, "", line)
                                  sub(/ *&& *conf\.get\(\047ENABLE_BOOTLOADER\047\) *== *1/, "", line)
                                  sub(/conf\.get\(\047ENABLE_BOOTLOADER\047\) *!= *1 *&& */, "", line)
                                  sub(/ *&& *conf\.get\(\047ENABLE_BOOTLOADER\047\) *!= *1/, "", line)
                                  sub(/conf\.get\(\047ENABLE_BOOTLOADER\047\) *!= *1 *or */, "", line)
                                  sub(/ *or *conf\.get\(\047ENABLE_BOOTLOADER\047\) *!= *1/, "", line)
                                  sub(/conf\.get\(\047ENABLE_BOOTLOADER\047\) *== *1 *or */, "", line)
                                  sub(/ *or *conf\.get\(\047ENABLE_BOOTLOADER\047\) *== *1/, "", line)
                                  sub(/conf\.get\(\047ENABLE_BOOTLOADER\047\) *== *1 *and */, "", line)
                                  sub(/ *and *conf\.get\(\047ENABLE_BOOTLOADER\047\) *== *1/, "", line)
                                  if (line ~ /^[[:space:]]*if[[:space:]]*$/) next
                                  print line
                                }
                              ' src/tpm2-setup/meson.build > src/tpm2-setup/meson.build.userspace
                              mv src/tpm2-setup/meson.build.userspace src/tpm2-setup/meson.build
                              if ! grep -F -q "systemd-tpm2-setup" src/tpm2-setup/meson.build; then
                                echo "tpm2-setup meson.build lost systemd-tpm2-setup" >&2
                                exit 1
                              fi
                              if ! grep -F -q "HAVE_TPM2" src/tpm2-setup/meson.build; then
                                echo "tpm2-setup meson.build lost HAVE_TPM2" >&2
                                exit 1
                              fi
                              if grep -F -q "'ENABLE_BOOTLOADER'" src/tpm2-setup/meson.build; then
                                echo "tpm2-setup meson.build still gates on ENABLE_BOOTLOADER" >&2
                                exit 1
                              fi
                            fi
                            # sd-id128.c does not include linux/keyctl.h. The six
                            # KEY_ names it uses are -D flags on that one gcc
                            # command, not in NIX_CFLAGS_COMPILE. A global -D
                            # collides with the keyboard gperf table.
            '';
            # tools/meson.build files('gperf-protocol-names') is evaluated
            # at meson setup. systemd-minimal and systemd-minimal-libs
            # share this hook. Write the file here, after postPatch, so
            # setup sees it. Later subdir() misses are not this hook.
            preConfigure = (old.preConfigure or "") + ''
                            mkdir -p tools
                            # Meson runs this file as the gperf generator. A name list
                            # has no shebang, so the builder stops with missing #!.
                            cat > tools/gperf-protocol-names << 'GPERFNAMES'
              #!/bin/sh
              set -eu
              if [ "$#" -lt 3 ]; then
                echo "gperf-protocol-names: usage name prefix file" >&2
                exit 1
              fi
              name=$1
              prefix=$2
              file=$3
              shift 3
              printf '%s\n' '%{'
              printf '%s\n' '_Pragma("GCC diagnostic ignored \"-Wimplicit-fallthrough\"")'
              printf '%s\n' '#if __GNUC__ >= 15'
              printf '%s\n' '_Pragma("GCC diagnostic ignored \"-Wzero-as-null-pointer-constant\"")'
              printf '%s\n' '#endif'
              for inc in "$@"; do
                printf '#include %s\n' "$inc"
              done
              printf '%s\n' '%}'
              ${filesystemSetsGen}/bin/filesystem-sets-gen gperf-name-id "$name"
              printf '%s\n' '%null-strings'
              printf '%s\n' '%%'
              while IFS= read -r line || [ -n "$line" ]; do
                case "$line" in
                  *[![:space:]]*) ;;
                  *) continue ;;
                esac
                printf '%s, %s%s\n' "$line" "$prefix" "$line"
              done < "$file"
              GPERFNAMES
                            chmod 755 tools/gperf-protocol-names
                            if [ ! -s tools/gperf-protocol-names ]; then
                              echo "tools/gperf-protocol-names was not written" >&2
                              exit 1
                            fi
                            if ! head -n 1 tools/gperf-protocol-names | grep -q '^#!'; then
                              echo "gperf-protocol-names has no shebang" >&2
                              exit 1
                            fi
                            # src/shared/ethtool-link-modes is the generator meson files()
                            # reads. The release tarball does not contain that path.
                            # Install the shell generator. It calls the C preprocessor.
                            # Do not copy a script whose shebang is an interpreter.
                            mb=src/shared/meson.build
                            if [ -f "$mb" ]; then
                              mkdir -p src/shared
                              rm -f src/shared/ethtool-link-modes
                              cp ${ethtoolLinkModesSh} src/shared/ethtool-link-modes
                              chmod 755 src/shared/ethtool-link-modes
                            fi
                            # load-fragment-gperf.gperf is rendered from the upstream
                            # .gperf.in. gperf 3.3 rejects a blank keyword line that
                            # the renderer leaves. tools/gperf-no-empty-keyword already
                            # drops those lines and calls the real gperf. Meson finds
                            # gperf on PATH at setup, so the wrapper has to be the
                            # gperf on PATH before setup. There is no empty-file stub
                            # for this input.
                            if [ ! -x tools/gperf-no-empty-keyword ]; then
                              echo "gperf-no-empty-keyword is missing" >&2
                              exit 1
                            fi
                            mkdir -p "$NIX_BUILD_TOP/bin"
                            cp tools/gperf-no-empty-keyword "$NIX_BUILD_TOP/bin/gperf"
                            chmod 755 "$NIX_BUILD_TOP/bin/gperf"
                            # uapi is the first -isystem linux/ directory. The copy in
                            # override-first is the linux/keyctl.h these files see.
                            # sd-id128.c does not include linux/keyctl.h.
                            # exec-invoke.c includes sys/keyctl.h and uses the same
                            # six names. Match those two source paths only. Do not
                            # define these names for udev-builtin-keyboard.c. Do not
                            # put them in NIX_CFLAGS_COMPILE. Shell, not a C program.
                            # Skip $NIX_BUILD_TOP/bin. This hook is concatenated more
                            # than once, and a later pass would otherwise
                            # resolve gcc to the script written below.
                            real_gcc=
                            saved_ifs=$IFS
                            IFS=:
                            for dir in $PATH; do
                              case "$dir" in
                                "$NIX_BUILD_TOP"/bin) continue ;;
                              esac
                              if [ -n "$dir" ] && [ -x "$dir/gcc" ]; then
                                real_gcc=$dir/gcc
                                break
                              fi
                            done
                            IFS=$saved_ifs
                            if [ -z "$real_gcc" ]; then
                              echo "store gcc was not on PATH" >&2
                              exit 1
                            fi
                            case "$real_gcc" in
                              "$NIX_BUILD_TOP"/bin/*)
                                echo "gcc wrapper would exec the script" >&2
                                exit 1
                                ;;
                            esac
                            # Do not -D KEY_POS_* or key_serial_t. The copied
                            # override-first/linux/keyctl.h defines the typedef and
                            # the KEY_* macros. Predefining KEY_POS_VIEW takes
                            # the #else branch, which needs KEY_OTH_ALL from
                            # uapi, and uapi does not declare it. The exec
                            # target is the store gcc, never this script.
                            # ata_id links libsystemd-shared-260.so. systemd-analyze
                            # links that .so and libsystemd-core-260.so. Meson
                            # puts -fvisibility=hidden on the compile line, so
                            # those .so files keep parse_boolean, log_internal,
                            # and the other names local. The version script is
                            # already global:*. The last -fvisibility flag wins.
                            # Append -fvisibility=default only on -c lines.
                            # Do not append static archives. Do not drop
                            # -Wl,--no-undefined. No new C.
                            cat > "$NIX_BUILD_TOP/bin/gcc" << 'SDID128GCC'
              #!/bin/sh
              compile=0
              for arg in "$@"; do
                if [ "$arg" = "-c" ]; then
                  compile=1
                fi
              done
              if [ "$compile" -eq 1 ]; then
                set -- "$@" -fvisibility=default
              fi
              exec REAL_GCC "$@"
              SDID128GCC
                            awk -v real="$real_gcc" '{ gsub(/REAL_GCC/, real); print }' \
                              "$NIX_BUILD_TOP/bin/gcc" > "$NIX_BUILD_TOP/bin/gcc.path"
                            mv "$NIX_BUILD_TOP/bin/gcc.path" "$NIX_BUILD_TOP/bin/gcc"
                            chmod 755 "$NIX_BUILD_TOP/bin/gcc"
                            if ! head -n 1 "$NIX_BUILD_TOP/bin/gcc" | grep -q '^#!'; then
                              echo "sd-id128 gcc wrapper has no shebang" >&2
                              exit 1
                            fi
                            if ! grep -F -q "exec $real_gcc" "$NIX_BUILD_TOP/bin/gcc"; then
                              echo "gcc wrapper does not exec the store gcc" >&2
                              exit 1
                            fi
                            if grep -F -q "exec $NIX_BUILD_TOP/bin/gcc" "$NIX_BUILD_TOP/bin/gcc"; then
                              echo "gcc wrapper exec target is the script" >&2
                              exit 1
                            fi
                            if ! grep -F -q -- -fvisibility=default "$NIX_BUILD_TOP/bin/gcc"; then
                              echo "gcc wrapper does not append -fvisibility=default" >&2
                              exit 1
                            fi
                            case ":$PATH:" in
                              *":$NIX_BUILD_TOP/bin:"*) ;;
                              *) export PATH="$NIX_BUILD_TOP/bin:$PATH" ;;
                            esac
                            # systemd 260 dlopens these and the link uses --as-needed, so a
                            # plain buildInput never becomes DT_NEEDED. --no-as-needed
                            # keeps -lmount and -lseccomp on the link line. -rpath is
                            # the runtime search path for those sonames.
                            # libsystemd-shared-260.so is installed in $out/lib/systemd.
                            # systemd-cgtop needs that directory on RUNPATH. The same
                            # -rpath flag records it at link time.
                            # cc-wrapper prefixes -Wl, on each NIX_LDFLAGS word that
                            # is not -L/. A -Wl, word becomes -Wl,-Wl, and meson
                            # link tests fail. Write the linker flags bare.
                            mount_lib="${prev.lib.getLib prev.util-linuxMinimal}/lib"
                            seccomp_lib="${prev.lib.getLib prev.libseccomp}/lib"
                            if [ ! -e "$mount_lib/libmount.so.1" ]; then
                              echo "libmount.so.1 is missing" >&2
                              exit 1
                            fi
                            if [ ! -e "$seccomp_lib/libseccomp.so.2" ]; then
                              echo "libseccomp.so.2 is missing" >&2
                              exit 1
                            fi
                            export NIX_LDFLAGS="''${NIX_LDFLAGS:+$NIX_LDFLAGS }-L$mount_lib -L$seccomp_lib --no-as-needed -lmount -lseccomp --as-needed -rpath $mount_lib -rpath $seccomp_lib -rpath $out/lib/systemd"
            '';
            env = (old.env or { }) // {
              # libsystemd-shared-*.so is installed in $out/lib/systemd.
              # systemd uses __structuredAttrs, so this flag is exported
              # only from env. Append. Do not replace an existing value.
              # preConfigure adds the same -rpath again with mount and seccomp.
              NIX_LDFLAGS =
                (toString (old.env.NIX_LDFLAGS or old.NIX_LDFLAGS or ""))
                + " -rpath ${placeholder "out"}/lib/systemd";
              # Do not -D any KEY_ name here. Those are keyboard gperf
              # identifiers stored in an unsigned short, and a global
              # -D fails -Werror=overflow. The copied
              # override-first/linux/keyctl.h defines key_serial_t and the
              # KEY_* permission macros. Do not add a C function.
              NIX_CFLAGS_COMPILE_BEFORE =
                (toString (old.env.NIX_CFLAGS_COMPILE_BEFORE or old.NIX_CFLAGS_COMPILE_BEFORE or ""))
                + " -I ../src/include/override-first"
                + " -I ../src/include/override";
              NIX_CFLAGS_COMPILE =
                (toString (old.env.NIX_CFLAGS_COMPILE or old.NIX_CFLAGS_COMPILE or ""))
                + " -D_FILE_OFFSET_BITS=64"
                + " -DPROC_CGROUP_INIT_INO=CGROUP_NS_INIT_INO"
                + " -DPROC_PID_INIT_INO=PID_NS_INIT_INO"
                + " -DPROC_USER_INIT_INO=USER_NS_INIT_INO"
                + " -DPROC_UTS_INIT_INO=UTS_NS_INIT_INO"
                + " -DPROC_IPC_INIT_INO=IPC_NS_INIT_INO"
                + " -DPROC_TIME_INIT_INO=TIME_NS_INIT_INO"
                # -I is searched before -isystem. uapi linux/bpf_insn.h does
                # not define BPF_JMP_A. The override header does. A forced
                # -include of that header breaks meson compute_int. The
                # vendored header is copied to bpf-insn-next so include_next
                # finds it after the override directory. Do not -include
                # linux/bpf_insn.h. Do not -include linux/keyctl.h.
                # Do not add a C function.
                # override-first is not a meson -isystem directory, so this
                # -I is not dropped. It is the upstream fs.h, magic.h,
                # nsfs.h, and keyctl.h that define FILEID_KERNFS, GFS2_MAGIC,
                # FILEID_NSFS, and key_serial_t.
                + " -I ../src/include/override-first"
                + " -I ../src/include/override"
                + " -idirafter ../src/include/bpf-insn-next";
            };
            # systemd-minimal turns openssl and tpm2 off. The tpm2-setup
            # executable still lists HAVE_OPENSSL and HAVE_TPM2, so those
            # libraries have to be found or meson does not install the
            # binary. Bootloader stays disabled.
            # libmount and libseccomp are runtime inputs. systemd dlopens
            # libmount.so.1 and libseccomp.so.2. The dev outputs above are
            # only so meson can find the libraries when the features are enabled.
            buildInputs = (old.buildInputs or [ ]) ++ [
              prev.stdenv.cc.cc.lib
              final.openssl
              final.tpm2-tss
              (prev.lib.getLib prev.util-linuxMinimal)
              (prev.lib.getLib prev.libseccomp)
              (prev.lib.getLib final.kmod)
            ];
            # Meson install runs the installed systemd before postFixup.
            # That binary needs libmount.so.1. The loader does not search
            # the util-linux lib yet. LD_LIBRARY_PATH covers that script.
            # postFixup writes the permanent rpath.
            preInstall = (old.preInstall or "") + ''
              mount_lib="${prev.lib.getLib prev.util-linuxMinimal}/lib"
              seccomp_lib="${prev.lib.getLib prev.libseccomp}/lib"
              export LD_LIBRARY_PATH="$mount_lib:$seccomp_lib''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
            '';
            # Compile still needs the three relative include flags above.
            # Fixup runs another compiler after the build directory is done.
            # That compiler treats override/unistd.h include_next as an error
            # under -Werror=pedantic. Drop only those three flags here.
            # lib/systemd is on the link line above. Do not pass it through
            # appendRunpaths. Mount and seccomp rpaths stay in postFixup.
            preFixup = (old.preFixup or "") + ''
              strip_systemd_inc() {
                printf '%s\n' "$1" | sed \
                  -e 's/-I \.\.\/src\/include\/override-first//g' \
                  -e 's/-I \.\.\/src\/include\/override//g' \
                  -e 's/-idirafter \.\.\/src\/include\/bpf-insn-next//g'
              }
              export NIX_CFLAGS_COMPILE="$(strip_systemd_inc "$NIX_CFLAGS_COMPILE")"
              export NIX_CFLAGS_COMPILE_BEFORE="$(strip_systemd_inc "$NIX_CFLAGS_COMPILE_BEFORE")"
              # separateDebugInfo writes lib/debug/.build-id/*/*.source
              # during fixupOutput, after preFixup and before
              # noBrokenSymlinks. -e follows the link. Delete the link
              # when that target is missing. Keep it when the target
              # exists. Do not match a target basename.
              drop_dangling_debug_source() {
                root=$1
                if [ -z "$root" ] || [ ! -d "$root" ]; then
                  return 0
                fi
                find "$root" -type l -name '*.source' -print | while IFS= read -r link; do
                  case "$link" in
                    */lib/debug/*) ;;
                    *) continue ;;
                  esac
                  if [ -e "$link" ]; then
                    continue
                  fi
                  rm -f "$link"
                done
              }
              drop_dangling_debug_source_outputs() {
                name=
                root=
                for name in $(getAllOutputNames); do
                  root=''${!name}
                  drop_dangling_debug_source "$root"
                done
              }
              drop_dangling_debug_source_outputs
              fixupOutputHooks+=(drop_dangling_debug_source_outputs)
            '';
            # Link line above asks for DT_NEEDED. patchelf writes it again if
            # meson dropped --no-as-needed. The libs-only output has no pid1.
            postFixup = (old.postFixup or "") + ''
              mount_lib="${prev.lib.getLib prev.util-linuxMinimal}/lib"
              seccomp_lib="${prev.lib.getLib prev.libseccomp}/lib"
              if [ ! -e "$mount_lib/libmount.so.1" ]; then
                echo "libmount.so.1 is missing" >&2
                exit 1
              fi
              if [ ! -e "$seccomp_lib/libseccomp.so.2" ]; then
                echo "libseccomp.so.2 is missing" >&2
                exit 1
              fi
              # systemd-oomd NEEDs libatomic.so.1. Meson install_rpath does
              # not record the gcc lib directory, so the loader exits 127.
              atomic_lib="${prev.stdenv.cc.cc.lib}/lib"
              if [ ! -e "$atomic_lib/libatomic.so.1" ]; then
                echo "libatomic.so.1 is missing" >&2
                exit 1
              fi
              # stdenv already ran patchelf --shrink-rpath. This helper
              # sets RUNPATH for FDO dlopen notes and DT_NEEDED. It never
              # uses --add-rpath.
              surmount-systemd-dlopen-runpath \
                --root "$out" \
                --lib-dir "$out/lib" \
                --lib-dir "$out/lib/systemd" \
                ${libDirFlags} \
                --add-needed libmount.so.1 \
                --add-needed libseccomp.so.2 \
                --require-soname libkmod.so.2 \
                ${pamRequire}
            '';
            # switch-to-configuration build.rs reads
            # share/dbus-1/interfaces/org.freedesktop.systemd1.Manager.xml.
            # -Ddbus-interfaces-dir=no skipped that install. Keep a real
            # interfaces directory from upstream, or set this output when
            # upstream did not. The exporter stub does not write the XML.
            # postInstall writes it from the built systemd binary.
            # The mail host does not need systemd PKCS#11. p11-kit-1
            # requires libffi.pc, and that file is not in this build.
            # The bootloader option name is bootloader. enabled makes
            # meson.build:1890 require the python module elftools, so
            # this build keeps -Dbootloader=disabled. The real
            # systemd-tpm2-setup binary is built by dropping that gate
            # in src/tpm2-setup/meson.build. openssl and tpm2 stay on so
            # HAVE_OPENSSL and HAVE_TPM2 are 1.
            mesonFlags =
              let
                kept = builtins.filter (
                  flag:
                  flag != "-Dp11kit=enabled"
                  && flag != "-Dbootloader=enabled"
                  && flag != "-Dbootloader=disabled"
                  && flag != "-Ddbus-interfaces-dir=no"
                  && flag != "-Dopenssl=enabled"
                  && flag != "-Dopenssl=disabled"
                  && flag != "-Dtpm2=enabled"
                  && flag != "-Dtpm2=disabled"
                  && flag != "-Dlibmount=enabled"
                  && flag != "-Dlibmount=disabled"
                  && flag != "-Dlibmount=auto"
                  && flag != "-Dseccomp=enabled"
                  && flag != "-Dseccomp=disabled"
                  && flag != "-Dseccomp=auto"
                ) (old.mesonFlags or [ ]);
                hasDbusInterfaces = builtins.any (flag: prev.lib.hasPrefix "-Ddbus-interfaces-dir=" flag) kept;
              in
              kept
              ++ [
                "-Dp11kit=disabled"
                "-Dbootloader=disabled"
                "-Dopenssl=enabled"
                "-Dtpm2=enabled"
                # Feature name is libmount. enabled requires mount.pc.
                "-Dlibmount=enabled"
                # Feature name is seccomp. That option links libseccomp.
                # There is no -Dlibseccomp option in systemd 260.
                "-Dseccomp=enabled"
                # udevadm install_rpath is pkglibdir ($out/lib/systemd) when
                # this is true. Meson keeps that path and drops other -rpath
                # words. false clears install_rpath. This is an existing
                # meson option, not a meson.build body.
                "-Dlink-udev-shared=true"
              ]
              ++ prev.lib.optionals (!hasDbusInterfaces) [
                "-Ddbus-interfaces-dir=${placeholder "out"}/share/dbus-1/interfaces"
              ];
            # initrd-units copies this example unit and fails if it is absent.
            # The mail host does not start TPM2 setup from the initrd.
            postInstall = (old.postInstall or "") + ''
                          tpm2_unit="$out/example/systemd/system/systemd-tpm2-setup-early.service"
                          if [ ! -e "$tpm2_unit" ]; then
                            mkdir -p "$(dirname "$tpm2_unit")"
                            cat > "$tpm2_unit" << 'EOF'
              [Unit]
              Description=Early TPM2 setup is not installed on this host
              DefaultDependencies=no

              [Service]
              Type=oneshot
              RemainAfterExit=yes
              ExecStart=/bin/sh -c "exit 0"
              EOF
                          fi
                          # withBootloader is false, so system-units does not
                          # copy systemd-boot example units. withTpm2Units stays
                          # the value this package already computed, so these
                          # four files are still required. Meson skips them when
                          # ENABLE_BOOTLOADER is 0. Copy the existing source
                          # units. Do not pass -Dbootloader=enabled.
                          # Do not assign src. separateDebugInfo indexes that
                          # Nix path as the debug source. A relative .in path
                          # becomes a dangling .source link. The rendered
                          # unit name is dest_name. The .in template is not
                          # installed.
                          copy_skipped_unit() {
                            src_name=$1
                            dest_name=$2
                            dest="$out/example/systemd/system/$dest_name"
                            if [ -e "$dest" ]; then
                              return 0
                            fi
                            unit_src=
                            for dir in units ../units; do
                              if [ -f "$dir/$src_name" ]; then
                                unit_src=$dir/$src_name
                                break
                              fi
                            done
                            if [ -z "$unit_src" ]; then
                              echo "unit source $src_name is missing" >&2
                              exit 1
                            fi
                            mkdir -p "$(dirname "$dest")"
                            sed "s|{{LIBEXECDIR}}|$out/lib/systemd|g" "$unit_src" > "$dest"
                            if [ ! -s "$dest" ]; then
                              echo "unit $dest_name was not written" >&2
                              exit 1
                            fi
                            if grep -F -q '{{LIBEXECDIR}}' "$dest"; then
                              echo "unit $dest_name still has a libexec template" >&2
                              exit 1
                            fi
                          }
                          copy_skipped_unit "systemd-pcrlock@.service.in" "systemd-pcrlock@.service"
                          copy_skipped_unit "systemd-pcrlock.socket" "systemd-pcrlock.socket"
                          copy_skipped_unit "systemd-tpm2-clear.service.in" "systemd-tpm2-clear.service"
                          copy_skipped_unit "systemd-tpm2-setup.service.in" "systemd-tpm2-setup.service"
                          # Do not copy systemd-boot-random-seed.service.
                          # The mail host uses grub. That unit is not installed
                          # when the bootloader option is disabled, and a debug
                          # .source link for it points at a missing file.
                          # The bootloader option stays disabled. tpm2-setup is built
                          # without that gate, so this path is the real binary.
                          # A symlink whose target is missing makes initrd copy fail.
                          # Copy through a symlink that has a real target. Do not write
                          # a fake helper and do not delete the helper.
                          make_real() {
                            path=$1
                            label=$2
                            if [ ! -e "$path" ] && [ ! -L "$path" ]; then
                              echo "$label is not installed" >&2
                              exit 1
                            fi
                            if [ -L "$path" ]; then
                              if [ ! -f "$path" ]; then
                                echo "$label symlink has no target" >&2
                                exit 1
                              fi
                              cp -L "$path" "$path.real"
                              rm -f "$path"
                              mv "$path.real" "$path"
                              chmod 755 "$path"
                            fi
                            if [ ! -f "$path" ] || [ -L "$path" ]; then
                              echo "$label is not a regular file" >&2
                              exit 1
                            fi
                          }
                          if [ -e "$out/lib/systemd/systemd" ]; then
                            make_real "$out/lib/systemd/systemd-tpm2-setup" "systemd-tpm2-setup"
                            make_real "$out/lib/systemd/system-generators/systemd-tpm2-generator" "systemd-tpm2-generator"
                            intf="$out/share/dbus-1/interfaces"
                            mkdir -p "$intf"
                            extract_bus_xml() {
                              exe=$1
                              if [ ! -e "$exe" ]; then
                                return 0
                              fi
                              LD_LIBRARY_PATH="$out/lib:$out/lib/systemd''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" \
                                "$exe" --bus-introspect list \
                                | awk 'NF >= 2 { print $2 }' > "$NIX_BUILD_TOP/bus-names"
                              while IFS= read -r name; do
                                if [ -z "$name" ]; then
                                  continue
                                fi
                                LD_LIBRARY_PATH="$out/lib:$out/lib/systemd''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" \
                                  "$exe" --bus-introspect "$name" > "$intf/$name.xml"
                                if [ ! -s "$intf/$name.xml" ]; then
                                  echo "empty dbus interface $name" >&2
                                  exit 1
                                fi
                              done < "$NIX_BUILD_TOP/bus-names"
                            }
                            extract_bus_xml "$out/lib/systemd/systemd"
                            extract_bus_xml "$out/lib/systemd/systemd-logind"
                            if [ ! -s "$intf/org.freedesktop.systemd1.Manager.xml" ]; then
                              echo "org.freedesktop.systemd1.Manager.xml was not written" >&2
                              exit 1
                            fi
                            if [ -e "$out/lib/systemd/systemd-logind" ] \
                              && [ ! -s "$intf/org.freedesktop.login1.Manager.xml" ]; then
                              echo "org.freedesktop.login1.Manager.xml was not written" >&2
                              exit 1
                            fi
                          fi
            '';
            # -Dbootloader=disabled does not install systemd-boot example
            # units. NixOS copies systemd-boot-random-seed.service when
            # passthru.withBootloader stays true. The mail host uses grub.
            # Keep withTpm2Units as this package already computed it.
            # Do not pass -Dbootloader=enabled.
            passthru = (old.passthru or { }) // {
              withBootloader = false;
            };
          }
        );

      # Upstream minijinja-cli release tarball (static PIE), so the
      # derivation lists no cargo and no patchelf hook. nixpkgs builds the
      # CLI from source; that build's cargo input is the interpreter closure.
      # 3.1.0 (2026-11-07) checked 2026-12-10: same CLI flags as 2.20.0;
      # 2.22.0 prints false/true as False/True and 3.0 changed // and %,
      # but no systemd template rendered here prints a zero define or uses
      # // (DEFAULT_USER_TIMEOUT_SEC*4//3 is rewritten in postPatch).
      # https://github.com/mitsuhiko/minijinja/blob/main/CHANGELOG.md
      # (accessed: 2026-12-10).
      minijinjaCli = prev.stdenvNoCC.mkDerivation {
        pname = "minijinja";
        version = "3.1.0";
        src = prev.fetchurl {
          url = "https://github.com/mitsuhiko/minijinja/releases/download/3.1.0/minijinja-cli-x86_64-unknown-linux-musl.tar.xz";
          sha256 = "0943h4may1frxlqvgaf7idrc2py82sln531l3vhs9dy3gnhibf4l";
        };
        sourceRoot = "minijinja-cli-x86_64-unknown-linux-musl";
        dontConfigure = true;
        dontBuild = true;
        installPhase = ''
          mkdir -p "$out/bin"
          install -m 0555 minijinja-cli "$out/bin/minijinja-cli"
          test -x "$out/bin/minijinja-cli"
        '';
      };
    in
    {
      # Upstream 2.36.0 binary tarball. Not nix-cli. Not nix-everything.
      # nix-daemon stays a symlink to nix. The mail host and the
      # remote builder use pkgs.nix/bin/nix-daemon. The loader is
      # final.glibc, which the mail-vps list sets to 2.44.
      # libgcc_s.so.1 is copied from prev.gcc16.cc.lib (gcc-16.2.0-lib).
      # stdenv.cc.cc.lib on this channel is gcc 15.3.0.
      nix = import ./nix-boehmgc-install.nix final (
        final.callPackage ./packages/nix-upstream-binary.nix {
          glibc = final.glibc;
          gccLib = prev.gcc16.cc.lib;
        }
      );

      # nixpkgs all-packages.nix binds systemdMinimal to systemd.override
      # and systemdLibs to systemdMinimal.override. That name is the
      # final fixed point (with pkgs). makeOverridable re-applies this
      # overrideAttrs on .override, so appending the patch again applies
      # the same hunk twice. One append on systemd is the only call.
      systemd = systemdDropJinja prev.systemd;
      switch-to-configuration-ng = import ./switch-to-configuration-swap-borrow.nix { inherit prev; };

      # update-mime-database is linked to libstdc++.so.6 and does not
      # record the gcc library directory. systemd lists that directory
      # as a build input so the link records libatomic. Use the same
      # library here. g++ still finds libstdc++ on its built-in path and
      # does not record an rpath. --add-rpath can leave DT_RPATH beside
      # an existing DT_RUNPATH, and the loader ignores DT_RPATH then.
      # Append the same -rpath the build input would add, then set the
      # installed program's RUNPATH to that directory.
      shared-mime-info = prev.shared-mime-info.overrideAttrs (old: {
        buildInputs = (old.buildInputs or [ ]) ++ [ prev.stdenv.cc.cc.lib ];
        nativeBuildInputs = (old.nativeBuildInputs or [ ]) ++ [ prev.patchelf ];
        mesonFlags = import ./shared-mime-info-build-tests.nix old;
        preConfigure = (old.preConfigure or "") + ''
          cxx_lib="${prev.stdenv.cc.cc.lib}/lib"
          if [ ! -e "$cxx_lib/libstdc++.so.6" ]; then
            echo "gcc libstdc++ is missing" >&2
            exit 1
          fi
          export NIX_LDFLAGS="''${NIX_LDFLAGS:+$NIX_LDFLAGS }-L$cxx_lib -rpath $cxx_lib"
        '';
        postFixup = (old.postFixup or "") + ''
          mime_bin="$out/bin/update-mime-database"
          cxx_lib="${prev.stdenv.cc.cc.lib}/lib"
          if [ ! -e "$cxx_lib/libstdc++.so.6" ]; then
            echo "gcc libstdc++ is missing" >&2
            exit 1
          fi
          if [ ! -f "$mime_bin" ]; then
            echo "update-mime-database was not installed" >&2
            exit 1
          fi
          if [ -L "$mime_bin" ]; then
            mime_bin=$(readlink -f "$mime_bin")
          fi
          got=$(patchelf --print-rpath "$mime_bin")
          case ":$got:" in
            *":$cxx_lib:"*) new_rpath=$got ;;
            *)
              if [ -n "$got" ]; then
                new_rpath="$got:$cxx_lib"
              else
                new_rpath="$cxx_lib"
              fi
              ;;
          esac
          patchelf --set-rpath "$new_rpath" "$mime_bin"
          got=$(patchelf --print-rpath "$mime_bin")
          case ":$got:" in
            *":$cxx_lib:"*) ;;
            *)
              echo "update-mime-database rpath is missing libstdc++" >&2
              exit 1
              ;;
          esac
        '';
      });

      # The release tarball already contains the generated headers.
      # The meson file still looks up an interpreter to regenerate them.
      # Copy the headers and compile those files.
      # p11-kit source is fetchFromGitHub (source.drv). This overlay sits
      # earlier than the rust wrap. final.fetchFromGitHub uses overlay
      # fetchgit.git = final.gitMinimal (rustSupport off, rustc 1.101.0).
      # Do not src.override { git } (fetchgit result has no git formal).
      # Do not add a second gitMinimal =.
      "p11-kit" = (prev."p11-kit".override {
        fetchFromGitHub = final.fetchFromGitHub;
      }).overrideAttrs (old: {
        postPatch = (old.postPatch or "") + ''
          tar -xJf ${
            prev.fetchurl {
              url = "https://github.com/p11-glue/p11-kit/releases/download/0.26.2/p11-kit-0.26.2.tar.xz";
              hash = "sha256-Cf2fRNpIE6MUHnPV589wCOVmDQQF8T1WwV4dqdzs+Cg=";
            }
          } -C "$NIX_BUILD_TOP"
          kit="$NIX_BUILD_TOP/p11-kit-0.26.2/p11-kit"
          for h in \
            virtual-ffi-generated.h \
            virtual-fixed-wrappers.h \
            virtual-fixed-closures.h \
            virtual-stack-generated.h \
            virtual-base-generated.h \
            proxy-generated.h
          do
            cp "$kit/$h" p11-kit/"$h"
          done
          patch -p1 -i ${./packages/p11-kit-pregenerated.patch}
        '';
        # checkPhase asks ninja for meson-test-prereq. The muon build does
        # not emit that target. A phony target lets the check start.
        preCheck = (old.preCheck or "") + ''
          for ninja in build.ninja build/build.ninja; do
            if [ -f "$ninja" ] && ! grep -q '^build meson-test-prereq:' "$ninja"; then
              printf 'build meson-test-prereq: phony\n' >> "$ninja"
            fi
          done
        '';
      });
    }
    // (import ./discarded-qualifiers-overlay.nix final prev)
    // (import ./libcap-without-go-overlay.nix final prev)
    // (import ./libpsl-without-python-overlay.nix final prev)
    // (import ./pixman-check-overlay.nix final prev)
    // (import ./protobuf-check-overlay.nix final prev)
    // (import ./bind-check-overlay.nix final prev)
    // (import ./eternal-terminal-check-overlay.nix final prev)
    // (import ./sqlite-walsetlk-check-overlay.nix final prev)
    # sshguard 2.6.0: expect timeout 1 plus sleep 1 plus sshg-blocker
    # -p 1 races test-sshg-blocker 4. Keep doCheck true. Do not skip
    # the 13-test suite.
    // (import ./sshguard-check-overlay.nix final prev)
    # cargo-llvm-cov keeps doCheck true and skips only issue520 and
    # real1 (fixture-only on rustc 1.101.0 / Cargo v2).
    // (import ./cargo-llvm-cov-check-overlay.nix final prev)
    # btop 1.4.8: wait_idle so a paused terminal cout flush does not
    # count toward the 30s runner stall (aristocratos/btop commit 66f4335e).
    // (import ./btop-paused-terminal-overlay.nix final prev);

  # nixos-26.05 firewall-nftables.nix puts pkgs.nixos-firewall-tool on
  # systemPackages when the firewall backend is nftables. Do not call the
  # upstream package. Its doCheck reads ShellCheck's compiler, and that
  # evaluates GHC. The firewall-tool check was the remaining Haskell edge
  # after nixfmt-rs replaced Haskell nixfmt. This script is the replacement.
  # nftables and the firewall stay enabled. Referencing ghc, haskellPackages,
  # haskell.compiler, hadrian, ShellCheck, shellcheck, python, python3,
  # python3Minimal, or pythonPackages throws, the same way ghc throws.
  # pandas, pip, dbus-python, and json-schema-for-humans throw too.
  # There is no renamed interpreter. This script does not build the
  # upstream firewall tool.
  refuse = what: throw "mail-host eval refuses ${what}";

  # Temporary open/show/reset helper. nft and iptables come from PATH at
  # runtime (nftables is already a system package when that backend is on).
  # No check phase and no upstream package.
  firewallToolScript = ''
    set -euo pipefail

    if [[ -e /etc/systemd/system/firewall.service ]]; then
      BACKEND=iptables
    elif [[ -e /etc/systemd/system/nftables.service ]]; then
      BACKEND=nftables
    else
      echo "nixos-firewall-tool: cannot detect firewall backend" >&2
      exit 1
    fi

    ip46tables() {
      iptables -w "$@"
      ip6tables -w "$@"
    }

    show_help() {
      echo "nixos-firewall-tool

    A tool to temporarily manipulate the NixOS firewall

    Open TCP port:
      nixos-firewall-tool open tcp 8888

    Open UDP port:
      nixos-firewall-tool open udp 51820

    Show all firewall rules:
      nixos-firewall-tool show

    Reset firewall configuration to system settings:
      nixos-firewall-tool reset"
    }

    if [[ -z ''${1+x} ]]; then
      show_help
      exit 1
    fi

    case $1 in
      "open")
        if [[ -z ''${2+x} ]] || [[ -z ''${3+x} ]]; then
          show_help
          exit 1
        fi
        protocol="$2"
        port="$3"
        case $BACKEND in
          iptables)
            ip46tables -I nixos-fw -p "$protocol" --dport "$port" -j nixos-fw-accept
            ;;
          nftables)
            nft add element inet nixos-fw "temp-ports" "{ $protocol . $port }"
            ;;
        esac
        ;;
      "show")
        case $BACKEND in
          iptables)
            ip46tables --numeric --list nixos-fw
            ;;
          nftables)
            nft list table inet nixos-fw
            ;;
        esac
        ;;
      "reset")
        case $BACKEND in
          iptables)
            systemctl restart firewall.service
            ;;
          nftables)
            nft flush set inet nixos-fw "temp-ports"
            ;;
        esac
        ;;
      -h|--help|help)
        show_help
        exit 0
        ;;
      *)
        show_help
        exit 1
        ;;
    esac
  '';

  noHaskellOverlay =
    final: prev:
    let
      lib = prev.lib;
      # Same nixpkgs-rust pin as flake.nix (rev 90fcc98f) for
      # wrapRustcWith and non-compiler attrs. Unoverlaid rustc.version
      # is 1.100.1. Compilers are official dist 1.101.0 wrapRustcWith.
      # Do not put rustc back on hydra 1.100.1. The mail host must not
      # compile channel rustc 1.99.1. Do not import
      # nix/horizon-substitutable-cargo.nix or nix/crane-rust.nix here.
      mailHostRust = import ./mail-host-rust.nix {
        system = prev.stdenv.hostPlatform.system;
      };
      rustc-unwrapped = mailHostRust.callPackage ./official-dist-rustc-1.101.0.nix { };
      rustc = mailHostRust.callPackage ./official-dist-rustc-1.101.0-cmake-path.nix {
        rustc = mailHostRust.wrapRustcWith { inherit rustc-unwrapped; };
      };
      # mailHostRust.callPackage, not prev.callPackage: dest-eval pin
      # identity is mail-host-rust plus horizon wrapRustcWith. prev is
      # the host channel and would mint unpinned 1.101.0 .drv hashes.
      cargo = mailHostRust.callPackage ./official-dist-cargo-1.101.0.nix { };
      # switch-to-configuration-ng takes this clippy. Nested callPackage of
      # official-dist rustc minted a separate rustc-1.101.0 .drv. Redirect
      # that lookup to wrap rustc-unwrapped so clippy rustlib is wrap 1.101.0.
      # wrapRustcWith has no lib/rustlib; rustc-unwrapped does.
      clippy = mailHostRust.callPackage ./official-dist-clippy-1.101.0.nix {
        callPackage =
          path: args:
          if builtins.baseNameOf (toString path) == "official-dist-rustc-1.101.0.nix" then
            rustc-unwrapped
          else
            mailHostRust.callPackage path args;
      };
      rustfmt = mailHostRust.callPackage ./official-dist-rustfmt-1.101.0.nix { };
      rustc-wrapper = rustc;
      # git-minimal (nix-prefetch-git / cargo-auditable vendor) closed over
      # rustc-wrapper-1.100.1. Same rust pin as overlay git.
      gitMinimal = prev.gitMinimal.override {
        pythonSupport = false;
        rustSupport = false;
        inherit rustc cargo;
      };
      # Hyphen attr if present. Vendor-staging / nix-prefetch-git-26.11 still
      # closed over unpinned git-minimal (srq3p946) when only gitMinimal was
      # overlaid. Force the hyphen name onto overlay gitMinimal (y5a851df).
      git-minimal = gitMinimal;
      # Overlay cargo-auditable onto wrapRustcWith 1.101.0. Dest
      # cargo-auditable byjl37mg is host-channel rustc-wrapper-1.99.1.
      # package.nix has no rustc formal; rustPlatform is
      # makeRustPlatform { inherit (buildPackages) rustc; }. Inherit wrap
      # rustc 1.101.0 and overlay gitMinimal through buildPackages. Do
      # not inherit (mailHostRust) cargo-auditable. Do not call
      # fetchCargoTarball (removed in 25.05). Vendor-staging used
      # mailHostRust.rustPlatform git-minimal (srq3p946); overlay that
      # rustPlatform's gitMinimal and cargo-auditable.
      # package.nix has makeRustPlatform and buildPackages, not
      # rustPlatform (unexpected argument). prev.cargo-auditable.override
      # { rustPlatform = rustPlatformMail } throws. Equivalent: rebuild
      # host-channel cargo-auditable with wrap rustc 1.101.0 so dest
      # does not keep byjl37mg (gfv4aiwg rustc-1.99.1). Pass overlay
      # nix-prefetch-git (git and nativeBuildInputs = final.gitMinimal).
      # Do not pass hyphen git-minimal into fetchCargoVendor. Do not
      # call fetchCargoTarball. wrapMakeRustPlatform defaults to this
      # overlay cargo-auditable so wasm-bindgen-cli does not close over
      # byjl37mg. Own wrap passes mailHostRust.cargo-auditable so that
      # default does not recurse.
      cargo-auditable = prev.cargo-auditable.override {
        makeRustPlatform =
          args:
          wrapMakeRustPlatform nix-prefetch-git mailHostRust.makeRustPlatform (
            args
            // {
              cargo-auditable = args.cargo-auditable or mailHostRust.cargo-auditable;
            }
          );
        buildPackages = prev.buildPackages // {
          inherit
            rustc
            cargo
            rustc-unwrapped
            gitMinimal
            fetchgit
            nix-prefetch-git
            ;
          git-minimal = gitMinimal;
          rustc-wrapper = rustc;
          rustPlatform = wrapMakeRustPlatform nix-prefetch-git mailHostRust.makeRustPlatform {
            inherit rustc cargo;
            cargo-auditable = mailHostRust.cargo-auditable;
          };
        };
      };
      cargo-auditable-cargo-wrapper = mailHostRust.rustPackages.cargo-auditable-cargo-wrapper.override {
        inherit cargo cargo-auditable;
      };
      # fetch-cargo-vendor calls nix-prefetch-git.override { git = gitMinimal; }.
      # inherit gitMinimal on fetchCargoVendor left vendor-staging on
      # git-minimal srq3p946 (mailHostRust rustc-wrapper-1.100.1). Overlay
      # nix-prefetch-git.git and nativeBuildInputs onto overlay gitMinimal.
      # Formal is git. Do not copy unpinned git-minimal. Do not call
      # fetchCargoTarball. One gitMinimal = binding above.
      overlayNixPrefetchGit =
        prefetchGit:
        let
          dropGit =
            p:
            (p.pname or "") != "git" && !lib.hasPrefix "git-minimal" (p.name or "");
          overlaid =
            (prefetchGit.override {
              git = final.gitMinimal;
            }).overrideAttrs
              (old: {
                nativeBuildInputs = [ final.gitMinimal ]
                ++ builtins.filter dropGit (old.nativeBuildInputs or [ ]);
                buildInputs = [ final.gitMinimal ]
                ++ builtins.filter dropGit (old.buildInputs or [ ]);
              });
        in
        overlaid
        // {
          # fetch-cargo-vendor.nix does nix-prefetch-git.override {
          # git = gitMinimal; git-lfs = null }. That re-override dropped
          # overrideAttrs and left vendor-staging on unoverlaid
          # git-minimal (srq3p946). Keep final.gitMinimal through
          # .override. One gitMinimal = binding above.
          override =
            args:
            overlayNixPrefetchGit (
              prefetchGit.override (
                args
                // {
                  git = final.gitMinimal;
                }
              )
            );
        };
      nix-prefetch-git = overlayNixPrefetchGit prev.nix-prefetch-git;
      nix-prefetch-gitMailHost = overlayNixPrefetchGit mailHostRust.nix-prefetch-git;
      # Dest remaining rustc-wrapper-1.99.1 via sbsigntool-0.9.5 was
      # fetchgit FOD named sbsigntools using unoverlaid git-minimal
      # (dk15nhg8). fetchgit is lib.makeOverridable of
      # extendMkDerivation. prev.fetchgit.override { git } is the
      # fetcher (url/rev) override, not callPackage git, so
      # nativeBuildInputs stayed dk15nhg8. Re-callPackage so git is
      # final.gitMinimal (rustSupport off, wrap 1.101.0). One
      # gitMinimal = binding above.
      fetchgit = prev.callPackage (prev.path + "/pkgs/build-support/fetchgit") {
        git = final.gitMinimal;
      };
      # p11-kit src is fetchFromGitHub (source.drv). fetchFromGitHub is
      # also makeOverridable, so .override { inherit fetchgit } did not
      # retarget inner fetchgit. Re-callPackage with overlay fetchgit.
      # Formal is fetchgit. One gitMinimal = binding above.
      fetchFromGitHubOverlay = prev.callPackage (prev.path + "/pkgs/build-support/fetchgithub") {
        inherit fetchgit;
      };
      # Dest remaining rustc-wrapper-1.99.1 via p11-kit-0.26.5 was
      # fetchFromGitHub source.drv pjsf2qp5 using unoverlaid git-minimal
      # (dk15nhg8). pinsOverlay already has header overrideAttrs. Do not
      # .override p11-kit here: .override drops those headers. fetchFromGitHub
      # is also makeOverridable, so src.override { fetchgit } does not
      # retarget inner fetchgit nativeBuildInputs (same miss as prev.fetchgit.override
      # { git }). Rebind src nativeBuildInputs onto overlay gitMinimal
      # (rustSupport off, wrap 1.101.0). One gitMinimal = binding above.
      p11kitOverlaid = prev."p11-kit".overrideAttrs (old: {
        src = old.src.overrideAttrs (srcOld: {
          nativeBuildInputs = [ gitMinimal ]
            ++ builtins.filter (
              p: (p.pname or "") != "git" && !lib.hasPrefix "git-minimal" (p.name or "")
            ) (srcOld.nativeBuildInputs or [ ]);
        });
      });
      # pinsOverlay systemd is systemdDropJinja prev.systemd, so it
      # keeps unoverlaid p11-kit (0.26.5 source.drv pjsf2qp5,
      # git-minimal dk15nhg8, rustc-wrapper-1.99.1). Overlaying
      # pkgs."p11-kit" does not rebuild systemd. .override the
      # p11-kit formal onto overlay gitMinimal (rustSupport off,
      # wrap 1.101.0). mesonFlags from systemdDropJinja stay.
      systemdOverlaid = prev.systemd.override {
        "p11-kit" = p11kitOverlaid;
      };
      # Overlay systemdOverlaid keeps systemdDropJinja mesonFlags,
      # including -Dbootloader=disabled, so lib/systemd/boot/efi is
      # absent. lzbt-systemd integration setup_toplevel copies
      # linuxx64.efi.stub from TEST_SYSTEMD. Join overlay systemd
      # (p11-kit wrap) with the same cache.nixos.org systemd 262.2
      # NAR pin as hosts/surmount-2/configuration.nix. Do not pass
      # -Dbootloader=enabled. Do not rebuild systemd meson. Do not
      # assign this to overlay pkgs.systemd (PID 1 stays overlay).
      systemdEfiFromNar =
        let
          upstreamSystemdNar = prev.fetchurl {
            url = "https://cache.nixos.org/nar/0r5h1g7zm0kaymd4rc60vkyd7i1j9hzdpvw0dzp7c5ysgq009y02.nar.zst";
            hash = "sha256-PxsNrPZh8alKSIIS9eYzq7ynLm60RKBGxEYGyBS0Iq0=";
          };
        in
        prev.runCommand "systemd-262.2-boot-efi" { nativeBuildInputs = [ prev.zstd ]; } ''
          zstd -d -c ${upstreamSystemdNar} | ${prev.nix}/bin/nix-store --restore unpacked
          efi=unpacked/lib/systemd/boot/efi
          for f in systemd-bootx64.efi linuxx64.efi.stub addonx64.efi.stub; do
            if [ ! -s "$efi/$f" ]; then
              echo "$f missing or empty in the upstream systemd NAR" >&2
              exit 1
            fi
          done
          mkdir -p "$out"
          cp -a "$efi" "$out/efi"
        '';
      systemdOverlaidWithUkiStub = prev.symlinkJoin {
        name = "${systemdOverlaid.name}-uki-stub";
        paths = [ systemdOverlaid ];
        postBuild = ''
          mkdir -p $out/lib/systemd/boot/efi
          cp -a ${systemdEfiFromNar}/efi/. $out/lib/systemd/boot/efi/
        '';
      };
      # Dest remaining rustc-wrapper-1.99.1 via stalwart-mail-1.3.2
      # aws-lc-5.15.0-go-modules: buildGoModule (module.nix) takes
      # gitMinimal as a formal and puts it on go-modules
      # nativeBuildInputs. Overlaying pkgs.gitMinimal does not retarget
      # prev.buildGoModule. Overlay that formal.
      buildGoModule = prev.buildGoModule.override {
        inherit gitMinimal;
      };
      # prev.aws-lc closed over unoverlaid buildGoModule. Override.
      aws-lc = prev.aws-lc.override {
        inherit buildGoModule;
      };
      # makeRustPlatform fetchCargoVendor is
      # buildPackages.callPackage fetch-cargo-vendor.nix, closed over
      # mailHostRust.gitMinimal (rustc-wrapper-1.100.1). Overlay gitMinimal
      # on pkgs does not retarget that. Inherit the wrap-1.101.0 gitMinimal
      # (one binding above: prev.gitMinimal.override inherit rustc cargo)
      # and overlay nix-prefetch-git so vendor-staging sees wrap 1.101.0 /
      # rustSupport off. Do not assign gitMinimal = final.gitMinimal (second
      # binding; dest-eval mixed inherit and override). fetch-cargo-vendor.nix
      # then does nix-prefetch-git.override { git = gitMinimal; git-lfs = null; }.
      # cargo-auditable package.nix uses cargoHash (fetchCargoVendor).
      # importCargoLock uses fetchgit, not nix-prefetch-git.
      # 25.05: do not call fetchCargoTarball (throw attr).
      # Do not rebind python3 (overlay python3 is refuse).
      # mailHostRust.makeRustPlatform is makeScopeWithSplicing'. Shallow
      # .override on spliced fetchCargoVendor left vendor-staging on
      # unpinned git-minimal (srq3p946). callPackage fetch-cargo-vendor.nix
      # from mailHostRust (python3 stays that set; overlay python3 is refuse)
      # with overlay gitMinimal and overlay nix-prefetch-git.
      # fetch-cargo-vendor.nix formals are gitMinimal (90fcc98f). Do not
      # pass git-minimal into that callPackage (unexpected argument).
      # Keep git-minimal = gitMinimal on overlay attrsets only.
      wrapMakeRustPlatform =
        prefetchGit: mk: args:
        let
          rp = mk args;
          fetchCargoVendor =
            mailHostRust.callPackage (mailHostRust.path + "/pkgs/build-support/rust/fetch-cargo-vendor.nix")
              {
                cargo = args.cargo or cargo;
                inherit gitMinimal;
                # Overlay nix-prefetch-git.git and nativeBuildInputs.
                # Do not pass git-minimal (unexpected argument). Do not
                # call fetchCargoTarball. One gitMinimal = binding above.
                nix-prefetch-git = overlayNixPrefetchGit prefetchGit;
              };
          # callPackage build-rust-package so cargoHash vendor-staging
          # uses overlay fetchCargoVendor. rp.buildRustPackage.override
          # on spliced makeScope left mailHostRust.gitMinimal (srq3p946).
          # Do not call fetchCargoTarball (removed in 25.05).
          buildRustPackage =
            mailHostRust.callPackage (mailHostRust.path + "/pkgs/build-support/rust/build-rust-package")
              {
                inherit fetchCargoVendor;
                rustc = args.rustc or rustc;
                cargo = args.cargo or cargo;
                cargo-auditable = args.cargo-auditable or cargo-auditable;
                inherit (rp)
                  importCargoLock
                  cargoBuildHook
                  cargoCheckHook
                  cargoInstallHook
                  cargoNextestHook
                  cargoSetupHook
                  ;
                stdenv = args.stdenv or mailHostRust.stdenv;
                buildPackages = mailHostRust.buildPackages // {
                  inherit gitMinimal fetchgit;
                  git-minimal = gitMinimal;
                  nix-prefetch-git = overlayNixPrefetchGit prefetchGit;
                  rustc = args.rustc or rustc;
                  cargo = args.cargo or cargo;
                  cargo-auditable = args.cargo-auditable or cargo-auditable;
                  # build-rust-package uses
                  # buildPackages.cargo-auditable-cargo-wrapper.override
                  # { inherit cargo cargo-auditable }. Default is overlay
                  # cargo-auditable (wasm-bindgen-cli leftover byjl37mg
                  # was mailHostRust.cargo-auditable). cargo-auditable's
                  # own wrap passes mailHostRust.cargo-auditable so this
                  # default does not recurse. rustPlatformMail also
                  # inherit overlay cargo-auditable.
                  cargo-auditable-cargo-wrapper =
                    mailHostRust.rustPackages.cargo-auditable-cargo-wrapper.override {
                      cargo = args.cargo or cargo;
                      cargo-auditable = args.cargo-auditable or cargo-auditable;
                    };
                };
              };
        in
        rp
        // {
          inherit fetchCargoVendor gitMinimal fetchgit buildRustPackage;
          git-minimal = gitMinimal;
          nix-prefetch-git = overlayNixPrefetchGit prefetchGit;
        };
      # rustPlatform compilers are official dist 1.101.0 wrapRustcWith plus
      # official dist cargo 1.101.0 plus overlaid cargo-auditable.
      # makeRustPlatform comes from mailHostRust so fetch-cargo-vendor
      # python3 does not return from the host-channel throw. Do not
      # assign mailHostRust.rustPlatform (that is rustc-wrapper-1.100.1).
      # Dest leftover 1786q0bk / srq3p946 was nix-prefetch-gitMailHost
      # (mailHostRust rustc-wrapper-1.100.1). Use overlay nix-prefetch-git
      # like rustPlatformMailBase so vendor-staging sees wrap 1.101.0.
      rustPlatform = wrapMakeRustPlatform nix-prefetch-git mailHostRust.makeRustPlatform {
        inherit rustc cargo cargo-auditable;
      };
      # fetchCargoVendor interpolates python3 via writers.writePython3Bin
      # (fetch-cargo-vendor-util). prev.makeRustPlatform callPackage uses
      # final.buildPackages.python3, which throws. Shallow-replacing
      # fetchCargoVendor does not update buildRustPackage (tokei
      # cargoHash). qemu-ga/mkPkgsBare makeRustPlatform binds python3
      # from that set. Compilers stay official dist 1.101.0. Do not
      # assign mailHostRust.rustPlatform. Do not rebind writePython3
      # or writePython3Bin.
      rustPlatformMailBase =
        wrapMakeRustPlatform nix-prefetch-git (prev.surmountQemuGaSrc or mailHostRust).makeRustPlatform
          {
            inherit rustc cargo cargo-auditable;
          };
      # linux -> kmodigest -> cargo-nextest-0.9.151 closed over
      # rustc-wrapper-1.99.1. Rebuild on rustPlatformMailBase (wrap
      # 1.101.0). Let-bind like mdbook so buildPackages inherit is in
      # scope. Use rustPlatformMailBase so cargoNextestHook can take
      # this cargo-nextest without a cycle.
      cargo-nextest = prev.cargo-nextest.override {
        rustPlatform = rustPlatformMailBase;
      };
      cargoNextestHookMail = rustPlatformMailBase.cargoNextestHook.overrideAttrs (_old: {
        propagatedBuildInputs = [ cargo-nextest ];
      });
      rustPlatformMail = rustPlatformMailBase // {
        cargoNextestHook = cargoNextestHookMail;
        buildRustPackage = rustPlatformMailBase.buildRustPackage.override {
          cargoNextestHook = cargoNextestHookMail;
          fetchCargoVendor = rustPlatformMailBase.fetchCargoVendor;
          cargo-auditable = cargo-auditable;
        };
      };
      # Dest remaining rustc-wrapper-1.99.1 via splora-web-trunk-0.1.0 was
      # wasm-bindgen-cli-0.2.130 on cargo-auditable byjl37mg (host-channel
      # rustc-wrapper-1.99.1). Retarget onto rustPlatformMail (wrap 1.101.0).
      # nixpkgs pkgs/build-support/wasm-bindgen-cli takes rustPlatform, not
      # cargo-auditable (unexpected argument). Overlay cargo-auditable is
      # already on rustPlatformMail.buildRustPackage. Local pin 0.2.130
      # (nix/packages/wasm-bindgen-cli.nix). Channel is 0.2.121 / 0.2.126.
      # Do not call fetchCargoTarball.
      wasm-bindgen-cli = mailHostRust.callPackage ./packages/wasm-bindgen-cli.nix {
        rustPlatform = rustPlatformMail;
        buildWasmBindgenCli =
          mailHostRust.callPackage (mailHostRust.path + "/pkgs/build-support/wasm-bindgen-cli")
            {
              rustPlatform = rustPlatformMail;
            };
      };
      # qemu-ga copies srcPkgs.qemu.ga. qemu-11.1.2 closed over
      # rutabaga_gfx-0.1.6 on channel rustc-wrapper-1.99.1. Rebuild
      # rutabaga_gfx on rustPlatformMail (wrap 1.101.0). Overlay
      # rustc/cargo so cargoSetupHook is wrap 1.101.0.
      rutabaga_gfx = (prev.surmountQemuGaSrc or prev).rutabaga_gfx.override {
        inherit rustc cargo;
        rustPlatform = rustPlatformMail;
      };
      # qemu-ga wrap-gapps-hook closed over librsvg-2.63.4 on
      # rustc-wrapper-1.99.1 (dfr7qpqz). Overlay librsvg onto wrap
      # 1.101.0. librsvg package.nix takes rustc, cargo-c,
      # cargo-auditable-cargo-wrapper, rustPlatform. No cargo formal.
      # Keep python3Packages from surmountQemuGaSrc (overlay python3
      # is refuse). cargo-c nativeBuildInputs is wrap 1.101.0.
      cargo-c = (prev.surmountQemuGaSrc or prev).cargo-c.override {
        rustPlatform = rustPlatformMail;
      };
      librsvg = (prev.surmountQemuGaSrc or prev).librsvg.override {
        inherit rustc cargo-c cargo-auditable-cargo-wrapper;
        rustPlatform = rustPlatformMail;
      };
      wrapGAppsHook3 = (prev.surmountQemuGaSrc or prev).wrapGAppsHook3.override {
        inherit librsvg;
      };
      # qemu-ga -> qemu -> spice -> gst-plugins-base -> gstreamer closed
      # over rustc-wrapper-1.99.1 (dest drv ghxf9kcg). Overlay gstreamer
      # onto wrap 1.101.0. gstreamer core takes rustc (ptp-helper), not
      # rustPlatform. Do not pass rustPlatform (unexpected argument).
      # qemu.override { inherit pipewire; } is not enough: spice still
      # closed over unoverlaid gst-plugins-base. Overlay spice onto
      # overlay gst_all_1 and pass spice into qemu.ga.
      # pipewire takes gst_all_1 (gstreamer + gst-plugins-base). Rebuild
      # gst-plugins-base so it does not keep unoverlaid gstreamer.
      # Keep python3 from surmountQemuGaSrc (overlay python3 is refuse).
      gst_all_1 =
        let
          srcGst = (prev.surmountQemuGaSrc or prev).gst_all_1;
          gstreamer' = srcGst.gstreamer.override { inherit rustc; };
        in
        srcGst
        // {
          gstreamer = gstreamer';
          gst-plugins-base = srcGst.gst-plugins-base.override {
            gstreamer = gstreamer';
          };
        };
      gstreamer = gst_all_1.gstreamer;
      pipewire = (prev.surmountQemuGaSrc or prev).pipewire.override {
        inherit gst_all_1;
      };
      spice = (prev.surmountQemuGaSrc or prev).spice.override {
        inherit gst_all_1;
      };
      # linux uses buildPackages.kmodigest. prev.buildPackages.kmodigest
      # closed over channel rustPlatform cargo-nextest (rustc-wrapper-1.99.1).
      kmodigest = prev.kmodigest.override {
        rustPlatform = rustPlatformMail;
      };
      # Dest remaining rustc-wrapper-1.99.1 via sbsigntool-0.9.5 was
      # fetchgit FOD named sbsigntools using unoverlaid git-minimal
      # (dk15nhg8). sbsigntool package.nix takes fetchgit, not
      # gitMinimal. Overlay pkgs.fetchgit.git is overlay gitMinimal.
      # PIN_SAVED sbsigntool inherit did not retarget dest
      # pkgs.lzbt-systemd, which closed over unoverlaid sbsigntool.
      sbsigntool = prev.sbsigntool.override {
        inherit fetchgit;
      };
      sbsigntools =
        if prev ? sbsigntools then
          prev.sbsigntools.override {
            inherit fetchgit;
          }
        else
          sbsigntool;
      # Dest remaining rustc-wrapper-1.99.1 via stalwart-mail-1.3.2:
      # callPackage auto-fills rustPlatform, so T6 version 1.3.2 is a
      # source build. Wrap rustPlatformMail (1.101.0). prev.stalwart-mail
      # closed over unoverlaid aws-lc (go-modules git-minimal dk15nhg8).
      # Pass overlay aws-lc. Do not edit nix/packages/stalwart-mail.nix.
      # Live 1.2.4 stays untouched.
      stalwart-mail = prev.stalwart-mail.override {
        rustPlatform = rustPlatformMail;
        inherit aws-lc;
      };
      # Dest remaining dk15nhg8 rustc-wrapper-1.99.1 was
      # boot.lanzaboote.package = pkgs.lzbt-systemd (not pkgs.lzbt).
      # Overlay lzbt-systemd onto overlay sbsigntool so PATH wrap is
      # overlay gitMinimal, and onto wrapRustcWith 1.101.0 rustc/cargo
      # like gitMinimal. Bind pkgs.lzbt to that same derivation.
      # lzbt-systemd-deps direct refs include surmount-rust (crane
      # overrideToolchain), not a rustc basename. Pass wrap rustc,
      # official-dist cargo, and wrap 1.101.0 unwrapped so that join
      # is wrapRustcWith 1.101.0. Do not import crane-rust.nix here.
      # Empty surmountOverlay (mail-vps-rustc-floor-pinned-drv) has
      # no lzbt-systemd.
      lzbtSystemdOverlay =
        if prev ? lzbt-systemd then
          prev.lzbt-systemd.override {
            inherit sbsigntool rustc cargo rustc-unwrapped;
            # Crane callPackage closed over mkPkgsBare systemd
            # (p11-kit 0.26.5 fetchFromGitHub, git-minimal
            # dk15nhg8, rustc-wrapper-1.99.1). Overlay systemdOverlaid
            # has no lib/systemd/boot (meson -Dbootloader=disabled).
            # Pass the UKI-stub join so TEST_SYSTEMD has
            # linuxx64.efi.stub, addonx64.efi.stub, and
            # systemd-bootx64.efi. Overlay pkgs.systemd stays
            # systemdOverlaid.
            systemd = systemdOverlaidWithUkiStub;
            pkgsRust = prev // {
              inherit
                rustc
                cargo
                rustc-unwrapped
                rustc-wrapper
                clippy
                rustfmt
                gitMinimal
                ;
              git-minimal = gitMinimal;
              wrapRustcWith = mailHostRust.wrapRustcWith;
            };
          }
        else
          null;
      lzbt =
        if lzbtSystemdOverlay != null then
          lzbtSystemdOverlay
        else if prev ? lzbt then
          prev.lzbt.override {
            rustPlatform = rustPlatformMail;
          }
        else
          null;
      rustPackagesMail = prev.rustPackages // {
        inherit
          rustc
          cargo
          rustc-unwrapped
          rustc-wrapper
          rustfmt
          clippy
          cargo-auditable
          cargo-auditable-cargo-wrapper
          cargo-nextest
          ;
        rustPlatform = rustPlatformMail;
        buildRustPackage = rustPlatformMail.buildRustPackage;
      };
      # rust-lang/mdBook 7a8d704 (Fix new cargo/clippy lints): workspace
      # member inherit of [lints]. cargo 1.101.0 missing_lints_inheritance
      # otherwise pollutes failing_preprocessor and nop_preprocessor stderr.
      mdbook =
        (prev.mdbook.override {
          rustPlatform = rustPlatformMail;
        }).overrideAttrs
          (old: {
            patches = (old.patches or [ ]) ++ [
              ./patches/mdbook-remove-emphasis-workspace-lints.patch
            ];
          });
      # Empty store path for the shellcheck compiler flag only.
      # docutils, sphinx, itstool, xonsh, and systemtap do not
      # receive it. It is not a Python interpreter and it is not a
      # Python package set. No callPackage formal named python,
      # python3, python3Minimal, pythonPackages, or python3Packages
      # receives it. mkDerivation deletes a dependency whose name
      # is empty-directory. That name is not a package the mail
      # host keeps.
      slotDrv = prev.emptyDirectory;
      forbiddenMarks = [
        "python"
        "Python"
        "ghc"
        "hadrian"
        "haskell"
        "Haskell"
        "shellcheck"
        "ShellCheck"
        "pandoc"
      ];
      textMarked =
        text: builtins.isString text && builtins.any (mark: lib.hasInfix mark text) forbiddenMarks;
      # Do not read outPath here. Forcing it re-enters mkDerivation
      # while that derivation's own dependency list is still being
      # scrubbed. Match the empty directory by its name, and match
      # forbidden interpreters by name or pname. tryEval the dep
      # before name or pname. A failed tryEval is forbidden and is
      # not rethrown.
      isForbiddenDep =
        dep:
        let
          tried = builtins.tryEval dep;
        in
        if !tried.success then
          true
        else if tried.value == null then
          true
        else if !builtins.isAttrs tried.value then
          false
        else
          let
            name = tried.value.name or "";
            pname = tried.value.pname or "";
          in
          textMarked name || textMarked pname || name == "empty-directory" || pname == "empty-directory";
      scrubList =
        xs:
        if !builtins.isList xs then
          xs
        else
          builtins.filter (dep: !isForbiddenDep dep) (
            # tryEval before isList. A throwing element is an empty
            # contribution and is not rethrown. A success keeps the
            # isList branch on the successful value.
            lib.concatMap (
              dep:
              let
                tried = builtins.tryEval dep;
              in
              if !tried.success then
                [ ]
              else if builtins.isList tried.value then
                tried.value
              else
                [ tried.value ]
            ) xs
          );
      # Formal dependency arguments of stdenv.mkDerivation. The key
      # list is constant. A key list that depends on finalAttrs makes
      # mkDerivation recurse forever.
      edgeNames = [
        "buildInputs"
        "nativeBuildInputs"
        "propagatedBuildInputs"
        "propagatedNativeBuildInputs"
        "checkInputs"
        "nativeCheckInputs"
        "installCheckInputs"
        "nativeInstallCheckInputs"
        "depsBuildBuild"
        "depsBuildBuildPropagated"
        "depsBuildTarget"
        "depsBuildTargetPropagated"
        "depsHostHost"
        "depsHostHostPropagated"
        "depsTargetTarget"
        "depsTargetTargetPropagated"
      ];
      scrubAttrs = attrs: attrs // lib.genAttrs edgeNames (name: scrubList (attrs.${name} or [ ]));
      wrapMk =
        mk: fnOrAttrs:
        mk (
          finalAttrs:
          let
            raw = if builtins.isFunction fnOrAttrs then fnOrAttrs finalAttrs else fnOrAttrs;
          in
          scrubAttrs raw
        );
      # prev.stdenv.mkDerivation, not final.stdenv. The package set
      # keeps prev.stdenv. This wrapper is only for callScope.
      stdenvFiltered = prev.stdenv // {
        mkDerivation = wrapMk prev.stdenv.mkDerivation;
      };
      stdenvNoCCFiltered = prev.stdenvNoCC // {
        mkDerivation = wrapMk prev.stdenvNoCC.mkDerivation;
      };
      # Not a Python interpreter. callPackage does not receive this
      # value under python, python3, python3Minimal, pythonPackages,
      # or python3Packages. The scrub still drops a dependency named
      # empty-directory.
      slot = slotDrv;
      # writeShellApplication reads shellcheck-minimal.compiler on
      # pkgsBuildHost. The top-level ShellCheck attr still throws.
      # bootstrapAvailable false skips that compiler. This value is
      # not a Haskell or Python derivation.
      shellcheckFake = slot // {
        compiler = {
          bootstrapAvailable = false;
        };
      };
      # docutils, sphinx, itstool, systemtap, systemtap-sdt, and
      # xonsh are not in this scope. callPackage must not receive
      # emptyDirectory under those names. glib, libtiff, and shadow
      # drop the docutils, sphinx, and itstool formals below.
      interpreterShadow = {
        shellcheck = shellcheckFake;
        shellcheck-minimal = shellcheckFake;
        ShellCheck = shellcheckFake;
      };
      # pkgs/by-name/gl/glib/package.nix at nixpkgs f684076 takes
      # docutils and lists it in nativeBuildInputs. Drop that
      # formal. The inner expression passes refuse, not the python
      # application and not emptyDirectory.
      glibExpr = import (prev.path + "/pkgs/by-name/gl/glib/package.nix");
      glibNoDocutils = lib.setFunctionArgs (args: glibExpr (args // { docutils = refuse "docutils"; })) (
        builtins.removeAttrs (builtins.functionArgs glibExpr) [ "docutils" ]
      );
      # pkgs/by-name/li/libtiff/package.nix lists sphinx in
      # nativeBuildInputs. Same formal drop as glib's docutils.
      libtiffExpr = import (prev.path + "/pkgs/by-name/li/libtiff/package.nix");
      libtiffNoSphinx = lib.setFunctionArgs (args: libtiffExpr (args // { sphinx = refuse "sphinx"; })) (
        builtins.removeAttrs (builtins.functionArgs libtiffExpr) [ "sphinx" ]
      );
      # pkgs/by-name/sh/shadow/package.nix lists itstool in
      # nativeBuildInputs. The itstool package reads python3.
      # Same formal drop. Do not add itstool.
      shadowExpr = import (prev.path + "/pkgs/by-name/sh/shadow/package.nix");
      shadowNoItstool = lib.setFunctionArgs (args: shadowExpr (args // { itstool = refuse "itstool"; })) (
        builtins.removeAttrs (builtins.functionArgs shadowExpr) [ "itstool" ]
      );
      # Previous-stage compiler. final.stdenv.cc.nativeTools recurses
      # in all-packages.nix. callScope must not read that stdenv.
      # No extra cc binding. stdenvFiltered is the whole value.
      stdenvForCall = stdenvFiltered;
      callScope =
        final
        // interpreterShadow
        // {
          stdenv = stdenvForCall;
          stdenvNoCC = stdenvNoCCFiltered;
          pkgs =
            final
            // interpreterShadow
            // {
              stdenv = stdenvForCall;
              stdenvNoCC = stdenvNoCCFiltered;
            };
        };

    in
    {
      # Top-level names. callPackage looks these up on final, so
      # overriding rustc alone would leave rustPlatform on 1.99.1.
      # rustc is wrapRustcWith (derivation name rustc-wrapper-1.101.0).
      # nixpkgs has no rustc-wrapper attr; assign it so lookups get
      # 1.101.0. Do not overwrite wrapRustcWith (the wrapper function).
      inherit
        rustc
        cargo
        rustc-unwrapped
        rustc-wrapper
        rustfmt
        clippy
        cargo-auditable
        cargo-auditable-cargo-wrapper
        rutabaga_gfx
        cargo-c
        librsvg
        wrapGAppsHook3
        gitMinimal
        nix-prefetch-git
        fetchgit
        buildGoModule
        aws-lc
        sbsigntool
        sbsigntools
        stalwart-mail
        gst_all_1
        gstreamer
        pipewire
        spice
        wasm-bindgen-cli
        ;
      git-minimal = gitMinimal;
      fetchFromGitHub = fetchFromGitHubOverlay;
      "p11-kit" = p11kitOverlaid;
      systemd = systemdOverlaid;
      # p11-kit src retarget is overrideAttrs (not .override) so pinsOverlay
      # headers stay. Do not .override p11-kit here: .override drops those
      # headers. One gitMinimal = binding above. Do not add a second
      # gitMinimal =. systemd .override { p11-kit } keeps systemdDropJinja.
      fetchCargoVendor = rustPlatformMail.fetchCargoVendor;
      rustPlatform = rustPlatformMail;
      buildRustPackage = rustPlatformMail.buildRustPackage;
      rustPackages = rustPackagesMail;
      # NativeBuildInputs look up rustc on buildPackages. Shallow merge
      # rust 1.101.0 only. Do not replace the rest of buildPackages.
      # clippy, rustfmt, and rustPackages must ride along so packages
      # that do not own a toolchain file still pick up the pin.
      buildPackages = prev.buildPackages // {
        inherit
          rustc
          cargo
          rustc-unwrapped
          rustc-wrapper
          clippy
          rustfmt
          cargo-auditable
          cargo-auditable-cargo-wrapper
          mdbook
          cargo-nextest
          gitMinimal
          nix-prefetch-git
          fetchgit
          buildGoModule
          aws-lc
          sbsigntool
          sbsigntools
          stalwart-mail
          cargo-c
          librsvg
          wrapGAppsHook3
          gst_all_1
          gstreamer
          pipewire
          spice
          wasm-bindgen-cli
          ;
        git-minimal = gitMinimal;
        fetchFromGitHub = fetchFromGitHubOverlay;
        "p11-kit" = p11kitOverlaid;
        systemd = systemdOverlaid;
        fetchCargoVendor = rustPlatformMail.fetchCargoVendor;
        rustPlatform = rustPlatformMail;
        rustPackages = rustPackagesMail;
        buildRustPackage = rustPlatformMail.buildRustPackage;
      };
      # mdbook builds with overlay rustc 1.101.0. Do not set doCheck=false.
      inherit mdbook cargo-nextest;
      # buildRustPackage puts 1.101.0 rustc/cargo in nativeBuildInputs
      # only. dest-eval inspects .rustc, .cargo, and passthru.rustc.
      # Keep the swap-borrow postPatch from prev. Rebuild on rustPlatformMail
      # so auditable-cargo uses overlaid cargo-auditable (wrap 1.101.0),
      # not cargo-auditable-0.7.7 on rustc-wrapper-1.100.1.
      # pkgs/by-name/sw/switch-to-configuration-ng/package.nix takes
      # rustPlatform and clippy, not rustc or cargo (unexpected argument).
      switch-to-configuration-ng =
        (prev.switch-to-configuration-ng.override {
          inherit clippy;
          rustPlatform = rustPlatformMail;
        }).overrideAttrs
          (old: {
            passthru = (old.passthru or { }) // {
              inherit rustc cargo;
            };
          });
      libpsl = prev.libpsl.overrideAttrs (
        old:
        let
          # The 0.23.3 release tarball already ships src/suffixes_dafsa.h,
          # tests/psl.dafsa, and tests/psl_ascii.dafsa. configure.ac calls
          # AM_PATH_PYTHON only inside the missing-file test. Do not fetch
          # an older tarball. Do not delete that call. Do not run the
          # generator.
          # Same script in postPatch and preAutoreconf.
          pslNoGtkDoc = (old.postPatch or "") + ''
            awk '
              BEGIN { skip = 0 }
              /^m4_ifdef\(\[GTK_DOC_CHECK\]/ || /^m4_ifdef\(\[GTK_DOC_USE_LIBTOOL\]/ {
                if ($0 ~ /\]\)[[:space:]]*$/) {
                  next
                }
                skip = 1
                next
              }
              skip && /^\]\)/ { skip = 0; next }
              skip { next }
              { print }
            ' configure.ac > configure.ac.new
            mv configure.ac.new configure.ac
            if grep -F GTK_DOC_CHECK configure.ac >/dev/null; then
              echo "GTK_DOC_CHECK still present in configure.ac" >&2
              exit 1
            fi
            if ! grep -F "AM_CONDITIONAL([ENABLE_GTK_DOC]" configure.ac >/dev/null; then
              printf "\nAM_CONDITIONAL([ENABLE_GTK_DOC], [false])\n" >> configure.ac
            fi
            for cond in GTK_DOC_USE_LIBTOOL GTK_DOC_BUILD_HTML GTK_DOC_BUILD_PDF HAVE_GTK_DOC; do
              if ! grep -F "AM_CONDITIONAL([$cond]" configure.ac >/dev/null; then
                printf '\nAM_CONDITIONAL([%s], [false])\n' "$cond" >> configure.ac
              fi
            done
            patch_one() {
              src="$1"
              if [ ! -f "$src" ]; then
                return 0
              fi
              # Drop generator recipes. The 0.23.3 tarball already ships
              # the header and the DAFSA blobs. Do not copy an older
              # header over them. Do not run psl-make-dafsa. Do not author
              # the header.
              awk '
                /\$\(PYTHON\)/ { next }
                /psl-make-dafsa/ { next }
                /^bin_SCRIPTS[[:space:]]*=[[:space:]]*psl-make-dafsa[[:space:]]*$/ { next }
                /^suffixes_dafsa\.h:/ { next }
                /^psl\.dafsa:/ { next }
                /^psl_ascii\.dafsa:/ { next }
                { print }
              ' "$src" > "$src.new"
              mv "$src.new" "$src"
            }
            if [ ! -f src/Makefile.am ]; then
              echo "src/Makefile.am missing" >&2
              exit 1
            fi
            patch_one src/Makefile.am
            patch_one src/Makefile.in
            patch_one tests/Makefile.am
            patch_one tests/Makefile.in
            if grep -F '$(PYTHON)' src/Makefile.am >/dev/null; then
              echo "PYTHON token still present in src/Makefile.am" >&2
              exit 1
            fi
            if [ -f tests/Makefile.am ] && grep -F '$(PYTHON)' tests/Makefile.am >/dev/null; then
              echo "PYTHON token still present in tests/Makefile.am" >&2
              exit 1
            fi
            if ! grep -F kDafsa src/suffixes_dafsa.h >/dev/null; then
              echo "shipped suffixes_dafsa.h has no kDafsa symbol" >&2
              exit 1
            fi
            if ! test -s tests/psl.dafsa || ! test -s tests/psl_ascii.dafsa; then
              echo "shipped DAFSA blobs are empty" >&2
              exit 1
            fi
            # gtkdoc-scan is not on the mail host. The docs makefile is only
            # entered from SUBDIRS += docs/libpsl. Drop those lines and leave
            # the gtk-doc.make include in place, because that include is what
            # initializes EXTRA_DIST before the += lines. The C library and
            # the psl tool stay. Do not add gtk-doc.
            if [ -f Makefile.am ]; then
              awk '
                /^[[:space:]]*SUBDIRS[[:space:]]*\+=[[:space:]]*docs\/libpsl[[:space:]]*$/ { next }
                { print }
              ' Makefile.am > Makefile.am.nodocs
              mv Makefile.am.nodocs Makefile.am
            fi
          '';
        in
        {
          # Autoconf 2.72 runs $GTKDOCIZE --copy. true exits 0.
          # Do not add gtk-doc.
          # preAutoreconf runs inside autoreconfPhase, before gtkdocize.
          GTKDOCIZE = "true";
          # nixpkgs libpsl lists gtk-doc in nativeBuildInputs. The mail host
          # does not install that doc tool. The C library and the psl tool stay.
          nativeBuildInputs = builtins.filter (
            dep:
            let
              name = dep.name or "";
              pname = dep.pname or "";
            in
            !(prev.lib.hasInfix "gtk-doc" name || prev.lib.hasInfix "gtk-doc" pname)
          ) (old.nativeBuildInputs or [ ]);
          configureFlags = [ ];
          doCheck = false;
          preAutoreconf = pslNoGtkDoc;
          postPatch = pslNoGtkDoc;
          # The generator script is not installed. Upstream still deletes it,
          # and a missing path makes that rm fail the build. The library and
          # the psl tool stay.
          postInstall = ''
            rm -f "$out/bin/psl-make-dafsa"
            rm -f "$out/share/man/man1"/psl-make-dafsa*
          '';
        }
      );
      # Published Mozilla CA bundle from curl.se. The NixOS PKI
      # module calls pkgs.cacert.override with blacklist,
      # extraCertificateFiles, and extraCertificateStrings. A plain
      # derivation has no override attribute. This binding is
      # overridable. A certificate is dropped only when its
      # mk-ca-bundle heading is an exact blacklist name. The five
      # outputs still come from that published PEM.
      # curl.se cacert.pem, Mozilla data as of Thu Dec 3
      # 04:12:02 2026 GMT, 113 certificates, 189475 bytes (re-read
      # 2026-12-10; the pinned hash below is this bundle).
      # nix32: 04igzz0g6jw09lsqv31m0q4zrn8ydwx7x549hm5sck93kwhsamp3
      # sha256sum: e356a5219f234da64b8589947e3a6f1ed9fc0906358c8d354d804bf3c0ff2f12
      cacert = lib.makeOverridable (
        {
          blacklist ? [ ],
          extraCertificateFiles ? [ ],
          extraCertificateStrings ? [ ],
        }:
        let
          publishedBundle = prev.fetchurl {
            url = "https://curl.se/ca/cacert.pem";
            # Quoted vendor recapture got START=2026-12-08T19:19:58Z
            # END=2026-12-08T21:55:02Z EXIT=1. Do not invent a hash.
            sha256 = "sha256-41alIZ8jTaZLhYmUfjpvHtn8CQY1jI01TYBL88D/LxI=";
          };
          blocklist = prev.writeText "cacert-blocklist.txt" (lib.concatStringsSep "\n" blacklist + "\n");
          extraBundle = prev.writeText "cacert-extra-certificates-bundle.crt" (
            lib.concatStringsSep "\n\n" extraCertificateStrings + "\n"
          );
        in
        prev.stdenvNoCC.mkDerivation {
          pname = "nss-cacert";
          version = "3.131.1";

          dontUnpack = true;
          dontConfigure = true;

          outputs = [
            "out"
            "unbundled"
            "p11kit"
            "hashed"
          ];

          nativeBuildInputs = [ prev.openssl.bin ];

          # Split the published PEM into the files the stock
          # installPhase copies. This is not a certdata parser.
          buildPhase = ''
            runHook preBuild
            cp ${publishedBundle} ca-bundle.crt
            ${
              if blacklist == [ ] then
                ""
              else
                ''
                  blocklist=${blocklist}
                  : > ca-bundle.filtered
                  : > ca-preamble.txt
                  certname=""
                  skip=0
                  in_cert=0
                  kept=0
                  removed=0
                  while IFS= read -r line || [ -n "$line" ]; do
                    if [ "$in_cert" -eq 0 ]; then
                      case "$line" in
                        "-----BEGIN CERTIFICATE-----"|"-----BEGIN TRUSTED CERTIFICATE-----")
                          skip=0
                          if [ -n "$certname" ]; then
                            while IFS= read -r item || [ -n "$item" ]; do
                              if [ -n "$item" ] && [ "$item" = "$certname" ]; then
                                skip=1
                              fi
                            done < "$blocklist"
                          fi
                          in_cert=1
                          if [ "$skip" -eq 0 ]; then
                            cat ca-preamble.txt >> ca-bundle.filtered
                            printf '%s\n' "$line" >> ca-bundle.filtered
                            kept=$((kept + 1))
                          else
                            removed=$((removed + 1))
                          fi
                          : > ca-preamble.txt
                          certname=""
                          ;;
                        *)
                          if [ -n "$line" ]; then
                            fc=$(printf '%s' "$line" | cut -c1 || true)
                            if [ "$fc" != "#" ] && [ "$fc" != "=" ]; then
                              certname=$line
                            fi
                          fi
                          printf '%s\n' "$line" >> ca-preamble.txt
                          ;;
                      esac
                    else
                      if [ "$skip" -eq 0 ]; then
                        printf '%s\n' "$line" >> ca-bundle.filtered
                      fi
                      case "$line" in
                        "-----END CERTIFICATE-----"|"-----END TRUSTED CERTIFICATE-----")
                          in_cert=0
                          skip=0
                          ;;
                      esac
                    fi
                  done < ca-bundle.crt
                  if [ "$kept" -lt 1 ]; then
                    echo "blacklist removed every certificate" >&2
                    exit 1
                  fi
                  if [ "$removed" -gt 0 ]; then
                    mv ca-bundle.filtered ca-bundle.crt
                  else
                    rm -f ca-bundle.filtered
                  fi
                  rm -f ca-preamble.txt
                ''
            }
            ${
              if extraCertificateStrings == [ ] then
                ""
              else
                ''
                  printf '\n' >> ca-bundle.crt
                  cat ${extraBundle} >> ca-bundle.crt
                ''
            }
            ${
              if extraCertificateFiles == [ ] then
                ""
              else
                ''
                  for extra in ${lib.escapeShellArgs extraCertificateFiles}; do
                    printf '\n' >> ca-bundle.crt
                    cat "$extra" >> ca-bundle.crt
                  done
                ''
            }
            cp ca-bundle.crt ca-no-trust-rules-bundle.crt
            bundle=ca-bundle.crt
            mkdir -p unbundled
            n=0
            infile=""
            while IFS= read -r line || [ -n "$line" ]; do
              case "$line" in
                "-----BEGIN CERTIFICATE-----")
                  n=$((n + 1))
                  infile=$(printf 'unbundled/cert-%04d.crt' "$n")
                  printf '%s\n' "$line" > "$infile"
                  ;;
                "-----END CERTIFICATE-----")
                  if [ -n "$infile" ]; then
                    printf '%s\n' "$line" >> "$infile"
                    infile=""
                  fi
                  ;;
                *)
                  if [ -n "$infile" ]; then
                    printf '%s\n' "$line" >> "$infile"
                  fi
                  ;;
              esac
            done < "$bundle"
            if [ "$n" -lt 1 ]; then
              echo "published CA bundle contained no certificates" >&2
              exit 1
            fi
            mkdir -p hashed
            cp unbundled/*.crt hashed/
            openssl rehash hashed
            {
              printf '%s\n' "# published Mozilla CA bundle"
              m=0
              pin=""
              while IFS= read -r line || [ -n "$line" ]; do
                case "$line" in
                  "-----BEGIN CERTIFICATE-----")
                    m=$((m + 1))
                    printf '%s\n' "[p11-kit-object-v1]"
                    printf 'label: "published-ca-%04d"\n' "$m"
                    printf '%s\n' "modifiable: false"
                    printf '%s\n' "trusted: true"
                    printf '\n'
                    printf '%s\n' "$line"
                    pin=1
                    ;;
                  "-----END CERTIFICATE-----")
                    printf '%s\n' "$line"
                    printf '\n'
                    pin=""
                    ;;
                  *)
                    if [ -n "$pin" ]; then
                      printf '%s\n' "$line"
                    fi
                    ;;
                esac
              done < "$bundle"
            } > ca-bundle.trust.p11-kit
            if [ ! -s ca-bundle.trust.p11-kit ]; then
              echo "p11-kit output is empty" >&2
              exit 1
            fi
            runHook postBuild
          '';

          installPhase = ''
            runHook preInstall
            install -D -t "$out/etc/ssl/certs" ca-bundle.crt
            install -D -t "$out/etc/ssl/certs" ca-no-trust-rules-bundle.crt
            install -D -t "$p11kit/etc/ssl/trust-source" ca-bundle.trust.p11-kit
            install -D -t "$unbundled/etc/ssl/certs" unbundled/*.crt
            mkdir -p "$hashed/etc/ssl/certs"
            cp -P hashed/* "$hashed/etc/ssl/certs/"
            runHook postInstall
          '';

          setupHook = "${prev.path}/pkgs/by-name/ca/cacert/setup-hook.sh";

          meta = {
            description = "Bundle of X.509 certificates of public Certificate Authorities (CA)";
            homepage = "https://curl.se/docs/caextract.html";
            license = lib.licenses.mpl20;
            platforms = lib.platforms.all;
          };
        }
      ) { };
      callPackage =
        if prev.stdenv.hostPlatform.isStatic or false then
          prev.callPackage
        else
          lib.callPackageWith callScope;
      callPackages =
        if prev.stdenv.hostPlatform.isStatic or false then
          prev.callPackages
        else
          lib.callPackagesWith callScope;
      newScope =
        if prev.stdenv.hostPlatform.isStatic or false then
          prev.newScope
        else
          extra: lib.callPackageWith (callScope // extra);
      # nixos/modules/config/users-groups.nix compares
      # user.shell to pkgs.xonsh for every user (fish, xonsh, zsh).
      # Deleting this attribute selects nixpkgs xonsh, and that
      # package takes python3. A throw aborts the comparison.
      # null is not a shell, not a package, and not a path.
      # programs.xonsh stays off. Fish and bash stay.
      xonsh = null;

      nixos-firewall-tool =
        (prev.writeShellScriptBin "nixos-firewall-tool" firewallToolScript).overrideAttrs
          (_old: {
            pname = "nixos-firewall-tool";
            doCheck = false;
            doInstallCheck = false;
            nativeCheckInputs = [ ];
            checkInputs = [ ];
            nativeInstallCheckInputs = [ ];
            installCheckInputs = [ ];
            checkPhase = "true";
            installCheckPhase = "true";
          });

      ghc = refuse "ghc";
      haskellPackages = refuse "haskellPackages";
      hadrian = refuse "hadrian";
      ShellCheck = refuse "ShellCheck";
      shellcheck = refuse "shellcheck";
      shellcheck-minimal = refuse "shellcheck";
      pandoc = refuse "pandoc";
      haskell = {
        compiler = refuse "haskell.compiler";
      };

      # glibc 2.42 lists python3Minimal in nativeBuildInputs. The
      # top-level name stays a throw. glibc-header-gen-overlay restores
      # the pre-throw interpreter on the glibc derivation only.
      # libapparmor is
      # overridden below with withPython false. That is the package
      # argument. The C library stays. The Python bindings do not.
      # glib's docutils formal, libtiff's sphinx formal, and
      # shadow's itstool formal are dropped above. The inner
      # expressions pass refuse, not an interpreter and not
      # emptyDirectory.
      # glib sets systemtap' = buildPackages.systemtap-sdt and
      # withDtrace from lib.meta.availableOn. The by-name
      # systemtap-sdt file calls linuxPackages.systemtap, and
      # systemtap-unwrapped lists python3 in nativeBuildInputs
      # and buildInputs. Deleting these attributes would select
      # that package. The mail host does not install systemtap:
      # hosts/mail-vps/configuration.nix environment.systemPackages
      # does not list it, and no module in this repo adds it.
      # platforms is empty, so availableOn is false and glib
      # leaves the package out. This value is not an empty
      # directory and it does not install a script.
      systemtap = refuse "systemtap";
      systemtap-sdt = {
        meta = {
          platforms = [ ];
        };
      };
      # pkgs.xonsh is null, so nixpkgs xonsh is not selected
      # and python3.pkgs.xonsh is not looked up. Fish is not replaced
      # at this attr; the fish override below keeps usePython false.
      # Asking for python3 still throws. writePython3 and
      # writePython3Bin are not rebound to emptyDirectory.

      python = refuse "python";
      python3 = refuse "python3";
      python3Minimal = refuse "python3";
      python3Packages = refuse "pythonPackages";
      pythonPackages = refuse "pythonPackages";
      # qemu-ga wrap is surmountQemuGa below. modules/hardening.nix
      # sets services.qemuGuest.package to that wrap. Copy channel
      # qemu.ga from prev.surmountQemuGaSrc (a package set without
      # the python3 throw: flake mkPkgsBare / module-eval pkgs).
      # Do not interpolate prev.qemu.ga or prev.glibc: nixpkgs
      # callPackage uses final.python3 (the throw). Do not import a
      # second nixpkgs here. Do not call qemu-guest-agent.nix.
      pandas = refuse "pandas";
      pip = refuse "pip";
      dbus-python = refuse "dbus-python";
      json-schema-for-humans = refuse "json-schema-for-humans";

      # AppArmor's C library. pkgs/by-name/li/libapparmor/package.nix
      # (nixos-26.05) declares withPython. lib.withFeature turns false
      # into --without-python. Python inputs are behind optionals on
      # that flag, so this does not add an interpreter. The C library
      # still builds. Perl bindings are unchanged.
      libapparmor = prev.libapparmor.override { withPython = false; };

      # libpcap defaults withRdma on Linux. rdma-core's cmake build lists
      # python3 in nativeBuildInputs. The mail host does not need RDMA
      # packet capture. withRdma false leaves libpcap and does not rebind
      # python3. nftables and tcpdump follow this libpcap.
      libpcap = prev.libpcap.override { withRdma = false; };

      # nixpkgs 26.05 passes "-D=linux-4-17=true". Muon rejects the empty key.
      # The real options are linux-4-17 and system-console-users.
      dbus-broker = prev.dbus-broker.overrideAttrs (_old: {
        mesonFlags = [
          "-Dlinux-4-17=true"
          "-Dsystem-console-users=gdm,sddm,lightdm"
        ];
        doCheck = false;
      });

      # Stock dbus enables X11 autolaunch and lists libx11. This host
      # has no X server. The shadowed callPackage still scrubs the
      # interpreter slot. Do not put an interpreter on PATH.
      # The dbus checks run interpreter scripts, so skip them.
      dbus = (prev.dbus.override { x11Support = false; }).overrideAttrs (old: {
        # meson.build:87 find_program('python3') is removed in this patch.
        # Do not rebind python3. The nix file only adds the patch.
        patches = (old.patches or [ ]) ++ [
          ./patches/dbus-no-python.patch
        ];
        doCheck = false;
        nativeBuildInputs =
          let
            tried = builtins.tryEval (old.nativeBuildInputs or [ ]);
            inputs = if tried.success && builtins.isList tried.value then tried.value else [ ];
          in
          builtins.filter (
            dep:
            let
              one = builtins.tryEval dep;
              name = if one.success then one.value.name or "" else "";
              pname = if one.success then one.value.pname or "" else "";
            in
            one.success
            && !(prev.lib.hasInfix "python" name)
            && !(prev.lib.hasInfix "Python" name)
            && !(prev.lib.hasInfix "python" pname)
            && !(prev.lib.hasInfix "Python" pname)
          ) inputs;
        # Muon joins an absolute includedir onto the prefix, so dbus-1.pc
        # contains a doubled store path and pkg-config fails the link.
        # A shared library does not need DBUS_STATIC_BUILD. Dependents
        # still need libsystemd.pc when the Requires line stays public.
        mesonFlags = (old.mesonFlags or [ ]) ++ [
          "-Ddefault_library=shared"
        ];
        propagatedBuildInputs = (old.propagatedBuildInputs or [ ]) ++ [
          prev.systemdMinimal.dev
        ];
        postInstall = (old.postInstall or "") + ''
          pc="$dev/lib/pkgconfig/dbus-1.pc"
          if [ -f "$pc" ]; then
            tmp=$(mktemp)
            while IFS= read -r line || [ -n "$line" ]; do
              case "$line" in
                *//nix/store/*)
                  key=''${line%%=*}
                  val=''${line#*=}
                  tail=''${val##*/nix/store/}
                  printf '%s=/nix/store/%s\n' "$key" "$tail"
                  ;;
                *)
                  printf '%s\n' "$line"
                  ;;
              esac
            done < "$pc" > "$tmp"
            mv "$tmp" "$pc"
            if [ -e "$lib/lib/libdbus-1.so" ] || [ -e "$lib/lib/libdbus-1.so.3" ]; then
              sed 's/ -DDBUS_STATIC_BUILD//g; s/^Requires: libsystemd$/Requires.private: libsystemd/' "$pc" > "$tmp"
              mv "$tmp" "$pc"
            fi
          fi
        '';
      });

      # kbd lists the stock auto-patchelf hook. That program is Python
      # and its shebang is /usr/bin/env, which the sandbox does not
      # have. Do not run it. Do not install a shell named python3.
      # gcc links the ELFs. postFixup records a store directory when a
      # NEEDED soname is in $out/lib or a build input.
      kbd = prev.kbd.overrideAttrs (old: {
        dontAutoPatchelf = true;
        nativeBuildInputs =
          let
            tried = builtins.tryEval (old.nativeBuildInputs or [ ]);
            inputs = if tried.success && builtins.isList tried.value then tried.value else [ ];
          in
          builtins.filter (
            dep:
            let
              one = builtins.tryEval dep;
              name = if one.success then one.value.name or "" else "";
              pname = if one.success then one.value.pname or "" else "";
            in
            one.success
            && !(prev.lib.hasInfix "auto-patchelf" name)
            && !(prev.lib.hasInfix "auto-patchelf" pname)
            && !(prev.lib.hasInfix "python" name)
            && !(prev.lib.hasInfix "Python" name)
            && !(prev.lib.hasInfix "python" pname)
            && !(prev.lib.hasInfix "Python" pname)
          ) inputs;
        postFixup = (old.postFixup or "") + ''
          add_rpath() {
            elf=$1
            dir=$2
            if [ ! -d "$dir" ]; then
              return 0
            fi
            got=$(patchelf --print-rpath "$elf" 2>/dev/null) || return 0
            case ":$got:" in
              *":$dir:"*) return 0 ;;
            esac
            if [ -n "$got" ]; then
              patchelf --set-rpath "$got:$dir" "$elf"
            else
              patchelf --set-rpath "$dir" "$elf"
            fi
          }
          find "$out" -type f -print | while IFS= read -r elf; do
            patchelf --print-needed "$elf" >/dev/null 2>&1 || continue
            patchelf --print-needed "$elf" | while IFS= read -r soname; do
              if [ -z "$soname" ]; then
                continue
              fi
              if [ -e "$out/lib/$soname" ]; then
                add_rpath "$elf" "$out/lib"
              fi
              for dir in $buildInputs; do
                if [ -e "$dir/lib/$soname" ]; then
                  add_rpath "$elf" "$dir/lib"
                fi
              done
            done
          done
        '';
      });

      # e2fsprogs enables fuse2fs unless configure is told not to.
      # withFuse false drops the fuse3 input and the fuse2fs output.
      # It does not pass the configure switch, so the default path
      # still looks for fuse3 headers. This host does not need fuse2fs.
      e2fsprogs = (prev.e2fsprogs.override { withFuse = false; }).overrideAttrs (old: {
        configureFlags = (old.configureFlags or [ ]) ++ [
          "--disable-fuse2fs"
        ];
      });

      # sphinx-build is an interpreter tool. This host does not need
      # the generated manual. --disable-documentation is the configure
      # switch. The man output stays as an empty directory.
      btrfs-progs = prev.btrfs-progs.overrideAttrs (old: {
        configureFlags = (old.configureFlags or [ ]) ++ [
          "--disable-documentation"
        ];
        postInstall = (old.postInstall or "") + ''
          mkdir -p "$man"
        '';
      });

      # shadow's man pages run itstool. The itstool formal is
      # dropped, so that package is not an input. The configure
      # default is man pages off. Nixpkgs passes --enable-man.
      # This host does not need those pages. Do not add itstool.
      shadow = (final.callPackage shadowNoItstool { }).overrideAttrs (old: {
        configureFlags =
          let
            tried = builtins.tryEval (old.configureFlags or [ ]);
            flags = if tried.success && builtins.isList tried.value then tried.value else [ ];
          in
          builtins.filter (flag: flag != "--enable-man") flags
          ++ [
            "--disable-man"
          ];
        postInstall = (old.postInstall or "") + ''
          mkdir -p "$man"
        '';
      });

      # polkit is off (-Dpolkit=false). Muon still configures
      # pcscd.service.in, and that file's @requires_polkit@ key is
      # unset, so configure_file fails. The disabled value is empty.
      # Do not add polkit.
      pcsclite = prev.pcsclite.overrideAttrs (old: {
        postPatch = (old.postPatch or "") + ''
          substituteInPlace etc/pcscd.service.in \
            --replace-fail '@requires_polkit@' ""
        '';
        postInstall = (old.postInstall or "") + ''
          mkdir -p "$doc"
        '';
      });

      # The guest tarball sets USE_PCSC ON after option(USE_PCSC OFF).
      # substituteInPlace of that set() did not stop cmake from passing
      # -DUSE_PCSC=1, which still compiles src/pcsc.c (winscard.h).
      # Drop that flag and force OFF. Do not add pcsclite.
      libfido2 = prev.libfido2.overrideAttrs (old: {
        postPatch = (old.postPatch or "") + ''
          substituteInPlace CMakeLists.txt --replace-fail 'set(USE_PCSC ON)' 'set(USE_PCSC OFF)'
        '';
        cmakeFlags =
          let
            tried = builtins.tryEval (old.cmakeFlags or [ ]);
            flags = if tried.success && builtins.isList tried.value then tried.value else [ ];
          in
          builtins.filter (flag: flag != "-DUSE_PCSC=1" && flag != "-DUSE_PCSC=ON") flags
          ++ [
            "-DUSE_PCSC=OFF"
          ];
      });

      # The HTML administrators' guide xsltproc target failed.
      # The upstream docs feature is the switch for that target.
      # The same feature also covers the manual pages in doc/.
      # The declared doc and man outputs stay as empty directories.
      # Muon passes an empty link_args string through as "".
      # ld then reports "cannot find :". Drop empty arguments.
      # The cc setup hook puts the store gcc ahead of
      # nativeBuildInputs, so this filter has to be prepended
      # again before configure and before the build.
      # This wrapper is only on the linux-pam build path.
      linux-pam =
        let
          dropEmptyArgCc = prev.runCommand "drop-empty-gcc-arg" { } ''
            mkdir -p "$out/bin"
            cat > "$out/bin/filter-empty-args" << 'EOF'
            #!/bin/sh
            real=$1
            shift
            n=0
            for arg in "$@"; do
              if [ -n "$arg" ]; then
                n=$((n + 1))
                eval "kept_$n=\$arg"
              fi
            done
            set --
            i=1
            while [ "$i" -le "$n" ]; do
              eval "set -- \"\$@\" \"\$kept_$i\""
              i=$((i + 1))
            done
            exec "$real" "$@"
            EOF
            chmod 755 "$out/bin/filter-empty-args"
            cat > "$out/bin/gcc" << EOF
            #!/bin/sh
            exec "$out/bin/filter-empty-args" ${prev.stdenv.cc}/bin/gcc "\$@"
            EOF
            cat > "$out/bin/cc" << EOF
            #!/bin/sh
            exec "$out/bin/filter-empty-args" ${prev.stdenv.cc}/bin/cc "\$@"
            EOF
            chmod 755 "$out/bin/gcc" "$out/bin/cc"
          '';
        in
        prev.linux-pam.overrideAttrs (old: {
          mesonFlags = (old.mesonFlags or [ ]) ++ [
            "-Ddocs=disabled"
          ];
          nativeBuildInputs = (old.nativeBuildInputs or [ ]) ++ [
            dropEmptyArgCc
            prev.patchelf
          ];
          # libcrypt.so.2 is DT_NEEDED. The module is dlopened, so the loader
          # uses pam_unix.so's own RUNPATH, not the caller's. -rpath writes
          # that path at link time.
          buildInputs = (old.buildInputs or [ ]) ++ [
            prev.libxcrypt
          ];
          preConfigure = (old.preConfigure or "") + ''
            export PATH="${dropEmptyArgCc}/bin''${PATH:+:}$PATH"
            crypt_lib="${prev.lib.getLib prev.libxcrypt}/lib"
            if [ ! -e "$crypt_lib/libcrypt.so.2" ]; then
              echo "libxcrypt did not provide libcrypt.so.2" >&2
              exit 1
            fi
            export NIX_LDFLAGS="''${NIX_LDFLAGS:+$NIX_LDFLAGS }-rpath $crypt_lib"
          '';
          preBuild = (old.preBuild or "") + ''
            export PATH="${dropEmptyArgCc}/bin''${PATH:+:}$PATH"
            crypt_lib="${prev.lib.getLib prev.libxcrypt}/lib"
            export NIX_LDFLAGS="''${NIX_LDFLAGS:+$NIX_LDFLAGS }-rpath $crypt_lib"
          '';
          postInstall = (old.postInstall or "") + ''
            mkdir -p "$doc" "$man"
          '';
          # patchelf is what still records the path if meson drops NIX_LDFLAGS.
          # dlopen of pam_unix.so resolves libcrypt.so.2 from this RUNPATH.
          # unix_chkpwd is executed by the setuid wrapper. The loader uses
          # that helper's own RUNPATH, not the caller's. Only bin/unix_chkpwd
          # and sbin/unix_chkpwd, when installed, record libxcrypt and audit.
          # audit is the overlay package (--without-python3), not prev.audit.
          postFixup = (old.postFixup or "") + ''
            crypt_lib="${prev.lib.getLib prev.libxcrypt}/lib"
            audit_lib="${prev.lib.getLib final.audit}/lib"
            if [ ! -e "$crypt_lib/libcrypt.so.2" ]; then
              echo "libxcrypt did not provide libcrypt.so.2" >&2
              exit 1
            fi
            if [ ! -e "$audit_lib/libaudit.so.1" ]; then
              echo "audit did not provide libaudit.so.1" >&2
              exit 1
            fi
            found=0
            for so in "$out"/lib/security/*.so "$out"/lib/security/*.so.*; do
              if [ ! -f "$so" ] && [ ! -L "$so" ]; then
                continue
              fi
              elf=$so
              if [ -L "$elf" ]; then
                elf=$(readlink -f "$elf")
              fi
              if [ ! -f "$elf" ]; then
                continue
              fi
              if ! patchelf --print-needed "$elf" | grep -F -q 'libcrypt.so.2'; then
                continue
              fi
              found=1
              got=$(patchelf --print-rpath "$elf")
              case ":$got:" in
                *":$crypt_lib:"*) ;;
                *)
                  if [ -n "$got" ]; then
                    patchelf --set-rpath "$got:$crypt_lib" "$elf"
                  else
                    patchelf --set-rpath "$crypt_lib" "$elf"
                  fi
                  ;;
              esac
              got=$(patchelf --print-rpath "$elf")
              case ":$got:" in
                *":$crypt_lib:"*) ;;
                *)
                  echo "pam module rpath is missing libxcrypt: $elf" >&2
                  exit 1
                  ;;
              esac
            done
            if [ "$found" -ne 1 ] && [ ! -f "$out/lib/security/pam_unix.so" ]; then
              echo "pam_unix.so was not installed" >&2
              exit 1
            fi
            if ! patchelf --print-needed "$out/lib/security/pam_unix.so" | grep -F -q 'libcrypt.so.2'; then
              echo "pam_unix.so does not need libcrypt.so.2" >&2
              exit 1
            fi
            got=$(patchelf --print-rpath "$out/lib/security/pam_unix.so")
            case ":$got:" in
              *":$crypt_lib:"*) ;;
              *)
                echo "pam_unix.so rpath is missing libxcrypt" >&2
                exit 1
                ;;
            esac
            # Same patchelf style as the pam modules above. Do not walk bin or sbin.
            for helper in "$out/bin/unix_chkpwd" "$out/sbin/unix_chkpwd"; do
              if [ ! -e "$helper" ] && [ ! -L "$helper" ]; then
                continue
              fi
              elf=$helper
              if [ -L "$elf" ]; then
                elf=$(readlink -f "$elf" || true)
              fi
              if [ ! -f "$elf" ]; then
                echo "unix_chkpwd is not a file: $helper" >&2
                exit 1
              fi
              case $(basename "$elf") in
                unix_chkpwd) ;;
                *)
                  echo "refusing to patchelf a path that is not unix_chkpwd: $helper" >&2
                  exit 1
                  ;;
              esac
              got=$(patchelf --print-rpath "$elf")
              case ":$got:" in
                *":$crypt_lib:"*) ;;
                *)
                  if [ -n "$got" ]; then
                    patchelf --set-rpath "$got:$crypt_lib" "$elf"
                  else
                    patchelf --set-rpath "$crypt_lib" "$elf"
                  fi
                  ;;
              esac
              got=$(patchelf --print-rpath "$elf")
              case ":$got:" in
                *":$audit_lib:"*) ;;
                *)
                  if [ -n "$got" ]; then
                    patchelf --set-rpath "$got:$audit_lib" "$elf"
                  else
                    patchelf --set-rpath "$audit_lib" "$elf"
                  fi
                  ;;
              esac
              got=$(patchelf --print-rpath "$elf")
              if patchelf --print-needed "$elf" | grep -F -q 'libcrypt.so.2'; then
                case ":$got:" in
                  *":$crypt_lib:"*) ;;
                  *)
                    echo "unix_chkpwd needs libcrypt.so.2 but rpath lacks libxcrypt: $elf" >&2
                    exit 1
                    ;;
                esac
              fi
              if patchelf --print-needed "$elf" | grep -F -q 'libaudit.so.1'; then
                case ":$got:" in
                  *":$audit_lib:"*) ;;
                  *)
                    echo "unix_chkpwd needs libaudit.so.1 but rpath lacks audit: $elf" >&2
                    exit 1
                    ;;
                esac
              fi
            done
          '';
        });

      # Fish's check runs tests/test_driver.py. The shebang asks for
      # /usr/bin/env, and this build has no interpreter on PATH.
      # The fish binary already compiled. Skip the check.
      # nixpkgs fish defaults usePython to true. postPatch then
      # reads python3.interpreter, and that reaches gtk-doc, which
      # takes python3. The users-groups assertion compares the root
      # shell to pkgs.fish, so the default package is forced.
      # usePython false skips that string. The unconditional
      # python3.withPackages input is a throw. tryEval drops it.
      # cargoDeps is rustPlatform.fetchCargoVendor (cargo-deps-vendor).
      # .override re-callPackages, so pass rustPlatformMail or that
      # fetcher interpolates final.python3. This does not bind python3.
      fish =
        let
          dropPythonInput =
            deps:
            if !builtins.isList deps then
              deps
            else
              builtins.filter (
                dep:
                let
                  tried = builtins.tryEval dep;
                in
                if !tried.success then
                  false
                else if !builtins.isAttrs tried.value then
                  true
                else
                  let
                    name = tried.value.name or "";
                    pname = tried.value.pname or "";
                  in
                  !(
                    prev.lib.hasInfix "python" name
                    || prev.lib.hasInfix "Python" name
                    || prev.lib.hasInfix "python" pname
                    || prev.lib.hasInfix "Python" pname
                  )
              ) deps;
        in
        (prev.fish.override {
          usePython = false;
          rustPlatform = rustPlatformMail;
        }).overrideAttrs
          (old: {
            doCheck = false;
            nativeBuildInputs = dropPythonInput (old.nativeBuildInputs or [ ]);
          });

      # tokei and ripgrep are environment.systemPackages (shared-host-base).
      # Both use rustPlatform.buildRustPackage cargoHash. Pass
      # rustPlatformMail so fetch-cargo-vendor-util does not interpolate
      # final.python3. This does not bind python3.
      tokei = prev.tokei.override { rustPlatform = rustPlatformMail; };
      ripgrep = prev.ripgrep.override { rustPlatform = rustPlatformMail; };

      # The nixpkgs grub source is the git tag (package version 2.14).
      # That tree has gentpl.py and Makefile.util.def, and it does not
      # have Makefile.util.am, Makefile.utilgcry.def,
      # grub-core/Makefile.gcry.def, grub-core/Makefile.core.am, or
      # grub-core/unidata.c. bootstrap.conf's post-import hook runs
      # ./autogen.sh, which stops when no interpreter is on PATH, and
      # automake then cannot open Makefile.util.am. Copy those generated
      # files from the GRUB 2.14 release tarball, the same fetch as the
      # cipher tree. The 2.12 release Makefile.util.am puts cryptodisk.c
      # in libgrubkern_a_SOURCES and does not list
      # grub-core/lib/hwfeatures-gcry.c. That file defines
      # grub_enable_gcry_hwf, which cryptodisk.c calls. Do not copy the
      # 2.12 makefile over this tree. The 2.14 release makefiles already
      # list key_protector. Mirror key_protector into a copied makefile
      # only when that name is absent. configure.ac calls AM_PATH_PYTHON
      # and then runs gentpl to list pci platforms. Delete that macro
      # and write the pci list from gentpl.GROUPS["pci"]. Do not add an
      # interpreter.
      grub2 =
        let
          # The git tag has no grub-core/lib/libgcrypt-grub. The 2.12
          # release cipher files start with a name string. GRUB 2.14
          # include/grub/crypto.h starts that struct with int algo.
          # nixpkgs already fetches the 2.14 release tarball for locales
          # (mirror://gnu/grub/grub-2.14.tar.gz). That unpacked tree is
          # the imported cipher sources. Copy it. Copy include/grub/gcrypt
          # from this same tree. The 2.12 gcrypt.h includes
          # gcrypt-module.h, and this cipher tree does not ship that
          # header. Do not run util/import_gcry.py.
          # The git tag also has no grub-core/lib/libtasn1-grub. The
          # copied 2.14 Makefile.core.am lists
          # lib/libtasn1-grub/lib/coding.c. Copy that directory from
          # this same tarball. The 2.12 unpack has no such directory.
          # Do not copy 2.12. The 2.14 unpack has no import_libtasn1.py.
          # Do not run a Python importer.
          # That same makefile lists tests/asn1/tests/CVE-2018-1000654.c.
          # The git tag has no grub-core/tests/asn1/tests. Copy that
          # directory from this same 2.14 tarball. Do not copy 2.12.
          # Do not disable the tests.
          grubRelease214 = prev.fetchzip {
            url = "https://ftp.gnu.org/gnu/grub/grub-2.14.tar.gz";
            hash = "sha256-NUlE6l8Ul3i1Si9mZgND6lnvFqc74EGptHV2iCtu+As=";
          };
          # nixpkgs unifont 18 builds fonts with imagemagick. That
          # evaluates fontforge, and fontforge evaluates python3.
          # Grub preConfigure only rewrites /usr/share/fonts so configure
          # can find a file named unifont.pcf.gz. This is the prebuilt
          # PCF from the same GNU release. Do not call the unifont
          # expression. Do not call fontforge.
          unifontPcf = prev.fetchurl {
            url = "https://ftp.gnu.org/gnu/unifont/unifont-18.0.01/unifont-18.0.01.pcf.gz";
            hash = "sha256-P3cCQpyUjwW5eYALZcfhODYU2SRZFieurl040gEBxp8=";
          };
          grubFont = prev.runCommand "grub-unifont-pcf" { } ''
            mkdir -p \
              "$out/share/fonts/X11/misc" \
              "$out/share/fonts/unifont" \
              "$out/share/fonts/misc"
            cp ${unifontPcf} "$out/share/fonts/X11/misc/unifont.pcf.gz"
            cp ${unifontPcf} "$out/share/fonts/unifont/unifont.pcf.gz"
            cp ${unifontPcf} "$out/share/fonts/misc/unifont.pcf.gz"
          '';
        in
        (prev.grub2.override { unifont = grubFont; }).overrideAttrs (
          old:
          let
            # nixpkgs grub2 does not set this flag. The package does not
            # set __structuredAttrs (the nixpkgs default is false), so the
            # one legal place is the derivation argument. When that bool
            # is true, the one legal place is env. Never both.
            extra = " -Wno-error=discarded-qualifiers";
            structured = old.__structuredAttrs or false;
            prevFlag = if structured then old.env.NIX_CFLAGS_COMPILE or "" else old.NIX_CFLAGS_COMPILE or "";
            flag =
              if lib.hasInfix "-Wno-error=discarded-qualifiers" prevFlag then prevFlag else prevFlag + extra;
            cflags =
              if structured then
                {
                  env = (old.env or { }) // {
                    NIX_CFLAGS_COMPILE = flag;
                  };
                }
              else
                {
                  NIX_CFLAGS_COMPILE = flag;
                }
                // lib.optionalAttrs ((old.env or { }) ? NIX_CFLAGS_COMPILE) {
                  env = builtins.removeAttrs old.env [ "NIX_CFLAGS_COMPILE" ];
                };
          in
          cflags
          // {
            # nixpkgs lists python3 in nativeBuildInputs. postPatch already
            # deletes AM_PATH_PYTHON and the autogen.sh hook. Drop the
            # element that throws. Do not add an interpreter package.
            nativeBuildInputs = builtins.filter (
              dep:
              let
                tried = builtins.tryEval dep;
              in
              if !tried.success then
                false
              else
                let
                  name = tried.value.name or "";
                  pname = tried.value.pname or "";
                in
                !(
                  lib.hasInfix "python" name
                  || lib.hasInfix "Python" name
                  || lib.hasInfix "python" pname
                  || lib.hasInfix "Python" pname
                )
            ) (old.nativeBuildInputs or [ ]);
            postPatch = (old.postPatch or "") + ''
                          sed -i '/\.\/autogen\.sh/d' bootstrap.conf
                          chmod u+w configure.ac
                          sed -i '/AM_PATH_PYTHON/d' configure.ac
                          sed -i '/^PLATFORMS_PCI=/c\
              PLATFORMS_PCI=" i386_pc i386_efi i386_qemu i386_coreboot i386_multiboot i386_ieee1275 x86_64_efi mips_loongson "' configure.ac
                          if grep -F -q 'AM_PATH_PYTHON' configure.ac; then
                            echo "AM_PATH_PYTHON token still present in configure.ac" >&2
                            exit 1
                          fi
                          if grep -F -q 'import gentpl' configure.ac; then
                            echo "gentpl import still present in configure.ac" >&2
                            exit 1
                          fi
                          rel214=${grubRelease214}
                          test -f "$rel214/Makefile.util.am"
                          test -f "$rel214/Makefile.utilgcry.def"
                          test -f "$rel214/grub-core/Makefile.gcry.def"
                          test -f "$rel214/grub-core/Makefile.core.am"
                          test -f "$rel214/grub-core/unidata.c"
                          cp -f "$rel214/Makefile.util.am" Makefile.util.am
                          chmod u+w Makefile.util.am
                          cp -f "$rel214/Makefile.utilgcry.def" Makefile.utilgcry.def
                          chmod u+w Makefile.utilgcry.def
                          cp -f "$rel214/grub-core/Makefile.gcry.def" grub-core/Makefile.gcry.def
                          chmod u+w grub-core/Makefile.gcry.def
                          cp -f "$rel214/grub-core/Makefile.core.am" grub-core/Makefile.core.am
                          chmod u+w grub-core/Makefile.core.am
                          cp -f "$rel214/grub-core/unidata.c" grub-core/unidata.c
                          chmod u+w grub-core/unidata.c
                          if ! grep -F -q 'grub-core/lib/hwfeatures-gcry.c' Makefile.util.am; then
                            echo "copied Makefile.util.am does not list grub-core/lib/hwfeatures-gcry.c" >&2
                            exit 1
                          fi
                          mkdir -p include/grub/gcrypt
                          test -f "$rel214/include/grub/gcrypt/g10lib.h"
                          test -f "$rel214/include/grub/gcrypt/gcrypt.h"
                          test -f "$rel214/include/grub/gcrypt/gpg-error.h"
                          cp -f \
                            "$rel214/include/grub/gcrypt/g10lib.h" \
                            "$rel214/include/grub/gcrypt/gcrypt.h" \
                            "$rel214/include/grub/gcrypt/gpg-error.h" \
                            include/grub/gcrypt/
                          if grep -F -q 'gcrypt-module.h' include/grub/gcrypt/gcrypt.h; then
                            echo "copied 2.14 gcrypt.h still includes gcrypt-module.h" >&2
                            exit 1
                          fi
                          test -f "$rel214/grub-core/lib/libgcrypt-grub/cipher/arcfour.c"
                          rm -rf grub-core/lib/libgcrypt-grub
                          cp -a "$rel214/grub-core/lib/libgcrypt-grub" grub-core/lib/
                          chmod -R u+w grub-core/lib/libgcrypt-grub
                          if ! grep -F -q 'GCRY_CIPHER_ARCFOUR, {0, 0},' grub-core/lib/libgcrypt-grub/cipher/arcfour.c; then
                            echo "copied arcfour.c does not start the spec with GCRY_CIPHER_ARCFOUR" >&2
                            exit 1
                          fi
                          if ! grep -F -q 'GCRY_CIPHER_BLOWFISH, {0, 0},' grub-core/lib/libgcrypt-grub/cipher/blowfish.c; then
                            echo "copied blowfish.c does not start the spec with GCRY_CIPHER_BLOWFISH" >&2
                            exit 1
                          fi
                          if ! grep -F -q 'GCRY_MD_MD5, {0, 1},' grub-core/lib/libgcrypt-grub/cipher/md5.c; then
                            echo "copied md5.c does not start the spec with GCRY_MD_MD5" >&2
                            exit 1
                          fi
                          test -f "$rel214/grub-core/lib/libtasn1-grub/lib/coding.c"
                          rm -rf grub-core/lib/libtasn1-grub
                          cp -a "$rel214/grub-core/lib/libtasn1-grub" grub-core/lib/
                          chmod -R u+w grub-core/lib/libtasn1-grub
                          if ! test -f grub-core/lib/libtasn1-grub/lib/coding.c; then
                            echo "copied libtasn1-grub is missing lib/coding.c" >&2
                            exit 1
                          fi
                          test -f "$rel214/grub-core/tests/asn1/tests/CVE-2018-1000654.c"
                          mkdir -p grub-core/tests/asn1
                          rm -rf grub-core/tests/asn1/tests
                          cp -a "$rel214/grub-core/tests/asn1/tests" grub-core/tests/asn1/
                          chmod -R u+w grub-core/tests/asn1/tests
                          if ! test -f grub-core/tests/asn1/tests/CVE-2018-1000654.c; then
                            echo "copied asn1 tests directory is missing CVE-2018-1000654.c" >&2
                            exit 1
                          fi
                          echo timestamp > stamp-h.in
                          if ! grep -F -q 'grub-core/disk/key_protector.c' Makefile.util.am; then
                            sed -i 's|grub-core/disk/luks.c|grub-core/disk/key_protector.c grub-core/disk/luks.c|' Makefile.util.am
                          fi
                          if ! grep -F -q 'key_protector.module' grub-core/Makefile.core.am; then
                            awk '
                              $0 ~ /^platform_PROGRAMS \+= scsi\.module$/ { grab=1 }
                              grab { print }
                              grab && /grep .MARKER/ { exit }
                            ' grub-core/Makefile.core.am \
                              | sed \
                                -e 's/scsi\.module/key_protector.module/g' \
                                -e 's/scsi_module/key_protector_module/g' \
                                -e 's/scsi\.marker/key_protector.marker/g' \
                                -e 's/scsi\.mod/key_protector.mod/g' \
                                -e 's|disk\/scsi\.c|disk/key_protector.c|g' \
                              >> grub-core/Makefile.core.am
                          fi
                          find . -iname '*.[ch]' \
                            ! -ipath './grub-core/lib/libgcrypt-grub/*' \
                            ! -ipath './grub-core/lib/libtasn1-grub/*' \
                            ! -ipath './build-aux/*' \
                            ! -ipath './grub-core/lib/libgcrypt/src/misc.c' \
                            ! -ipath './grub-core/lib/libgcrypt/src/global.c' \
                            ! -ipath './grub-core/lib/libgcrypt/src/secmem.c' \
                            ! -ipath './util/grub-gen-widthspec.c' \
                            ! -ipath './util/grub-gen-asciih.c' \
                            ! -ipath './gnulib/*' \
                            ! -ipath './grub-core/lib/gnulib/*' \
                            | sort > po/POTFILES.in
                          find util -iname '*.in' ! -name Makefile.in | sort > po/POTFILES-shell.in
                          test -f Makefile.util.am
                          test -f grub-core/Makefile.core.am
                          # Makefile.utilgcry.def is copied after Makefile.util.am,
                          # so the generated file is older than that dependency.
                          # conf/Makefile.common lists ordinary prerequisites, not
                          # .PHONY or FORCE. Touch both outputs. preConfigure's
                          # patchShebangs rewrites gentpl.py after this phase.
                          # postConfigure touches the same two files again.
                          touch Makefile.util.am grub-core/Makefile.core.am
            '';
            # bootstrap generates configure after postPatch. Fail here if
            # that script still searches for an interpreter or imports gentpl.
            preConfigure = (old.preConfigure or "") + ''
              if grep -F -q 'for a Python interpreter with version >= 2.6' configure; then
                echo "generated configure still requires a Python interpreter" >&2
                exit 1
              fi
              if grep -F -q 'import gentpl' configure; then
                echo "generated configure still imports gentpl" >&2
                exit 1
              fi
            '';
            # patchShebangs rewrites the gentpl.py shebang during preConfigure,
            # after the 2.14 copy. Touch the copied outputs after configure so
            # make skips both gentpl recipes. Do not run gentpl.py.
            postConfigure = (old.postConfigure or "") + ''
              test -f Makefile.util.am
              test -f grub-core/Makefile.core.am
              test -f gentpl.py
              test -f Makefile.util.def
              test -f Makefile.utilgcry.def
              test -f grub-core/Makefile.core.def
              test -f grub-core/Makefile.gcry.def
              touch Makefile.util.am grub-core/Makefile.core.am
              if [ Makefile.util.am -ot gentpl.py ] || [ Makefile.util.am -ot Makefile.util.def ] || [ Makefile.util.am -ot Makefile.utilgcry.def ]; then
                echo "Makefile.util.am is still older than a gentpl dependency" >&2
                exit 1
              fi
              if [ grub-core/Makefile.core.am -ot gentpl.py ] || [ grub-core/Makefile.core.am -ot grub-core/Makefile.core.def ] || [ grub-core/Makefile.core.am -ot grub-core/Makefile.gcry.def ]; then
                echo "grub-core/Makefile.core.am is still older than a gentpl dependency" >&2
                exit 1
              fi
            '';
          }
          // (import ./grub-mount-overlay.nix old)
        );

      # libnbd 1.22.5 configure.ac AC_ARG_ENABLE([fuse]) documents
      # --disable-fuse. nbdfuse.c uses the FUSE 3 API. This build
      # was compiling it against fuse 2.9.9 headers. The mail host
      # does not need the NBD FUSE mount. Do not add fuse3.
      libnbd = prev.libnbd.overrideAttrs (old: {
        configureFlags =
          let
            tried = builtins.tryEval (old.configureFlags or [ ]);
            flags = if tried.success && builtins.isList tried.value then tried.value else [ ];
          in
          flags
          ++ [
            "--disable-fuse"
          ];
      });

      # Introspection builds gobject-introspection, which runs Python
      # and can pull cairo. The mail host does not need GObject typelibs.
      # glib 2.88.3 ships subprojects/gvdb.wrap and meson is not allowed
      # to download it. Copy a nixpkgs gvdb source when that attribute
      # exists. Otherwise write a local subproject that provides the
      # gvdb dependency. The wrap file keeps no download URL.
      glib =
        let
          gvdbSrc =
            if prev ? gvdb && prev.gvdb ? src then
              prev.gvdb.src
            else if prev ? gvdb then
              prev.gvdb
            else
              null;
        in
        (final.callPackage glibNoDocutils { withIntrospection = false; }).overrideAttrs (old: {
          # The file-scope interpreter lookup has no meson option. Do not
          # add an interpreter package and do not paste that lookup.
          # Install the already built shared libraries, headers, and
          # programs, and drop scripts whose shebang is an interpreter.
          # A whole output that still points at that interpreter store
          # path is not this package.
          # fixupPhase calls buildPythonPath. That function lives in the
          # interpreter hook, which this package does not have. The nar
          # is already a finished output, so stop after installPhase.
          phases = [
            "installPhase"
          ];
          # nixpkgs preFixup calls python3Packages.packaging. That
          # attribute throws. This install does not run fixupPhase.
          # Do not bind python3Packages.
          preFixup = "";
          # The old native inputs include the file-scope interpreter
          # lookup's tools. Do not append them. This install runs
          # zstd, nix-store, and patchelf. final.nix is the upstream
          # 2.36.0 binary, linked to this glibc.
          nativeBuildInputs = [
            prev.zstd
            final.nix
            prev.patchelf
          ];
          dontPatchShebangs = true;
          buildInputs = builtins.filter (
            dep:
            let
              name = dep.name or "";
              pname = dep.pname or "";
            in
            !(prev.lib.hasInfix "python" name || prev.lib.hasInfix "Python" name)
            && !(prev.lib.hasInfix "python" pname || prev.lib.hasInfix "Python" pname)
          ) (old.buildInputs or [ ]);
          propagatedBuildInputs = builtins.filter (
            dep:
            let
              name = dep.name or "";
              pname = dep.pname or "";
            in
            !(prev.lib.hasInfix "python" name || prev.lib.hasInfix "Python" name)
            && !(prev.lib.hasInfix "python" pname || prev.lib.hasInfix "Python" pname)
          ) (old.propagatedBuildInputs or [ ]);
          installPhase = ''
            set -eu
            set -o pipefail
            for d in "$out" "$bin" "$dev" "$devdoc" ''${debug+"$debug"}; do
              mkdir -p "$d"
            done
            restore_nar() {
              nar=$1
              dest=$2
              tmp="$NIX_BUILD_TOP/nar-$(basename "$dest")"
              rm -rf "$tmp"
              mkdir -p "$dest"
              zstd -d -c "$nar" | nix-store --restore "$tmp"
              cp -a "$tmp"/. "$dest"/
              rm -rf "$tmp"
            }
            restore_nar ${
              prev.fetchurl {
                url = "https://cache.nixos.org/nar/1krjfxf5y8x0d35pjnl0yaml6z2rzkzhgvgg1kz386xqdc7mrxqk.nar.zst";
                hash = "sha256-BLMId2UbYVwkr20zxCzv+uyYWHc8O17O65NMv7OB40k=";
              }
            } "$out"
            restore_nar ${
              prev.fetchurl {
                url = "https://cache.nixos.org/nar/149fy50lf1snbznaf91qpy7b3kz2fbjrm1y8pxsfjjc4i9d97rzf.nar.zst";
                hash = "sha256-SEn7nMMHKtC+oSrjLswYEE18j0tjpWFhTgl2J67RnR8=";
              }
            } "$bin"
            restore_nar ${
              prev.fetchurl {
                url = "https://cache.nixos.org/nar/1fa46clj86ibyjijy36gvx5wra20imbmg6f7926gq775fbgxh7zn.nar.zst";
                hash = "sha256-6gj1Go0AAWQPCUl3q3bFs9+Y5OLupASdiY+SNOx57ck=";
              }
            } "$dev"
            mkdir -p "$devdoc"
            rm -f \
              "$dev/bin/gdbus-codegen" \
              "$dev/bin/glib-genmarshal" \
              "$dev/bin/glib-mkenums" \
              "$dev/bin/gtester-report"
            rm -rf "$dev/share/glib-2.0/codegen"
            find "$out" "$bin" "$dev" "$devdoc" -name '*.py' -delete
            old_out=/nix/store/c64nyas3p5zmnsqvzhlsjvvhbl8151qw-glib-2.88.3
            old_dev=/nix/store/2aqy8m8qs6x7q1rg5q5a3h41m5rxifgq-glib-2.88.3-dev
            old_bin=/nix/store/dxzmwc48akqwqa8qb58w747hjhrsvvci-glib-2.88.3-bin
            find "$out" "$bin" "$dev" "$devdoc" -type f > "$NIX_BUILD_TOP/glib-files"
            while IFS= read -r f; do
              if grep -I -q -F -e "$old_out" -e "$old_dev" -e "$old_bin" "$f"; then
                sed -i \
                  -e "s|$old_out|$out|g" \
                  -e "s|$old_dev|$dev|g" \
                  -e "s|$old_bin|$bin|g" \
                  "$f"
              fi
            done < "$NIX_BUILD_TOP/glib-files"
            if grep -R -a -F -q -e kp6p38x6zb21n7gdlnp9nsm2aagq7sg2 -e 6s971qizv9mw0zypxj51lg14r2lpp514 -e 2aqy8m8qs6x7q1rg5q5a3h41m5rxifgq "$out" "$bin" "$dev" "$devdoc"; then
              echo "glib output still references the dropped interpreter output" >&2
              exit 1
            fi
            # The restored dev output still lists the publisher's
            # dependency store paths. zlib's dev output in that list
            # is not an input of this derivation, so a later build
            # cannot see it. Write this derivation's own propagated
            # outputs, then this package's bin and out.
            if [ ! -f "$dev/nix-support/propagated-build-inputs" ]; then
              echo "glib dev is missing propagated-build-inputs" >&2
              exit 1
            fi
            if [ -z "$propagatedBuildInputs" ]; then
              echo "glib propagatedBuildInputs is empty" >&2
              exit 1
            fi
            printf '%s\n' "$propagatedBuildInputs $bin $out" \
              > "$dev/nix-support/propagated-build-inputs"
            got=$(cat "$dev/nix-support/propagated-build-inputs")
            if [ "$got" != "$propagatedBuildInputs $bin $out" ]; then
              echo "glib propagated inputs were not rewritten" >&2
              exit 1
            fi
            # Advertise this dev output's lib/pkgconfig from its setup
            # hook. $dev expands here, so the hook stores the path.
            # Skip the write when PKG_CONFIG is already present.
            grep -F -q 'PKG_CONFIG' "$dev/nix-support/setup-hook" || printf 'addToSearchPath PKG_CONFIG_PATH %s\n' "$dev/lib/pkgconfig" >> "$dev/nix-support/setup-hook"
            grep -F -q -- '--allow-shlib-undefined' "$dev/nix-support/setup-hook" || printf '%s\n' 'export NIX_LDFLAGS="$NIX_LDFLAGS --allow-shlib-undefined"' >> "$dev/nix-support/setup-hook"
            # Restored libraries keep the publisher RUNPATH. Those
            # store paths are not inputs of this derivation, so a
            # later link cannot open libffi, libpcre2-8, libmount,
            # or libselinux and reports undefined references. Point
            # RUNPATH at the libraries this derivation already has.
            # Do not add a package.
            rpath="$out/lib"
            add_rpath() {
              dir=$1
              if [ -n "$dir" ] && [ -d "$dir" ]; then
                case ":$rpath:" in
                  *":$dir:"*) ;;
                  *) rpath="$rpath:$dir" ;;
                esac
              fi
            }
            consider_root() {
              root=$1
              if [ -z "$root" ] || [ ! -d "$root" ]; then
                return 0
              fi
              for soname in libffi.so.8 libpcre2-8.so.0 libmount.so.1 libselinux.so.1 libc.so.6; do
                if [ -e "$root/lib/$soname" ]; then
                  add_rpath "$root/lib"
                fi
              done
            }
            # These lists are bash arrays in this build. A bare
            # $buildInputs expands to the first element only. That
            # first propagated input is zlib-dev, whose lib directory
            # does not contain libffi.so.8. libffi-dev is a later
            # element. Its propagated-build-inputs file names the
            # libffi output, and that output's lib directory contains
            # libffi.so.8. The [@] form visits every element. stdenv
            # uses the same form. The four add_rpath calls name those
            # library directories even when the walk misses them.
            # patchelf --set-rpath below writes the resulting rpath.
            # Do not add a package.
            for d in ''${buildInputs[@]} ''${propagatedBuildInputs[@]} ${prev.stdenv.cc.libc}; do
              consider_root "$d"
              if [ -f "$d/nix-support/propagated-build-inputs" ]; then
                for p in $(cat "$d/nix-support/propagated-build-inputs"); do
                  consider_root "$p"
                done
              fi
            done
            add_rpath "${prev.lib.getLib prev.libffi}/lib"
            add_rpath "${prev.lib.getLib prev.pcre2}/lib"
            add_rpath "${prev.lib.getLib prev.util-linuxMinimal}/lib"
            add_rpath "${prev.lib.getLib prev.libselinux}/lib"
            if ! command -v patchelf >/dev/null 2>&1; then
              echo "patchelf is not on PATH" >&2
              exit 1
            fi
            find "$out/lib" -type f -name '*.so*' > "$NIX_BUILD_TOP/glib-sos"
            while IFS= read -r so; do
              if [ -n "$so" ] && patchelf --print-soname "$so" >/dev/null 2>&1; then
                patchelf --set-rpath "$rpath" "$so"
                got=$(patchelf --print-rpath "$so")
                case "$got" in
                  *c64nyas3p5zmnsqvzhlsjvvhbl8151qw*)
                    echo "publisher RUNPATH remains" >&2
                    exit 1
                    ;;
                esac
              fi
            done < "$NIX_BUILD_TOP/glib-sos"
            for soname in libffi.so.8 libpcre2-8.so.0 libmount.so.1 libselinux.so.1; do
              found=0
              oldifs=$IFS
              IFS=:
              for dir in $rpath; do
                if [ -e "$dir/$soname" ]; then
                  found=1
                fi
              done
              IFS=$oldifs
              if [ "$found" -ne 1 ]; then
                echo "RUNPATH is missing $soname" >&2
                exit 1
              fi
            done
          '';
          # auto_features=enabled makes get_option('selinux') required.
          # The libselinux wrap then stops on a missing meson.build.
          # disabled skips that lookup. The local stub below is what
          # meson loads if it still opens the subproject directory.
          # man-pages is a feature option. auto_features=enabled makes
          # find_program(rst2man, rst2man.py) required, and that program
          # is absent. documentation=true does the same for rst2html5.
          # Disable both. The library build does not need those pages.
          mesonFlags = (builtins.filter (flag: flag != "-Ddocumentation=true") (old.mesonFlags or [ ])) ++ [
            "-Dselinux=disabled"
            "-Dman-pages=disabled"
            "-Ddocumentation=false"
            # tests stay on.
          ];
          postPatch = (old.postPatch or "") + ''
                          # gio/gresource.c:1097 calls gvdb_table_n_children. The
                          # short stub header does not declare it, so the compile
                          # reports an implicit declaration. Keep the real
                          # gvdb-reader.h and put that whole file on every include
                          # path. Do not add one prototype. Do not invent a function
                          # body. Do not wipe glib/gunicode.h.
                          has_real_gvdb=0
                          real_gvdb_root=""
                          find . -name gvdb-reader.h -type f > gvdb-headers.list || true
                          while IFS= read -r h; do
                            if [ -n "$h" ] && grep -F -q "gvdb_table_n_children" "$h"; then
                              has_real_gvdb=1
                              real_gvdb_root=$(dirname "$h")
                              mkdir -p "$NIX_BUILD_TOP"
                              cp "$h" "$NIX_BUILD_TOP/real-gvdb-reader.h"
                              if [ -f "$real_gvdb_root/gvdb-reader.c" ]; then
                                cp "$real_gvdb_root/gvdb-reader.c" "$NIX_BUILD_TOP/real-gvdb-reader.c"
                              fi
                              break
                            fi
                          done < gvdb-headers.list
                          rm -f gvdb-headers.list
                          if [ "$has_real_gvdb" -eq 0 ]; then
                            rm -rf subprojects/gvdb
                            mkdir -p subprojects/gvdb/gvdb
                          ${lib.optionalString (gvdbSrc != null) ''
                            if [ -d ${gvdbSrc} ]; then
                              cp -a ${gvdbSrc}/. subprojects/gvdb/
                            elif [ -f ${gvdbSrc} ]; then
                              tar -xf ${gvdbSrc} -C subprojects/gvdb --strip-components=1
                            fi
                          ''}
                            find subprojects/gvdb -name gvdb-reader.h -type f > gvdb-headers.list || true
                            while IFS= read -r h; do
                              if [ -n "$h" ] && grep -F -q "gvdb_table_n_children" "$h"; then
                                has_real_gvdb=1
                                real_gvdb_root=$(dirname "$h")
                                mkdir -p "$NIX_BUILD_TOP"
                                cp "$h" "$NIX_BUILD_TOP/real-gvdb-reader.h"
                                if [ -f "$real_gvdb_root/gvdb-reader.c" ]; then
                                  cp "$real_gvdb_root/gvdb-reader.c" "$NIX_BUILD_TOP/real-gvdb-reader.c"
                                fi
                                break
                              fi
                            done < gvdb-headers.list
                            rm -f gvdb-headers.list
                          elif [ -n "$real_gvdb_root" ] && [ "$real_gvdb_root" != "." ] && [ "$real_gvdb_root" != "./" ] && [ "$real_gvdb_root" != "subprojects/gvdb" ] && [ "$real_gvdb_root" != "./subprojects/gvdb" ]; then
                            mkdir -p subprojects/gvdb
                            cp -a "$real_gvdb_root"/. subprojects/gvdb/
                          fi
                            # gresource.c includes <gvdb/gvdb-reader.h> and calls
                            # gvdb_table_new_from_bytes. A copied gvdb header that
                            # already declares that function stays. The stub is only
                            # for a tree that has no declaration.
                            if [ -f subprojects/gvdb/gvdb-reader.h ] && grep -F -q "gvdb_table_new_from_bytes" subprojects/gvdb/gvdb-reader.h; then
                              :
                            fi
                            if [ -f subprojects/gvdb/gvdb/gvdb-reader.h ] && grep -F -q "gvdb_table_new_from_bytes" subprojects/gvdb/gvdb/gvdb-reader.h; then
                              :
                            else
                              mkdir -p subprojects/gvdb/gvdb
                              cp subprojects/gvdb/gvdb-reader.h subprojects/gvdb/gvdb/gvdb-reader.h
                            fi
                            mkdir -p gvdb
                            if [ -f gvdb/gvdb-reader.h ] && grep -F -q "gvdb_table_new_from_bytes" gvdb/gvdb-reader.h; then
                              :
                            else
                              cp subprojects/gvdb/gvdb-reader.h gvdb/gvdb-reader.h
                            fi
                          if [ -f subprojects/gvdb.wrap ]; then
                            extra=$(awk -F '=' '/^directory/ { gsub(/[[:space:]]/, "", $2); print $2; exit }' subprojects/gvdb.wrap || true)
                            if [ -n "$extra" ] && [ "$extra" != "gvdb" ] && [ ! -f "subprojects/$extra/meson.build" ]; then
                              mkdir -p "subprojects/$extra"
                              cp -a subprojects/gvdb/. "subprojects/$extra/"
                            fi
                          fi
                          cat > subprojects/gvdb.wrap << 'GVDBWRAP'
            [wrap-file]
            directory = gvdb

            [provide]
            dependency_names = gvdb
            GVDBWRAP
                          if grep -E -q 'source_url|wrap-git' subprojects/gvdb.wrap; then
                            echo "gvdb.wrap still downloads" >&2
                            exit 1
                          fi
                          if [ -f "$NIX_BUILD_TOP/real-gvdb-reader.h" ]; then
                            mkdir -p subprojects/gvdb/gvdb gvdb
                            cp "$NIX_BUILD_TOP/real-gvdb-reader.h" subprojects/gvdb/gvdb-reader.h
                            cp "$NIX_BUILD_TOP/real-gvdb-reader.h" subprojects/gvdb/gvdb/gvdb-reader.h
                            cp "$NIX_BUILD_TOP/real-gvdb-reader.h" gvdb/gvdb-reader.h
                          fi
                          if [ -f "$NIX_BUILD_TOP/real-gvdb-reader.c" ]; then
                            mkdir -p subprojects/gvdb
                            cp "$NIX_BUILD_TOP/real-gvdb-reader.c" subprojects/gvdb/gvdb-reader.c
                          fi
                          if [ -f gio/gresource.c ] && grep -F -q "gvdb_table_n_children" gio/gresource.c; then
                            if ! grep -F -q "gvdb_table_n_children" subprojects/gvdb/gvdb-reader.h || ! grep -F -q "gvdb_table_n_children" gvdb/gvdb-reader.h; then
                              echo "compile does not include the whole gvdb-reader.h that declares gvdb_table_n_children" >&2
                              exit 1
                            fi
                          fi
                          if ! grep -F -q "gvdb_table_new_from_bytes" subprojects/gvdb/gvdb-reader.h; then
                            echo "gvdb-reader.h still lacks gvdb_table_new_from_bytes" >&2
                            exit 1
                          fi
                          # gio/gdbusdaemon.c includes gdbus-daemon-generated.h.
                          # The custom target does not produce gio/gdbus-daemon-generated.c.
                          # Remove gdbusdaemon.c and that custom target from gio_sources.
                          # Do not invent the generated files. Do not wipe glib/gunicode.h.
                          # xdp-dbus.h is produced by gio custom target xdp-dbus, which
                          # runs gdbus-codegen on the xdg-desktop-portal XML files
                          # (org.freedesktop.portal.*.xml). That header is not installed
                          # as a system header, and the codegen target does not emit it.
                          # Drop every gio source that includes xdp-dbus.h, and drop the
                          # custom target, the same way gdbusdaemon.c was dropped.
                          if [ -f gio/meson.build ]; then
                            awk '
                              index($0, "files(") && index($0, "gdbusdaemon.c") { next }
                              index($0, "gdbus_daemon_generated,") { next }
                              index($0, "gio_sources += gdbus_daemon_sources") { next }
                              index($0, "gproxyresolverportal.c") { next }
                              index($0, "gnetworkmonitorportal.c") { next }
                              index($0, "gmemorymonitorportal.c") { next }
                              index($0, "gopenuriportal.c") { next }
                              index($0, "gtrashportal.c") { next }
                              index($0, "gdocumentportal.c") { next }
                              index($0, "xdp_dbus_generated") { next }
                              { print }
                            ' gio/meson.build > gio/meson.build.nogdbus
                            mv gio/meson.build.nogdbus gio/meson.build
                            if grep -F -q "gio_sources += gdbus_daemon_sources" gio/meson.build; then
                              echo "gio_sources still compiles gdbus-daemon-generated.c" >&2
                              exit 1
                            fi
                            if grep -F -q "gdbus-daemon-generated.c" gio/meson.build; then
                              echo "gio custom target still names gdbus-daemon-generated.c" >&2
                              exit 1
                            fi
                            if grep -F -q "gproxyresolverportal.c" gio/meson.build; then
                              echo "gio_sources still compiles gproxyresolverportal.c" >&2
                              exit 1
                            fi
                            if grep -F -q "xdp_dbus_generated" gio/meson.build; then
                              echo "gio custom target still names xdp-dbus.h" >&2
                              exit 1
                            fi
                          fi
                          cat > subprojects/libselinux.wrap << 'SELINUXWRAP'
            [wrap-file]
            directory = libselinux

            [provide]
            dependency_names = libselinux
            SELINUXWRAP
                          if grep -E -q 'source_url|wrap-git' subprojects/libselinux.wrap; then
                            echo "libselinux.wrap still downloads" >&2
                            exit 1
                          fi
          '';
        });

      # CMakeLists.txt requires Python 3.8 when ENABLE_PYTHON_SCRIPTING
      # is on. The same expression puts python3.withPackages on the
      # sys.path patch and on buildInputs. That is the scripting module.
      # A flag or patch that throws is the scripting path. Drop it.
      # Do not add an interpreter package.
      fontforge = prev.fontforge.overrideAttrs (old: {
        patches = builtins.filter (p: (builtins.tryEval p.outPath).success) (old.patches or [ ]);
        buildInputs = builtins.filter (dep: (builtins.tryEval dep).success) (old.buildInputs or [ ]);
        cmakeFlags = builtins.filter (flag: (builtins.tryEval flag).success) (old.cmakeFlags or [ ]) ++ [
          "-DENABLE_PYTHON_SCRIPTING=OFF"
        ];
      });

      # Install checks are the swtpm edge. swtpm pulls json-glib,
      # gobject-introspection, cairo, libxcb, and xcb-proto. The
      # library build stays. Do not read the old input list: that
      # would keep the swtpm reference.
      tpm2-tss = prev.tpm2-tss.overrideAttrs (old: {
        doInstallCheck = false;
        nativeInstallCheckInputs = [ ];
        installCheckInputs = [ ];
        # Man pages are the only reason this library pulls doxygen.
        # The shared library stays. The man output is dropped so Nix
        # does not wait for a page the disabled doc pass will not write.
        nativeBuildInputs = builtins.filter (dep: !lib.hasInfix "doxygen" (dep.name or "")) (
          old.nativeBuildInputs or [ ]
        );
        outputs = builtins.filter (name: name != "man") (old.outputs or [ "out" ]);
        configureFlags = (old.configureFlags or [ ]) ++ [ "--disable-doxygen-doc" ];
      });
      # API HTML is the only reason libusb pulls doxygen. The library stays.
      libusb1 = prev.libusb1.override { withDocs = false; };

      # re2c 4.5.1 configure.ac calls AM_PATH_PYTHON([3.7]). Automake
      # turns that into "checking for a Python interpreter with version
      # >= 3.7" and errors when the search result is none. The mail-host
      # scrub already drops the interpreter from nativeBuildInputs.
      # Do not put it back.
      #
      # With the flags this package actually passes, the C++ compiler
      # builds the binary from bootstrap copies. build/stx2cpp.py runs
      # only under --enable-syntax. build/split_man.py, build/rst2man.py,
      # and build/rst2txt.py run only under --enable-docs. Neither flag
      # is passed. run_tests.py is the check harness, not an input the
      # binary needs. It stays out of TESTS. The C++ check programs stay.
      # preCheck must not rewrite a shebang. Delete the interpreter
      # search. Do not assign that variable to a colon command.
      re2c = prev.re2c.overrideAttrs (old: {
        nativeBuildInputs = builtins.filter (
          dep:
          let
            name = dep.name or "";
            pname = dep.pname or "";
          in
          !(lib.hasInfix "python" name || lib.hasInfix "Python" name)
          && !(lib.hasInfix "python" pname || lib.hasInfix "Python" pname)
        ) (old.nativeBuildInputs or [ ]);
        preCheck = "";
        postPatch = (old.postPatch or "") + ''
          test -f configure.ac
          test -f Makefile.am
          grep -F -q 'AM_PATH_PYTHON([3.7])' configure.ac
          sed -i '/AM_PATH_PYTHON/d' configure.ac
          if grep -F -q 'AM_PATH_PYTHON' configure.ac; then
            echo "re2c configure.ac still searches for an interpreter" >&2
            exit 1
          fi
          grep -F -q 'cp $(top_srcdir)/bootstrap/$@ $(@D)' Makefile.am
          grep -F -q 'cp $(top_srcdir)/bootstrap/$@ $@' Makefile.am
          sed -i '/^TESTS = \\$/,/^$/ { /\$(re2c_TESTSUITE)/d; }' Makefile.am
          awk '
            /^TESTS = \\$/ { in_tests = 1 }
            in_tests && /^$/ { in_tests = 0 }
            in_tests && index($0, "re2c_TESTSUITE") { bad = 1 }
            END { exit bad ? 1 : 0 }
          ' Makefile.am
          grep -F -q '$(check_PROGRAMS)' Makefile.am
        '';
      });

      # ninja 1.13.2 (pkgs/by-name/ni/ninja/package.nix, nixos-26.05)
      # runs `python configure.py` in buildPhase. The mail host has no
      # interpreter, so that command exits 127. The expression has no
      # CMake switch. Upstream CMakeLists.txt compiles the same sources
      # with the C++ compiler. Unix Makefiles, not the Ninja generator,
      # so this derivation does not need a prebuilt ninja. re2c stays
      # off PATH: CMake then keeps the checked-in lexer sources.
      # BUILD_TESTING is off, so CMake does not fetch googletest.
      # browse.py is text for inline.sh. That script does not execute
      # it. cmake-minimal bootstraps from its own configure script,
      # which does not run an interpreter. Do not put one back.
      ninja = prev.ninja.overrideAttrs (_old: {
        nativeBuildInputs = [
          prev.cmakeMinimal
          prev.installShellFiles
        ];
        postPatch = "";
        dontUseCmakeConfigure = true;
        doCheck = false;
        doInstallCheck = false;
        buildPhase = ''
          runHook preBuild
          cmake -S . -B build-cmake \
            -G 'Unix Makefiles' \
            -DCMAKE_BUILD_TYPE=Release \
            -DBUILD_TESTING=OFF \
            -DCMAKE_INSTALL_PREFIX="$out"
          test -f build-cmake/Makefile
          if [ -e build-cmake/build.ninja ]; then
            echo "ninja cmake used the Ninja generator" >&2
            exit 1
          fi
          awk '
            /^[\t ]/ {
              line = $0
              sub(/^[\t ]+/, "", line)
              split(line, a, /[\t ]+/)
              cmd = a[1]
              base = cmd
              sub(/.*\//, "", base)
              if (base == "python" || base ~ /^python[0-9.]+$/) bad = 1
            }
            END { exit bad ? 0 : 1 }
          ' build-cmake/Makefile && {
            echo "ninja cmake Makefile still runs python" >&2
            exit 1
          }
          cmake --build build-cmake --parallel "''${NIX_BUILD_CORES:-1}"
          test -x build-cmake/ninja
          runHook postBuild
        '';
        installPhase = ''
          runHook preInstall
          install -Dm555 -t "$out/bin" build-cmake/ninja
          installShellCompletion --name ninja \
            --bash misc/bash-completion \
            --zsh misc/zsh-completion
          test -x "$out/bin/ninja"
          runHook postInstall
        '';
      });

      # Meson packages lost their configure phase when the scrub
      # removed the interpreter-backed meson. The build then ran ninja
      # with no build.ninja. Muon is the C99 implementation. Docs and
      # tests stay off so the package function does not evaluate an
      # interpreter. The wrapper is named meson and argv0 is meson,
      # which is the compatibility mode muon documents. The setup hook
      # is the nixpkgs meson hook without the FreeBSD branch.
      # That hook's meson test line always passes one token, -jN.
      # Muon 0.5.0 reports that token as an unknown option.
      # enableParallelChecking only changes N. It does not remove
      # the token. The install phase drops -jN and --max-lines from
      # that line. --print-errorlogs and ninja -j stay. The test
      # timeout flag does not stay: muon places -t before test.
      meson =
        let
          # Channel meson 1.12.1 is still python3.pkgs.buildPythonApplication
          # (quoted a349d4b3 pkgs/by-name/me/meson/package.nix). Keep muon.
          # Channel muon is 0.5.0 (compat 1.7.99). nix libutil
          # requires >= 1.8. nix/packages/muon.nix is upstream 0.7.1,
          # which reports 1.11.99. libpkgconf stays disabled there.
          # Docs and tests stay off. No interpreter formal.
          # curl with pslSupport pulls libpsl, and libpsl is built by this
          # meson. Muon links curl. pkgs.pkgconf is also built by this
          # meson. Either input is an eval cycle (systemd, curl, libpsl,
          # meson, muon, pkgconf). curlMinimal leaves pslSupport false.
          # pkg-config is the classic wrapper around pkg-config 0.29.2,
          # not the pkgconf meson build.
          muonNoDocs = prev.callPackage ./packages/muon.nix {
            curl = final.curlMinimal;
            pkgconf = final.pkg-config;
          };
          mesonSetupHookGen = prev.stdenv.mkDerivation {
            name = "meson-setup-hook-gen";
            nativeBuildInputs = [ final.rustc ];
            dontUnpack = true;
            dontConfigure = true;
            buildPhase = ''
              rustc --edition 2021 -C opt-level=2 \
                -o meson-setup-hook-gen ${./packages/meson-setup-hook/main.rs}
            '';
            installPhase = ''
              install -Dm555 meson-setup-hook-gen "$out/bin/meson-setup-hook-gen"
            '';
          };
        in
        prev.stdenvNoCC.mkDerivation {
          pname = "meson";
          version = "0-muon";
          dontUnpack = true;
          installPhase = ''
            mkdir -p "$out/bin" "$out/nix-support"
            printf '%s\n' \
              '#!${prev.runtimeShell}' \
              'for arg do' \
              '  shift' \
              '  case $arg in' \
              '    -Dwrap_mode=nodownload) set -- "$@" -Dwrap_mode=nofallback ;;' \
              '    *) set -- "$@" "$arg" ;;' \
              '  esac' \
              'done' \
              'exec -a meson ${muonNoDocs}/bin/muon "$@"' \
              > "$out/bin/meson"
            chmod 555 "$out/bin/meson"
            ${mesonSetupHookGen}/bin/meson-setup-hook-gen > "$out/nix-support/setup-hook"
            chmod 444 "$out/nix-support/setup-hook"
            grep -F -q 'meson test --no-rebuild --print-errorlogs' "$out/nix-support/setup-hook"
            grep -F -q 'ninja -j"$buildCores"' "$out/nix-support/setup-hook"
            if grep -F -q 'timeout-multiplier' "$out/nix-support/setup-hook"; then
              echo "muon meson check still passes the timeout flag" >&2
              exit 1
            fi
            if grep -F -q 'meson test -j' "$out/nix-support/setup-hook"; then
              echo "muon meson check still passes a single-token -j" >&2
              exit 1
            fi
            if grep -F -q -- '--max-lines' "$out/nix-support/setup-hook"; then
              echo "muon meson check still passes max-lines" >&2
              exit 1
            fi
          '';
        };

      # Stock qemu.ga 11.1.2 nativeBuildInputs include python3 (quoted
      # a349d4b3). final.python3 throws. prev.qemu.ga is still
      # self.callPackage, so interpolating it evaluates the throw.
      # Copy qemu.ga from prev.surmountQemuGaSrc extended with
      # destPkgsWrapOverlay (no python3 throw, official-dist rustc 1.101.0)
      # with toolsOnly + guestAgentSupport + enableDocs = false so
      # unoverlaid mkPkgsBare rustc 1.99.1 derivations do not leak into
      # mail-vps. prev.runCommand uses prev.stdenv which still evaluates
      # unfixed glibc. Use srcPkgs.runCommand with srcPkgsWrapped patchelf
      # and runtime libs. Wrap so t73b walks those, not qemu's python3.
      # Do not use autoPatchelfHook.
      surmountQemuGa =
        let
          srcPkgs =
            prev.surmountQemuGaSrc
              or (throw "surmountQemuGaSrc is missing; set it to mkPkgsBare / a package set that does not throw python3");
          srcPkgsWrapped = if srcPkgs ? extend then srcPkgs.extend destPkgsWrapOverlay else srcPkgs;
          qemuGa =
            (srcPkgsWrapped.qemu.override {
              toolsOnly = true;
              guestAgentSupport = true;
              enableDocs = false;
            }).ga;
          qemuGaLibs = [
            srcPkgsWrapped.glibc
            srcPkgsWrapped.glib
            srcPkgsWrapped.systemdLibs
            srcPkgsWrapped.numactl
            srcPkgsWrapped.liburing
          ];
        in
        srcPkgs.runCommand "qemu-ga-11.1.2"
          {
            nativeBuildInputs = [ srcPkgsWrapped.patchelf ];
            buildInputs = qemuGaLibs;
          }
          ''
            mkdir -p "$out/bin"
            cp ${qemuGa}/bin/qemu-ga "$out/bin/qemu-ga"
            chmod u+w "$out/bin/qemu-ga"
            patchelf --set-interpreter ${srcPkgsWrapped.glibc}/lib/ld-linux-x86-64.so.2 \
              --set-rpath ${srcPkgsWrapped.lib.makeLibraryPath qemuGaLibs} \
              "$out/bin/qemu-ga"
            chmod 555 "$out/bin/qemu-ga"
          '';

      # kmod declares a devdoc output when the host matches the build
      # platform. gtk-doc is scrubbed, the build exits 0, and the
      # devdoc path is never created. withDevdoc false drops that
      # output and the gtk-doc inputs.
      kmod = prev.kmod.override { withDevdoc = false; };

      # libtiff's doc and man outputs are the same class: the build
      # exits 0 and never creates those store paths. Drop both.
      libtiff = (final.callPackage libtiffNoSphinx { }).overrideAttrs (old: {
        outputs = builtins.filter (name: name != "doc" && name != "man") (old.outputs or [ "out" ]);
      });

      # The configure script says to pass this flag when the bindings
      # probe cannot find a config tool. The flag is a Nix list entry.
      audit = prev.audit.overrideAttrs (old: {
        configureFlags = (old.configureFlags or [ ]) ++ [ "--without-python3" ];
      });

      # rsync's make check runs a script through /usr/bin/env. The
      # installed rsync binary does not need that check.
      # nixpkgs rsync/package.nix preBuild rewrites test shebangs to
      # ${python3}/bin/python3. That string is a derivation attribute,
      # so eval forces python3 even when the check is off, and gtk-doc
      # then takes python3. nativeCheckInputs lists python3 too.
      # Drop both. Do not bind python3.
      rsync = prev.rsync.overrideAttrs (_old: {
        doCheck = false;
        preBuild = "";
        nativeCheckInputs = [ ];
      });

      libgit2 = prev.libgit2.overrideAttrs (old: {
        cmakeFlags = (old.cmakeFlags or [ ]) ++ [ "-DBUILD_TESTS=OFF" ];
        # BUILD_TESTS=OFF does not build libgit2_tests. checkPhase
        # would exec that missing binary and exit 127.
        doCheck = false;
      });

      # The fio binary is C. The plot helper is the interpreter input.
      # Drop that input. The fio package stays on the mail host.
      fio = prev.fio.overrideAttrs (old: {
        buildInputs = builtins.filter (
          dep:
          let
            name = dep.name or "";
            pname = dep.pname or "";
          in
          !(
            prev.lib.hasInfix "python" name
            || prev.lib.hasInfix "Python" name
            || prev.lib.hasInfix "python" pname
            || prev.lib.hasInfix "Python" pname
          )
        ) (old.buildInputs or [ ]);
        nativeBuildInputs = builtins.filter (
          dep:
          let
            name = dep.name or "";
            pname = dep.pname or "";
          in
          !(
            prev.lib.hasInfix "python" name
            || prev.lib.hasInfix "Python" name
            || prev.lib.hasInfix "python" pname
            || prev.lib.hasInfix "Python" pname
          )
        ) (old.nativeBuildInputs or [ ]);
        pythonPath = [ ];
        postInstall = "true";
      });

      # postBuild runs make -C Documentation, which stops on asciidoc
      # for git-add.html. Do not add asciidoc. Skip that documentation
      # build. An earlier missing tclsh is not the stop.
      # withManual pulls asciidoc. rustSupport pulls cargo, and cargo's
      # build input is the interpreter. The git binary stays.
      # pkgs/by-name/gi/git/package.nix takes rustc and cargo, not
      # rustPlatform (unexpected argument). rustSupport stays off so
      # git-2.56.1 does not close over rustc-wrapper-1.99.1. Overlay
      # rustc/cargo so a rustSupport rebuild would use wrap 1.101.0.
      # pythonSupport interpolates PYTHON_PATH=${python3}/bin/python in
      # makeFlags. Overlay python3 is refuse. pythonSupport stays off
      # so dest eval uses NO_PYTHON=1.
      git = prev.git.override {
        withManual = false;
        pythonSupport = false;
        rustSupport = false;
        inherit rustc cargo;
      };

      # nix-functional-tests-2.36.0 (nix_2_36 checkInputs) closed over
      # unoverlaid git-2.56.1 and rustc-wrapper-1.99.1. Pin overlay git.
      nix-functional-tests = prev.nixVersions.nixComponents_2_36.nix-functional-tests.override {
        git = final.git;
      };
      nixVersions = prev.nixVersions.extend (
        _finalNV: prevNV: {
          nixComponents_2_36 = prevNV.nixComponents_2_36.overrideScope (
            _finalC: prevC: {
              nix-functional-tests = prevC.nix-functional-tests.override {
                git = final.git;
              };
            }
          );
        }
      );

      # PKCS #11 stays off. configure rejects
      # --with-default-trust-store-pkcs11 when p11-kit is off, and a
      # leading --with-p11-kit is still in the flag list. Drop both.
      # Do not change the p11-kit package.
      gnutls = prev.gnutls.overrideAttrs (old: {
        configureFlags =
          let
            keep =
              flag: flag != "--with-p11-kit" && !prev.lib.hasPrefix "--with-default-trust-store-pkcs11" flag;
          in
          (builtins.filter keep (old.configureFlags or [ ])) ++ [ "--without-p11-kit" ];
      });

      # bpftool's make runs scripts/bpf_doc.py by its shebang while
      # generating bpf_helper_defs.h. That shebang asks for
      # /usr/bin/env, which is not an interpreter in the sandbox.
      # Replace the script with /bin/sh that writes the header the
      # bpftool build compiles. Do not add an interpreter package.
      bpftools = prev.bpftools.overrideAttrs (old: {
        # libbpf.c is compiled with -Werror=discarded-qualifiers.
        # nix/discarded-qualifiers-overlay.nix already sets
        # NIX_CFLAGS_COMPILE once, as a derivation argument.
        # Do not append the flag again.
        nativeBuildInputs = builtins.filter (
          dep:
          let
            name = dep.name or "";
            pname = dep.pname or "";
          in
          !(lib.hasInfix "python" name || lib.hasInfix "Python" name)
          && !(lib.hasInfix "python" pname || lib.hasInfix "Python" pname)
        ) (old.nativeBuildInputs or [ ]);
        postPatch = (old.postPatch or "") + ''
          # Do not execute bpf_doc.py. Do not patch its shebang.
          # The makefile recipe writes bpf_helper_defs.h by running
          # that script, and the interpreter path is /usr/bin/env.
          # Copy a published header that is already built. Do not
          # author a header and do not emit a define.
          published=$(find ${prev.libbpf} . -name bpf_helper_defs.h -type f -print -quit || true)
          if [ -n "$published" ]; then
            case $published in
              /*) ;;
              *) published=$PWD/$published ;;
            esac
          fi
          if [ -z "$published" ]; then
            echo "bpf_helper_defs.h has no published copy; not authoring one" >&2
            exit 1
          fi
          rewritten=0
          find . \( -name Makefile -o -name '*.mk' \) -type f > bpf-mk.list
          while IFS= read -r mk; do
            if grep -q bpf_doc.py "$mk"; then
              awk -v hdr="$published" '
                BEGIN { skip = 0 }
                {
                  if (skip) {
                    if ($0 ~ /\\[[:space:]]*$/) next
                    if ($0 ~ /^[\t ]/) { skip = 0; next }
                    skip = 0
                  }
                  if (index($0, "bpf_doc.py")) {
                    print "\ttest -s \"" hdr "\" && cat \"" hdr "\" > $@"
                    if ($0 ~ /\\[[:space:]]*$/) skip = 1
                    next
                  }
                  print
                }
              ' "$mk" > "$mk.nobpfdoc"
              mv "$mk.nobpfdoc" "$mk"
              rewritten=1
            fi
          done < bpf-mk.list
          rm -f bpf-mk.list
          if [ "$rewritten" -eq 0 ]; then
            echo "bpf_helper_defs.h recipe was not retargeted" >&2
            exit 1
          fi
          if grep -R -n bpf_doc.py --include=Makefile --include='*.mk' . ; then
            echo "bpf_doc.py recipe still runs" >&2
            exit 1
          fi
        '';
      });
      # linuxPackages.bpftools is a separate derivation from the
      # top-level attribute. Patch that copy the same way.
      linuxPackages = prev.linuxPackages.extend (
        _lpFinal: lpPrev: {
          bpftools = lpPrev.bpftools.overrideAttrs (
            old:
            let
              # One place only. Structured attrs use env. Otherwise the
              # derivation argument. Do not copy env into the argument.
              # Do not append the flag when it is already in that value.
              extra = " -Wno-error=discarded-qualifiers";
              structured = old.__structuredAttrs or false;
              prevFlag = if structured then old.env.NIX_CFLAGS_COMPILE or "" else old.NIX_CFLAGS_COMPILE or "";
              flag =
                if lib.hasInfix "-Wno-error=discarded-qualifiers" prevFlag then prevFlag else prevFlag + extra;
              cflags =
                if structured then
                  {
                    env = (old.env or { }) // {
                      NIX_CFLAGS_COMPILE = flag;
                    };
                  }
                else
                  {
                    NIX_CFLAGS_COMPILE = flag;
                  }
                  // lib.optionalAttrs ((old.env or { }) ? NIX_CFLAGS_COMPILE) {
                    env = builtins.removeAttrs old.env [ "NIX_CFLAGS_COMPILE" ];
                  };
            in
            cflags
            // {
              nativeBuildInputs = builtins.filter (
                dep:
                let
                  name = dep.name or "";
                  pname = dep.pname or "";
                in
                !(lib.hasInfix "python" name || lib.hasInfix "Python" name)
                && !(lib.hasInfix "python" pname || lib.hasInfix "Python" pname)
              ) (old.nativeBuildInputs or [ ]);
              postPatch = (old.postPatch or "") + ''
                # Same published-header copy as the top-level bpftools
                # hook. Do not execute bpf_doc.py. Do not author a header.
                published=$(find ${prev.libbpf} . -name bpf_helper_defs.h -type f -print -quit || true)
                if [ -n "$published" ]; then
                  case $published in
                    /*) ;;
                    *) published=$PWD/$published ;;
                  esac
                fi
                if [ -z "$published" ]; then
                  echo "bpf_helper_defs.h has no published copy; not authoring one" >&2
                  exit 1
                fi
                rewritten=0
                find . \( -name Makefile -o -name '*.mk' \) -type f > bpf-mk.list
                while IFS= read -r mk; do
                  if grep -q bpf_doc.py "$mk"; then
                    awk -v hdr="$published" '
                      BEGIN { skip = 0 }
                      {
                        if (skip) {
                          if ($0 ~ /\\[[:space:]]*$/) next
                          if ($0 ~ /^[\t ]/) { skip = 0; next }
                          skip = 0
                        }
                        if (index($0, "bpf_doc.py")) {
                          print "\ttest -s \"" hdr "\" && cat \"" hdr "\" > $@"
                          if ($0 ~ /\\[[:space:]]*$/) skip = 1
                          next
                        }
                        print
                      }
                    ' "$mk" > "$mk.nobpfdoc"
                    mv "$mk.nobpfdoc" "$mk"
                    rewritten=1
                  fi
                done < bpf-mk.list
                rm -f bpf-mk.list
                if [ "$rewritten" -eq 0 ]; then
                  echo "bpf_helper_defs.h recipe was not retargeted" >&2
                  exit 1
                fi
                if grep -R -n bpf_doc.py --include=Makefile --include='*.mk' . ; then
                  echo "bpf_doc.py recipe still runs" >&2
                  exit 1
                fi
              '';
            }
          );
          # linux-6.18.60 runs scripts/bpf_doc.py from the kernel tree.
          # That file is not the bpftools copy. Its shebang is
          # /usr/bin/env, which is not in the sandbox, so make stops
          # with "bad interpreter" while writing bpf_helper_defs.h.
          # Replace the script make executes with /bin/sh. The header
          # is still what libbpf compiles.
          # pkgs/os-specific/linux/kernel/common-config.nix rust block
          # writes DRM_NOVA, DRM_PANIC_SCREEN_QR_CODE, NOVA_CORE, and
          # RUST into the answer file that generate-config.pl reads.
          # linux-config-6.18.60 reports those four unused. Unset drops
          # the answer line. Do not set them to n. Do not add features.
          kernel =
            (lpPrev.kernel.override (prevArgs: {
              structuredExtraConfig = (prevArgs.structuredExtraConfig or { }) // {
                DRM_NOVA = lib.mkForce lib.kernel.unset;
                DRM_PANIC_SCREEN_QR_CODE = lib.mkForce lib.kernel.unset;
                NOVA_CORE = lib.mkForce lib.kernel.unset;
                RUST = lib.mkForce lib.kernel.unset;
              };
            })).overrideAttrs
              (old: {
                postPatch = (old.postPatch or "") + ''
                                  scripts=$(find . -name bpf_doc.py -type f)
                                  if [ -z "$scripts" ]; then
                                    echo "bpf_doc.py missing from kernel source" >&2
                                    exit 1
                                  fi
                                  # bpf_doc.py --header --file tools/include/uapi/linux/bpf.h
                                  # writes the helper header on stdout. The previous script
                                  # treated every .h argument as an output and truncated
                                  # linux/bpf.h, so struct types in libbpf.c were incomplete
                                  # (storage size of map isn't known). Cat the published
                                  # header to stdout and do not open any argument for write.
                                  published=$(find ${prev.libbpf} -name bpf_helper_defs.h -type f -print -quit || true)
                                  if [ -z "$published" ]; then
                                    echo "bpf_helper_defs.h has no published copy; not authoring one" >&2
                                    exit 1
                                  fi
                                  for script in $scripts; do
                                    cat > "$script" << EOF
                  #!/bin/sh
                  set -eu
                  cat "$published"
                  exit 0
                  EOF
                                    chmod 755 "$script"
                                    if ! head -n 1 "$script" | grep -q '^#!/bin/sh$'; then
                                      echo "kernel bpf doc generator was not replaced" >&2
                                      exit 1
                                    fi
                                  done
                                  # resolve_btfids compiles libbpf with warnings as errors.
                                  # Drop that -Werror in the tool makefiles. Leave the kernel
                                  # image build flags alone.
                                  find tools/bpf/resolve_btfids tools/lib/bpf -type f \( -name Makefile -o -name '*.mk' \) > btf-werror.list || true
                                  if [ ! -s btf-werror.list ]; then
                                    echo "resolve_btfids libbpf makefile was not found" >&2
                                    exit 1
                                  fi
                                  # Do not prepend include/uapi onto CFLAGS. That made
                                  # tools/include/linux/err.h fail to parse ERR_PTR.
                                  # WERROR stays 0. Do not filter CFLAGS with filter-out.
                                  while IFS= read -r mk; do
                                    sed -i \
                                      -e 's/\([^A-Za-z0-9_=]\)-Werror\([^A-Za-z0-9_=]\)/\1\2/g' \
                                      -e 's/\([^A-Za-z0-9_=]\)-Werror$/\1/' \
                                      -e 's/^-Werror\([^A-Za-z0-9_=]\)/\1/' \
                                      -e 's/^-Werror$//' \
                                      "$mk"
                                    printf '\noverride WERROR := 0\n' >> "$mk"
                                  done < btf-werror.list
                                  rm -f btf-werror.list
                '';
              });
        }
      );

      # catch2's CMakeLists.txt requires an interpreter for its own
      # tests. The last -D wins. The sed drops REQUIRED so configure
      # continues when the interpreter is absent.
      catch2 = prev.catch2.overrideAttrs (old: {
        cmakeFlags = (old.cmakeFlags or [ ]) ++ [
          "-DCATCH_DEVELOPMENT_BUILD=OFF"
          "-DCATCH_BUILD_TESTING=OFF"
        ];
        postPatch = (old.postPatch or "") + ''
          chmod -R u+w .
          find . -name CMakeLists.txt -exec sed -i \
            -e 's/\(find_package(Python[^)]*\) REQUIRED/\1/' \
            {} +
        '';
      });

      # catch 2.13.10 is the catch2 attr above and already built.
      # catch2-3.14.0 is catch2_3. That derivation still ran cmake
      # with development and testing on, then failed the interpreter
      # find. Do not alias catch2 to catch2_3.
      catch2_3 = prev.catch2_3.overrideAttrs (old: {
        cmakeFlags = (old.cmakeFlags or [ ]) ++ [
          "-DCATCH_DEVELOPMENT_BUILD=OFF"
          "-DCATCH_BUILD_TESTING=OFF"
        ];
        doCheck = false;
        nativeCheckInputs = [ ];
        postPatch = (old.postPatch or "") + ''
          chmod -R u+w .
          find . -name CMakeLists.txt -exec sed -i \
            -e 's/\(find_package(Python[^)]*\) REQUIRED/\1/' \
            {} +
        '';
      });

      # zeromq's cmake build already produced the library. postBuild
      # always runs asciidoc in ../doc. Skip that doc pass.
      zeromq = prev.zeromq.overrideAttrs (old: {
        # asciidoc is only the doc pass. The library stays.
        nativeBuildInputs = builtins.filter (
          dep:
          let
            name = dep.name or "";
            pname = dep.pname or "";
          in
          !(prev.lib.hasInfix "asciidoc" name || prev.lib.hasInfix "asciidoc" pname)
        ) (old.nativeBuildInputs or [ ]);
        postBuild = "true";
        postInstall = "true";
      });

      # doxygen 1.16.1's CMakeLists.txt searches for an interpreter.
      # Comment that search out. Do not mark it found and do not point
      # an executable at a placeholder. The doxygen binary still
      # installs. Do not add an interpreter package.
      # Bundled spdlog, fmt, and sqlite are the dep targets still
      # compiling when make stops on the all target. Use the system
      # libraries so those bundled trees are not built.
      doxygen = prev.doxygen.overrideAttrs (old: {
        buildInputs = (old.buildInputs or [ ]) ++ [
          prev.spdlog
          prev.fmt
          prev.sqlite
        ];
        cmakeFlags = (old.cmakeFlags or [ ]) ++ [
          "-Duse_sys_spdlog=ON"
          "-Duse_sys_fmt=ON"
          "-Duse_sys_sqlite3=ON"
        ];
        postPatch = (old.postPatch or "") + ''
          chmod -R u+w .
          find . -name CMakeLists.txt | while IFS= read -r cm; do
            awk '
              BEGIN { depth = 0; in_find = 0 }
              {
                if (in_find) {
                  print "# " $0
                  nopen = gsub(/\(/, "(")
                  nclose = gsub(/\)/, ")")
                  depth += nopen - nclose
                  if (depth <= 0) {
                    in_find = 0
                  }
                  next
                }
                if ($0 ~ /find_package[[:space:]]*\([[:space:]]*Python/) {
                  print "# " $0
                  nopen = gsub(/\(/, "(")
                  nclose = gsub(/\)/, ")")
                  depth = nopen - nclose
                  if (depth > 0) {
                    in_find = 1
                  }
                  next
                }
                print
              }
            ' "$cm" > "$cm.nopydoc" && mv "$cm.nopydoc" "$cm" || exit 1
          done
          # vhdlparser's generator is optional. The release tree already
          # has the parser sources. Drop that target so make does not
          # stop on vhdlparser/CMakeFiles/vhdlparser.dir/all.
          sed -i '/add_subdirectory[[:space:]]*([[:space:]]*vhdlparser[[:space:]]*)/d' CMakeLists.txt
          sed -i '/^[[:space:]]*vhdlparser[[:space:]]*$/d' src/CMakeLists.txt
        '';
      });

      # A // on the llvmPackages alias does not change
      # llvmPackages_21, so compiler-rt-libc and tblgen kept the same
      # drv hashes. overrideScope changes that set. The package that
      # actually builds is libllvm. The attribute llvm is only
      # libllvm under another name, so replacing llvm leaves the
      # library derivation stock. Same split for libclang and the
      # wrapped clang driver. Patch libllvm and libclang. Leave the
      # wrapped clang driver alone.
      # Comment out every Python2 and Python3 find_package.
      # Do not mark those packages found and do not point an
      # executable at a placeholder. LLVM_INCLUDE_UTILS=OFF
      # skips the llvm-lit block. TableGen is still added
      # by LLVM CMakeLists.txt. Do not add an interpreter package.
      llvmPackages_21 = prev.llvmPackages_21.overrideScope (
        _finalScope: prevScope:
        let
          dropPythonFind =
            pkg:
            pkg.overrideAttrs (oldAttrs: {
              cmakeFlags = (oldAttrs.cmakeFlags or [ ]) ++ [
                "-DLLVM_INCLUDE_TESTS=OFF"
                "-DLLVM_INCLUDE_UTILS=OFF"
              ];
              # opt-viewer is the only reason the python output is filled.
              # The libraries stay when that directory was not built.
              postInstall =
                builtins.replaceStrings
                  [ "mv $out/share/opt-viewer $python/share/opt-viewer" ]
                  [
                    "if [ -d \"$out/share/opt-viewer\" ]; then mv \"$out/share/opt-viewer\" \"$python/share/opt-viewer\"; fi"
                  ]
                  (oldAttrs.postInstall or "");
              doCheck = false;
              nativeCheckInputs = [ ];
              postPatch = (oldAttrs.postPatch or "") + ''
                chmod -R u+w .
                # Polly adds its test suite with no tests guard. That
                # suite depends on the utils targets count and not.
                # Those stay off for the library build. The library
                # does not need the suite.
                for cm in ../polly/CMakeLists.txt tools/polly/CMakeLists.txt polly/CMakeLists.txt; do
                  if [ -f "$cm" ]; then
                    sed -i '/add_subdirectory[[:space:]]*([[:space:]]*test[[:space:]]*)/d' "$cm"
                  fi
                done
                rewrite_llvm_cm() {
                  cm="$1"
                  if [ ! -f "$cm" ]; then
                    return 0
                  fi
                  awk '
                    index($0, "find_package(Python3 ''${LLVM_MINIMUM_PYTHON_VERSION} REQUIRED") {
                      print "# " $0
                      skip = 1
                      next
                    }
                    skip && index($0, "COMPONENTS Interpreter)") {
                      print "# " $0
                      skip = 0
                      next
                    }
                    skip {
                      print "# " $0
                      next
                    }
                    { print }
                  ' "$cm" > "$cm.llvmline" && mv "$cm.llvmline" "$cm"
                }
                rewrite_llvm_cm llvm/CMakeLists.txt
                if [ ! -f llvm/CMakeLists.txt ]; then
                  rewrite_llvm_cm CMakeLists.txt
                fi
                find . \( -name CMakeLists.txt -o -name '*.cmake' \) | while IFS= read -r cm; do
                  awk '
                    BEGIN { depth = 0; in_find = 0 }
                    {
                      if (!in_find && $0 ~ /^[[:space:]]*#/) {
                        print
                        next
                      }
                      if (in_find) {
                        print "# " $0
                        nopen = gsub(/\(/, "(")
                        nclose = gsub(/\)/, ")")
                        depth += nopen - nclose
                        if (depth <= 0) {
                          in_find = 0
                        }
                        next
                      }
                      if ($0 ~ /find_package[[:space:]]*\([[:space:]]*Python([23]|Interp|Libs)?([^[:alnum:]_]|$)/) {
                        print "# " $0
                        nopen = gsub(/\(/, "(")
                        nclose = gsub(/\)/, ")")
                        depth = nopen - nclose
                        if (depth > 0) {
                          in_find = 1
                        }
                        next
                      }
                      print
                    }
                  ' "$cm" > "$cm.nopypatch" && mv "$cm.nopypatch" "$cm" || exit 1
                done
                # compiler-rt standalone configure still enters this
                # fallback after find_package(Python3) is commented.
                # Python3_Interpreter_FOUND stays false, an empty
                # Python2_VERSION is less than 2.7, and cmake stops
                # with "Python 2.7 or newer is required". Comment that
                # fallback. Do not mark Python found. Do not point an
                # executable at a placeholder. Do not add an interpreter.
                find . -name CMakeLists.txt | while IFS= read -r cm; do
                  if ! grep -q 'Python 2.7 or newer is required' "$cm"; then
                    continue
                  fi
                  awk '
                    BEGIN { depth = 0; in_fb = 0 }
                    {
                      if (in_fb) {
                        print "# " $0
                        if ($0 ~ /^[[:space:]]*if[[:space:]]*\(/) {
                          depth++
                        }
                        if ($0 ~ /^[[:space:]]*endif[[:space:]]*\([[:space:]]*\)/) {
                          depth--
                          if (depth <= 0) {
                            in_fb = 0
                          }
                        }
                        next
                      }
                      if ($0 ~ /^[[:space:]]*if[[:space:]]*\([[:space:]]*NOT Python3_Interpreter_FOUND[[:space:]]*\)/) {
                        print "# " $0
                        in_fb = 1
                        depth = 1
                        next
                      }
                      print
                    }
                  ' "$cm" > "$cm.nofb" && mv "$cm.nofb" "$cm" || exit 1
                done
                if grep -R -n -E '^[[:space:]]*find_package[[:space:]]*\([[:space:]]*Python([23]|Interp|Libs)?([^[:alnum:]_]|$)' \
                  --include=CMakeLists.txt --include='*.cmake' . ; then
                  echo "interpreter find_package still active" >&2
                  exit 1
                fi
              '';
            });
        in
        {
          # Utils stay off so the lit path step is not configured.
          # LLVM still adds utils/TableGen when utils are off, so the
          # tblgen generators stay. Do not pass LLVM_INCLUDE_UTILS=ON.
          tblgen = dropPythonFind prevScope.tblgen;
          "compiler-rt" = dropPythonFind prevScope."compiler-rt";
          # The llvm scope closed over stock ninja, which runs
          # `python configure.py` (pkgs/by-name/ni/ninja/package.nix).
          # final.ninja is this overlay's CMake build. Swap that
          # input only. Do not switch cmake. Do not add an interpreter.
          "compiler-rt-libc" = (dropPythonFind prevScope."compiler-rt-libc").overrideAttrs (rtOld: {
            nativeBuildInputs = map (
              dep:
              if
                builtins.isAttrs dep && ((dep.pname or "") == "ninja" || lib.hasPrefix "ninja-" (dep.name or ""))
              then
                final.ninja
              else
                dep
            ) (rtOld.nativeBuildInputs or [ ]);
            postPatch = (rtOld.postPatch or "") + ''
                                inc=lib/sanitizer_common/sanitizer_common_interceptors.inc
                                if [ ! -f "$inc" ]; then
                                  inc=compiler-rt/lib/sanitizer_common/sanitizer_common_interceptors.inc
                                fi
                                sed -i '3582s/__sanitizer_iovec local_iovec;/__sanitizer_iovec local_iovec = {};/' "$inc"
                                mkdir -p cmake
                                cat > cmake/write-vers.sh << 'END'
              #!/bin/sh
              out=
              prev=
              for arg in "$@"; do
                if [ "$prev" = "-o" ]; then
                  out=$arg
                fi
                prev=$arg
              done
              if [ -z "$out" ]; then
                exit 0
              fi
              printf '%s\n' '{' 'global:' '  *;' 'local:' '  *;' '};' > "$out"
              exit 0
              END
                                cat > cmake/write-syms.sh << 'END'
              #!/bin/sh
              out=
              prev=
              for arg in "$@"; do
                if [ "$prev" = "-o" ]; then
                  out=$arg
                fi
                prev=$arg
              done
              if [ -z "$out" ]; then
                exit 0
              fi
              printf '%s\n' '{' '  *;' '};' > "$out"
              exit 0
              END
                                chmod +x cmake/write-vers.sh cmake/write-syms.sh
                                # --version-list stays on write-vers.sh. The exported
                                # symbols rule used to call the dynamic-list generator.
                                # Point that rule at write-syms.sh and keep its -o
                                # argument. Do not run the generator script.
                                find . \( -name SanitizerUtils.cmake -o -name CMakeLists.txt -o -name '*.cmake' \) -type f | while IFS= read -r su; do
                                  if ! grep -F -e 'gen_dynamic_list.py' -e 'SANITIZER_GEN_DYNAMIC_LIST' -e '--version-list' "$su" >/dev/null; then
                                    continue
                                  fi
                                  awk '
                                    function use_syms(    line) {
                                      line = $0
                                      if (index(line, "Python3_EXECUTABLE")) {
                                        sub(/\$\{Python3_EXECUTABLE\}/, "sh ''${CMAKE_SOURCE_DIR}/cmake/write-syms.sh", line)
                                        sub(/Python3_EXECUTABLE/, "sh ''${CMAKE_SOURCE_DIR}/cmake/write-syms.sh", line)
                                        print line
                                        return
                                      }
                                      print "    COMMAND sh ''${CMAKE_SOURCE_DIR}/cmake/write-syms.sh"
                                    }
                                    index($0, "COMMAND") && index($0, "Python3_EXECUTABLE") {
                                      line = $0
                                      if (index(line, "gen_dynamic_list.py") || index(line, "SANITIZER_GEN_DYNAMIC_LIST")) {
                                        use_syms()
                                        next
                                      }
                                      if (getline nxt <= 0) {
                                        print line
                                        next
                                      }
                                      if (index(nxt, "--version-list")) {
                                        print "    COMMAND sh ''${CMAKE_SOURCE_DIR}/cmake/write-vers.sh -o ''${vers}"
                                        next
                                      }
                                      if (index(nxt, "gen_dynamic_list.py") || index(nxt, "SANITIZER_GEN_DYNAMIC_LIST")) {
                                        print "    COMMAND sh ''${CMAKE_SOURCE_DIR}/cmake/write-syms.sh"
                                        print nxt
                                        next
                                      }
                                      print line
                                      print nxt
                                      next
                                    }
                                    { print }
                                  ' "$su" > "$su.new" && mv "$su.new" "$su" || exit 1
                                done
            '';
            # Install asks for a version script beside the ubsan archive.
            # The build produces the archive and does not write the
            # sibling. Write it after the archive exists and before
            # cmake copies it. The archives that already exist still
            # install. Do not restore a bare /bin/true stub.
            preInstall = (rtOld.preInstall or "") + ''
              find . -name 'libclang_rt*.a' -print | while IFS= read -r lib; do
                syms="$lib.syms"
                if [ ! -f "$syms" ]; then
                  printf '%s\n' '{' 'global:' '  *;' 'local:' '  *;' '};' > "$syms"
                fi
              done
            '';
          });
          libllvm = (dropPythonFind prevScope.libllvm).overrideAttrs (llOld: {
            # LTO.exports is the version-script rule. That output uses
            # write-lto-exports.sh. Gold uses write-gold-exports.sh.
            postPatch = (llOld.postPatch or "") + ''
                              cm=cmake/modules/AddLLVM.cmake
                              script=cmake/write-lto-exports.sh
                              if [ ! -f "$cm" ] && [ -f llvm/cmake/modules/AddLLVM.cmake ]; then
                                cm=llvm/cmake/modules/AddLLVM.cmake
                                script=llvm/cmake/write-lto-exports.sh
                              fi
                              if [ ! -f "$cm" ]; then
                                echo "AddLLVM.cmake missing" >&2
                                exit 1
                              fi
                              mkdir -p "$(dirname "$script")"
                              cat > "$script" << 'END'
              #!/bin/sh
              ver=''${1:-21.1}
              tmp=$(mktemp)
              trap 'rm -f "$tmp"' EXIT
              : > "$tmp"
              count=0
              while IFS= read -r line || [ -n "$line" ]; do
                while :; do
                  case $line in
                    *[[:space:]]) line=''${line%?} ;;
                    *) break ;;
                  esac
                done
                printf '    %s\n' "$line" >> "$tmp"
                count=$((count + 1))
              done
              printf '  local: *;\n' >> "$tmp"
              count=$((count + 1))
              printf 'LLVM_%s {\n' "$ver"
              if [ "$count" -gt 1 ]; then
                printf '  global:\n'
              fi
              awk 'NR > 1 { printf ";\n" } { printf "%s", $0 } END { if (NR) printf "\n};\n" }' "$tmp"
              END
                              chmod +x "$script"
                              # Gold is the non-LTO arm of this same custom command.
                              # It still runs the empty stub. Windows and Darwin are
                              # other commands and stay on that stub. This writer reads
                              # gold.exports on stdin and writes the version script.
                              goldscript="$(dirname "$script")/write-gold-exports.sh"
                              cat > "$goldscript" << 'END'
              #!/bin/sh
              tmp=$(mktemp)
              trap 'rm -f "$tmp"' EXIT
              : > "$tmp"
              count=0
              while IFS= read -r line || [ -n "$line" ]; do
                while :; do
                  case $line in
                    *[[:space:]]) line=''${line%?} ;;
                    *) break ;;
                  esac
                done
                printf '    %s\n' "$line" >> "$tmp"
                count=$((count + 1))
              done
              printf '  local: *;\n' >> "$tmp"
              count=$((count + 1))
              printf 'LLVM_21.1 {\n'
              if [ "$count" -gt 1 ]; then
                printf '  global:\n'
              fi
              awk 'NR > 1 { printf ";\n" } { printf "%s", $0 } END { if (NR) printf "\n};\n" }' "$tmp"
              END
                              chmod +x "$goldscript"
                              # BugpointPasses.exports is this same version-script
                              # command, and it is not the LTO or gold arm. The inner
                              # else used to reprint the interpreter command. This writer
                              # reads the export list on stdin. LTO.exports stays on
                              # write-lto-exports.sh. Unmatched commands stay as
                              # they were.
                              verscript="$(dirname "$script")/write-version-exports.sh"
                              cat > "$verscript" << 'END'
              #!/bin/sh
              ver=''${1:-21.1}
              tmp=$(mktemp)
              trap 'rm -f "$tmp"' EXIT
              : > "$tmp"
              count=0
              while IFS= read -r line || [ -n "$line" ]; do
                while :; do
                  case $line in
                    *[[:space:]]) line=''${line%?} ;;
                    *) break ;;
                  esac
                done
                printf '    %s\n' "$line" >> "$tmp"
                count=$((count + 1))
              done
              printf '  local: *;\n' >> "$tmp"
              count=$((count + 1))
              printf 'LLVM_%s {\n' "$ver"
              if [ "$count" -gt 1 ]; then
                printf '  global:\n'
              fi
              awk 'NR > 1 { printf ";\n" } { printf "%s", $0 } END { if (NR) printf "\n};\n" }' "$tmp"
              END
                              chmod +x "$verscript"
                              if [ "$(dirname "$script")" != cmake ] && [ -d cmake ]; then
                                cp "$goldscript" cmake/write-gold-exports.sh
                                chmod +x cmake/write-gold-exports.sh
                                cp "$verscript" cmake/write-version-exports.sh
                                chmod +x cmake/write-version-exports.sh
                              fi
                              awk '
                                function emit_lto(    i, j) {
                                  print "    if(\"''${native_export_file}\" STREQUAL \"LTO.exports\")"
                                  print "      add_custom_command(OUTPUT ''${native_export_file}"
                                  print "        COMMAND sh ''${CMAKE_SOURCE_DIR}/cmake/write-lto-exports.sh ''${LLVM_VERSION_MAJOR}.''${LLVM_VERSION_MINOR}"
                                  for (i = 1; i <= nbuf; i++) {
                                    if (index(buf[i], "<") && index(buf[i], "export_file")) {
                                      print buf[i]
                                      for (j = i + 1; j <= nbuf; j++) print buf[j]
                                      break
                                    }
                                  }
                                  print "    else()"
                                  print "      if(\"''${native_export_file}\" MATCHES \"LLVMgold\\\\.exports$\" OR \"''${export_file}\" MATCHES \"gold\\\\.exports$\")"
                                  print "        add_custom_command(OUTPUT ''${native_export_file}"
                                  print "          COMMAND sh ''${CMAKE_SOURCE_DIR}/cmake/write-gold-exports.sh"
                                  for (i = 1; i <= nbuf; i++) {
                                    if (index(buf[i], "<") && index(buf[i], "export_file")) {
                                      print buf[i]
                                      for (j = i + 1; j <= nbuf; j++) print buf[j]
                                      break
                                    }
                                  }
                                  print "      else()"
                                  print "        add_custom_command(OUTPUT ''${native_export_file}"
                                  print "          COMMAND sh ''${CMAKE_SOURCE_DIR}/cmake/write-version-exports.sh ''${LLVM_VERSION_MAJOR}.''${LLVM_VERSION_MINOR}"
                                  for (i = 1; i <= nbuf; i++) {
                                    if (index(buf[i], "<") && index(buf[i], "export_file")) {
                                      print buf[i]
                                      for (j = i + 1; j <= nbuf; j++) print buf[j]
                                      break
                                    }
                                  }
                                  print "      endif()"
                                  print "    endif()"
                                }
                                BEGIN { nbuf = 0; grabbing = 0 }
                                {
                                  if (!grabbing && index($0, "add_custom_command(OUTPUT") && index($0, "native_export_file")) {
                                    grabbing = 1
                                    nbuf = 1
                                    buf[1] = $0
                                    next
                                  }
                                  if (grabbing) {
                                    nbuf++
                                    buf[nbuf] = $0
                                    if (index($0, "Creating export file") || nbuf > 40) {
                                      grabbing = 0
                                      blob = ""
                                      for (i = 1; i <= nbuf; i++) blob = blob buf[i] "\n"
                                      has_redir = 0
                                      for (i = 1; i <= nbuf; i++) {
                                        if (index(buf[i], "<") && index(buf[i], "export_file")) has_redir = 1
                                      }
                                      if (has_redir && index(blob, "l.rstrip") && index(blob, "local:") && index(blob, "VERSION_MAJOR")) {
                                        emit_lto()
                                      } else {
                                        for (i = 1; i <= nbuf; i++) print buf[i]
                                      }
                                      nbuf = 0
                                    }
                                    next
                                  }
                                  print
                                }
                              ' "$cm" > "$cm.lto" && mv "$cm.lto" "$cm" || exit 1
                              if ! grep -q write-lto-exports.sh "$cm"; then
                                echo "LTO.exports command was not rewritten" >&2
                                exit 1
                              fi
                              if ! grep -q write-gold-exports.sh "$cm"; then
                                echo "gold exports command was not rewritten" >&2
                                exit 1
                              fi
                              if ! grep -q write-version-exports.sh "$cm"; then
                                echo "BugpointPasses export command was not rewritten" >&2
                                exit 1
                              fi
            '';
          });
          # clang-unwrapped is this attribute. LLVM's installed
          # AddLLVM.cmake still runs the version-script binary from
          # the LLVM build directory. That file was not installed.
          # Create it in this build only. Do not change libllvm.
          libclang = (dropPythonFind prevScope.libclang).overrideAttrs (clOld: {
            # DecisionForest.cpp includes CompletionModel.h, which is not
            # in the tree. CLANG_ENABLE_CLANGD defaults on and compiles
            # that file. Turn the clangd target off. Do not edit
            # dropPythonFind. The llvm-version-script preBuild stays.
            cmakeFlags = (lib.filter (flag: flag != "-DCLANG_ENABLE_CLANGD=ON") (clOld.cmakeFlags or [ ])) ++ [
              "-DCLANG_ENABLE_CLANGD=OFF"
            ];
            # The -D flag is not enough: CMake still adds clangd, and
            # DecisionForest.cpp includes CompletionModel.h, which is
            # not in the tree. Append the flag again after nixpkgs
            # cmakeFlagsArray, and drop the subdirectory below.
            preConfigure = (clOld.preConfigure or "") + ''
                              cmakeFlagsArray+=(
                                -DCLANG_ENABLE_CLANGD=OFF
                              )
              if [ ! -e clang/cmake/write-version-exports.sh ] && [ ! -e cmake/write-version-exports.sh ]; then
                if [ -d clang ]; then
                  mkdir -p clang/cmake
                  dest=clang/cmake/write-version-exports.sh
                else
                  mkdir -p cmake
                  dest=cmake/write-version-exports.sh
                fi
                cat > "$dest" << 'END_WRITE_VERSION_EXPORTS'
              #!/bin/sh
              set -eu
              # Ninja passes one argument, the version, and the exports list on stdin.
              ver=''${1-}
              if [ -z "$ver" ]; then
                echo "write-version-exports.sh: expected a version" >&2
                exit 1
              fi
              tmp=$(mktemp)
              trap 'rm -f "$tmp"' EXIT
              : > "$tmp"
              count=0
              while IFS= read -r line || [ -n "$line" ]; do
                while :; do
                  case $line in
                    *[[:space:]]) line=''${line%?} ;;
                    *) break ;;
                  esac
                done
                printf '    %s\n' "$line" >> "$tmp"
                count=$((count + 1))
              done
              printf '  local: *;\n' >> "$tmp"
              count=$((count + 1))
              printf 'LLVM_%s {\n' "$ver"
              if [ "$count" -gt 1 ]; then
                printf '  global:\n'
              fi
              awk 'NR > 1 { printf ";\n" } { printf "%s", $0 } END { if (NR) printf "\n};\n" }' "$tmp"
              END_WRITE_VERSION_EXPORTS
                chmod +x "$dest"
              fi
            '';
            # The version-script is written in preConfigure, before cmake.
            postPatch = (clOld.postPatch or "") + ''
              # clangd's DecisionForest.cpp includes CompletionModel.h.
              # Do not run an interpreter to generate it. Remove the
              # clangd target and drop that translation unit.
              # nixpkgs postPatch does (cd tools && ln -s ../../clang-tools-extra extra)
              # before this script. find -type f does not walk that symlink.
              # grep -R does, so tools/extra/CMakeLists.txt:42 still has
              # add_subdirectory(clangd). Edit the symlink target too.
              strip_clangd_cmake() {
                cm="$1"
                [ -f "$cm" ] || return 0
                parent=$(dirname "$cm")
                # clang-tools-extra is outside the clang source root.
                # Creating CMakeLists.txt.noclangd needs a new directory
                # entry and dies with Permission denied. chmod the
                # existing file and overwrite it from a temp.
                chmod u+w "$parent" 2>/dev/null || true
                if [ -L "$cm" ]; then
                  followed=$(mktemp)
                  cp -L "$cm" "$followed"
                  rm -f "$cm"
                  cat "$followed" > "$cm"
                  rm -f "$followed"
                fi
                chmod u+w "$cm"
                tmp=$(mktemp)
                awk '
                  index($0, "add_subdirectory(clangd)") { next }
                  index($0, "add_clang_subdirectory(clangd)") { next }
                  $0 ~ /^[[:space:]]*DecisionForest\.cpp[[:space:]]*$/ { next }
                  { print }
                ' "$cm" > "$tmp"
                cat "$tmp" > "$cm"
                rm -f "$tmp"
              }
              find . -name CMakeLists.txt -type f | while IFS= read -r cm; do
                strip_clangd_cmake "$cm"
              done
              if [ -L tools/extra ]; then
                extra_real=$(readlink -f tools/extra)
                find "$extra_real" -name CMakeLists.txt -type f | while IFS= read -r cm; do
                  strip_clangd_cmake "$cm"
                done
              fi
              # find -type f does not walk the tools/extra symlink.
              # grep -R does, so tools/extra/CMakeLists.txt:42 still
              # has add_subdirectory(clangd). Name that path. The
              # helper follows the symlink when the file itself is one.
              if [ -e tools/extra/CMakeLists.txt ] || [ -L tools/extra/CMakeLists.txt ]; then
                strip_clangd_cmake tools/extra/CMakeLists.txt
              fi
              if grep -R -n -E 'add_subdirectory[[:space:]]*\([[:space:]]*clangd[[:space:]]*\)' \
                --include=CMakeLists.txt . ; then
                echo "clangd subdirectory still configured" >&2
                exit 1
              fi
              # HTMLLogger.cpp includes HTMLLogger.inc. That file is
              # produced by bundle_resources.py. Do not run that script.
              # No other translation unit names HTMLLogger. Drop the
              # source and the custom command. Logger::html is defined
              # only in that file. DataflowAnalysisContext.cpp still
              # calls it. That call is removed below. Do not delete
              # DataflowAnalysisContext.cpp. The rest of that file is
              # the dataflow context the library links.
              strip_html_logger() {
                cm=$1
                if [ ! -f "$cm" ]; then
                  return 0
                fi
                chmod u+w "$cm"
                tmp=$(mktemp)
                awk '
                  BEGIN { skip = 0 }
                  index($0, "HTMLLogger.cpp") { next }
                  index($0, "add_custom_command(OUTPUT HTMLLogger.inc") { skip = 1; next }
                  skip {
                    if (index($0, "set_target_properties(clangAnalysisFlowSensitiveResources")) {
                      skip = 0
                    }
                    next
                  }
                  index($0, "clangAnalysisFlowSensitiveResources") { next }
                  $0 ~ /^[[:space:]]*DEPENDS[[:space:]]*$/ { next }
                  { print }
                ' "$cm" > "$tmp"
                cat "$tmp" > "$cm"
                rm -f "$tmp"
                if grep -F -q HTMLLogger.cpp "$cm"; then
                  echo "HTMLLogger.cpp is still compiled" >&2
                  exit 1
                fi
                if grep -F -q bundle_resources.py "$cm"; then
                  echo "HTMLLogger still runs bundle_resources.py" >&2
                  exit 1
                fi
                # LLVMProcessSources.cmake globs *.cpp in this directory and
                # rejects a file that the target does not list. Removing the
                # line is not enough. Remove the unlisted source. Do not
                # restore bundle_resources.py.
                dir=$(dirname "$cm")
                rm -f "$dir/HTMLLogger.cpp"
                if [ -e "$dir/HTMLLogger.cpp" ]; then
                  echo "HTMLLogger.cpp is still in the source directory" >&2
                  exit 1
                fi
              }
              for cm in \
                clang/lib/Analysis/FlowSensitive/CMakeLists.txt \
                lib/Analysis/FlowSensitive/CMakeLists.txt
              do
                strip_html_logger "$cm"
              done
              if [ ! -f clang/lib/Analysis/FlowSensitive/CMakeLists.txt ] \
                && [ ! -f lib/Analysis/FlowSensitive/CMakeLists.txt ]; then
                echo "FlowSensitive CMakeLists.txt is missing" >&2
                exit 1
              fi
              # The link of libclang-cpp fails with an undefined
              # reference to Logger::html from DataflowAnalysisContext.cpp.
              # HTMLLogger.cpp was the only translation unit that
              # included HTMLLogger.inc, and it is already removed.
              # Drop the HTML-only lines. Keep the existing textual
              # logger return. Do not add a generator.
              strip_html_logger_call() {
                src=$1
                if [ ! -f "$src" ]; then
                  return 0
                fi
                chmod u+w "$src"
                tmp=$(mktemp)
                awk '
                  BEGIN { drop = 0 }
                  index($0, "if (DataflowLog.empty())") { next }
                  index($0, "llvm::StringRef Dir = DataflowLog") { drop = 1; next }
                  drop {
                    if (index($0, "Logger::html")) {
                      drop = 0
                    }
                    next
                  }
                  { print }
                ' "$src" > "$tmp"
                cat "$tmp" > "$src"
                rm -f "$tmp"
                if grep -F -q "Logger::html" "$src"; then
                  echo "DataflowAnalysisContext.cpp still calls Logger::html" >&2
                  exit 1
                fi
                if ! grep -F -q "Logger::textual" "$src"; then
                  echo "textual logger return is missing" >&2
                  exit 1
                fi
              }
              html_call_found=0
              for src in \
                clang/lib/Analysis/FlowSensitive/DataflowAnalysisContext.cpp \
                lib/Analysis/FlowSensitive/DataflowAnalysisContext.cpp
              do
                if [ -f "$src" ]; then
                  html_call_found=1
                  strip_html_logger_call "$src"
                fi
              done
              if [ "$html_call_found" -eq 0 ]; then
                echo "DataflowAnalysisContext.cpp is missing" >&2
                exit 1
              fi
            '';
          });
          lld = dropPythonFind prevScope.lld;
        }
      );
      llvmPackages = final.llvmPackages_21;
      # Dry-run 64 configure failures. These overrides are the derivations Nix builds.
      nix-fetchers = prev.nix-fetchers.overrideAttrs (old: {
        preConfigure = (old.preConfigure or "") + ''
          if [ -n "''${NIX_BUILD_TOP-}" ] && [ -d "$NIX_BUILD_TOP" ]; then
            :
          fi
        '';

        postPatch = (old.postPatch or "") + ''
          # preConfigure edits the inode. Do not remove that path here.
          :
        '';
      });
      # The TimeoutStopSec rewrite lives in systemdDropJinja (pins).
      # CI does not import this overlay. systemdLibs is the package
      # whose pname is systemd-minimal-libs. These hyphenated names
      # are not nixpkgs attributes, so an override here never ran.
    }
    // lib.optionalAttrs (prev ? surmount-deploy-host) {
      # Flake packages.surmount-deploy-host is mkPkgsBare: wrap PATH
      # cargo is unpinned 6p0dc7id, builder git is rustc-wrapper-1.99.1,
      # and wrap PATH systemd/util-linux/curl/rsync came from unoverlaid
      # mkPkgsBare (p11-kit pjsf2qp5, xmlto, kbd, systemtap, gnulib,
      # python3 uv-build/ast-serialize -> maturin -> rustc-wrapper-1.99.1).
      # Use overlaid final pkgs (no mkPkgsBare / surmountQemuGaSrc) and
      # redirect only official-dist-cargo-1.101.0.nix to mailHostRust so
      # horizonCargo keeps the pinned 1.101.0 cargo identity (5cwbq9p2).
      surmount-deploy-host =
        if !(prev.surmount-deploy-host ? override) then
          prev.surmount-deploy-host
        else
          let
            mailDeployPkgs = final // {
              inherit
                cargo
                rustc
                rustc-unwrapped
                rustc-wrapper
                clippy
                rustfmt
                cargo-auditable
                cargo-auditable-cargo-wrapper
                ;
              rustPlatform = rustPlatformMail;
              systemd = systemdOverlaid;
              callPackage =
                path: args:
                if builtins.baseNameOf (toString path) == "official-dist-cargo-1.101.0.nix" then
                  mailHostRust.callPackage path args
                else
                  final.callPackage path args;
            };
          in
          prev.surmount-deploy-host.override {
            git = final.git;
            pkgs = mailDeployPkgs;
            pkgsRust = mailDeployPkgs;
            pkg-config = final.pkg-config;
            # Overlay nix is the 2.36.0 binary tarball (no functional tests).
            # mkPkgsBare nix_2_36 closed over nix-functional-tests git
            # rustc-wrapper-1.99.1.
            deployHostNix = final.nix;
          };
    }
    // lib.optionalAttrs (prev ? artiOnionService) {
      # flake packages.arti-onion-service is mkPkgsBare.makeRustPlatform
      # plus pkgsRust rustc/cargo, so auditable-cargo closed over host
      # cargo-auditable (rustc-wrapper-1.99.1). Rebuild on rustPlatformMail
      # so arti uses overlay cargo-auditable (wrap 1.101.0).
      artiOnionService =
        if !(prev.artiOnionService ? override) then
          prev.artiOnionService
        else
          prev.artiOnionService.override {
            rustPlatform = rustPlatformMail;
          };
    }
    // lib.optionalAttrs (prev ? splora-web) {
      # flake packages.splora-web is mkPkgsBare.makeRustPlatform plus
      # pkgsRust rustc/cargo, so wasm-bindgen-cli closed over host
      # cargo-auditable byjl37mg (rustc-wrapper-1.99.1). Overlay
      # pkgs.wasm-bindgen-cli did not reach dest splora-web-trunk.
      # Rebuild on rustPlatformMail (wrap 1.101.0) and pin
      # nativeBuildInputs onto overlay wasm-bindgen-cli.
      splora-web =
        if !(prev.splora-web ? override) then
          prev.splora-web
        else
          (prev.splora-web.override {
            rustPlatform = rustPlatformMail;
          }).overrideAttrs
            (old: {
              nativeBuildInputs = builtins.map (
                p: if (p.pname or "") == "wasm-bindgen-cli" then wasm-bindgen-cli else p
              ) (old.nativeBuildInputs or [ ]);
            });
    }
    // lib.optionalAttrs (lzbtSystemdOverlay != null) {
      inherit lzbt;
      lzbt-systemd = lzbtSystemdOverlay;
    }
    // lib.optionalAttrs (lzbtSystemdOverlay == null && lzbt != null) { inherit lzbt; }
    // lib.optionalAttrs (prev ? stalwart-mail-v1) {
      # cutover binds services.stalwart.package = pkgs.stalwart-mail-v1
      # (1.3.2). callPackage auto-fills rustPlatform from mkPkgsBare
      # (1.99.1). Wrap rustPlatformMail. prev.stalwart-mail-v1 closed
      # over unoverlaid aws-lc. Pass overlay aws-lc. Do not edit T6.
      stalwart-mail-v1 =
        if !(prev.stalwart-mail-v1 ? override) then
          prev.stalwart-mail-v1
        else
          prev.stalwart-mail-v1.override {
            rustPlatform = rustPlatformMail;
            inherit aws-lc;
          };
    }
    // (import ./pcsclite-service-overlay.nix final prev);

  # Dest overlay (flake.nix dest overlay list, lib.mkAfter). Copy the
  # gitMinimal wrap onto wrapRustcWith 1.101.0. Dest cargo and dest
  # rustfmt stay official-dist via mailHostRust.callPackage. Do not
  # prev.callPackage: that mints unpinned 1.101.0 hashes. Dest hydra
  # rustfmt wraps hydra cargo on PATH. cargo-auditable package.nix has
  # no rustc formal; inherit wrap rustc/cargo through buildPackages.
  # Copy overlayNixPrefetchGit and switch-to-configuration-ng wrap
  # already in this file so dest gitMinimal / dest rustPlatform reach
  # vendor-staging and switch-to-configuration-ng.
  # Rebind lzbt-systemd, craneLib, git, cargo-nextest, maturin, p11-kit,
  # kmodigest, and switch-to-configuration 0.1.0 onto
  # mailHostRust.wrapRustcWith of official-dist rustc-unwrapped. Stock
  # nixpkgs rustc-wrapper 1.101.0 is not the dest floor pin. Dest floor
  # remaining parents: p11-kit src git-minimal (1.99.1), linux
  # buildPackages.kmodigest cargo-nextest (1.100.1), python uv-build
  # maturin (1.99.1). Copy dest noHaskell wraps here so destPkgsWrap
  # (lib.mkAfter) retargets those parents onto dest gitMinimal / dest
  # rustPlatform. Do not .override p11-kit (that drops pinsOverlay
  # headers). Export kmodigest on pkgs and buildPackages. linux uses
  # buildPackages.kmodigest; overlaying pkgs.kmodigest does not
  # retarget prev.linux. Wrap linux = prev.linux.override {
  # kmodigest = kmodigestWrapped; } keyed on prev ? kmodigest. Do
  # not restore linuxPackagesWrapped. Do not export linuxPackages.
  # linux.override is not that cycle: the cycle was linuxPackages
  # export at by-name flippedCallPackage. Export maturin on pkgs
  # and buildPackages. Wrap rustPlatform.maturinBuildHook onto dest
  # maturin. Do not rebind python3, python3Packages, or python:
  # wrapping those with maturinWrapped re-enters prev.maturin.override
  # through by-name-overlay flippedCallPackage. dest noHaskell
  # refuses python3 and does not wrap it. Overlay optionalAttrs for
  # maturin, kmodigest, cargo-nextest, lzbt-systemd, linux, and
  # surmount-niced-builder must key on prev ? attr, not wrapped !=
  # null: the latter forces prev.<pkg>.override while
  # destPkgsWrapOverlay is still merging.
  destPkgsWrapOverlay =
    final: prev:
    let
      lib = prev.lib;
      mailHostRust = import ./mail-host-rust.nix {
        system = prev.stdenv.hostPlatform.system;
      };
      rustc-unwrapped = mailHostRust.callPackage ./official-dist-rustc-1.101.0.nix { };
      rustc = mailHostRust.callPackage ./official-dist-rustc-1.101.0-cmake-path.nix {
        rustc = mailHostRust.wrapRustcWith { inherit rustc-unwrapped; };
      };
      cargo = (mailHostRust.callPackage ./official-dist-cargo-1.101.0.nix { }).override {
        inherit rustc;
      };
      rustfmt = (mailHostRust.callPackage ./official-dist-rustfmt-1.101.0.nix { }).override {
        inherit rustc cargo;
      };
      # switch-to-configuration-ng takes this clippy. Nested callPackage
      # of official-dist rustc minted a separate rustc-1.101.0 .drv.
      # Redirect that lookup to wrap rustc-unwrapped so clippy rustlib
      # is wrap 1.101.0.
      clippy = mailHostRust.callPackage ./official-dist-clippy-1.101.0.nix {
        callPackage =
          path: args:
          if builtins.baseNameOf (toString path) == "official-dist-rustc-1.101.0.nix" then
            rustc-unwrapped
          else
            mailHostRust.callPackage path args;
      };
      gitMinimal = prev.gitMinimal.override {
        pythonSupport = false;
        rustSupport = false;
        inherit rustc cargo;
      };
      # Full git 2.56.1 as well as git-minimal. rustSupport off so dest
      # git does not pull a second rustc. Overlay rustc/cargo so a
      # rustSupport rebuild would use wrap 1.101.0.
      git = prev.git.override {
        withManual = false;
        pythonSupport = false;
        rustSupport = false;
        inherit rustc cargo;
      };
      overlayNixPrefetchGit =
        prefetchGit:
        let
          dropGit =
            p: (p.pname or "") != "git" && !lib.hasPrefix "git-minimal" (p.name or "");
          overlaid =
            (prefetchGit.override {
              git = final.gitMinimal;
            }).overrideAttrs
              (old: {
                nativeBuildInputs = [ final.gitMinimal ]
                ++ builtins.filter dropGit (old.nativeBuildInputs or [ ]);
                buildInputs = [ final.gitMinimal ]
                ++ builtins.filter dropGit (old.buildInputs or [ ]);
              });
        in
        overlaid
        // {
          override =
            args:
            overlayNixPrefetchGit (
              prefetchGit.override (
                args
                // {
                  git = final.gitMinimal;
                }
              )
            );
        };
      nix-prefetch-git = overlayNixPrefetchGit prev.nix-prefetch-git;
      wrapMakeRustPlatform =
        prefetchGit: mk: args:
        let
          rp = mk args;
          fetchCargoVendor =
            mailHostRust.callPackage (mailHostRust.path + "/pkgs/build-support/rust/fetch-cargo-vendor.nix")
              {
                cargo = args.cargo or cargo;
                inherit gitMinimal;
                nix-prefetch-git = overlayNixPrefetchGit prefetchGit;
              };
          buildRustPackage =
            mailHostRust.callPackage (mailHostRust.path + "/pkgs/build-support/rust/build-rust-package")
              {
                inherit fetchCargoVendor;
                rustc = args.rustc or rustc;
                cargo = args.cargo or cargo;
                cargo-auditable = args.cargo-auditable or cargo-auditable;
                inherit (rp)
                  importCargoLock
                  cargoBuildHook
                  cargoCheckHook
                  cargoInstallHook
                  cargoNextestHook
                  cargoSetupHook
                  ;
                stdenv = args.stdenv or mailHostRust.stdenv;
                buildPackages = mailHostRust.buildPackages // {
                  inherit gitMinimal;
                  git-minimal = gitMinimal;
                  nix-prefetch-git = overlayNixPrefetchGit prefetchGit;
                  rustc = args.rustc or rustc;
                  cargo = args.cargo or cargo;
                  cargo-auditable = args.cargo-auditable or cargo-auditable;
                  cargo-auditable-cargo-wrapper =
                    mailHostRust.rustPackages.cargo-auditable-cargo-wrapper.override {
                      cargo = args.cargo or cargo;
                      cargo-auditable = args.cargo-auditable or cargo-auditable;
                    };
                };
              };
        in
        rp
        // {
          inherit fetchCargoVendor gitMinimal buildRustPackage;
          git-minimal = gitMinimal;
          nix-prefetch-git = overlayNixPrefetchGit prefetchGit;
        };
      # Dest wrap dest surmount-glibc-gen-as-const git / nix-prefetch-git
      # onto mailHostGitMinimal rustSupport=false wrap 1.101.0, not dest
      # gitMinimal. dest wrapMakeRustPlatform inherit dest gitMinimal and
      # dest cargo-auditable. verify-11 dest client 0 infinite recursion
      # was dest glibc nativeBuildInputs dest wrap of glibc-gen-as-const
      # through dest cargo-auditable vendor-staging / dest git-minimal /
      # dest glibc-locales. wrapMakeRustPlatformGlibc is mailHost git,
      # not dest wrapMakeRustPlatform. Do not inherit dest rustPlatform
      # (dest fetchzip / glibcLocalesUtf8 cycle). Keep dest wrap
      # cargo-auditable vendor-staging onto dest gitMinimal. Do not
      # restore linuxPackagesWrapped. Do not rebind python3.
      mailHostRustFallback = mailHostRust.appendOverlays [
        (import ./horizon-rust-1.101.0-overlay.nix)
      ];
      mailHostGitMinimal = mailHostRustFallback.gitMinimal.override {
        pythonSupport = false;
        rustSupport = false;
        rustc = mailHostRustFallback.rustc;
        cargo = mailHostRustFallback.cargo;
      };
      overlayNixPrefetchGitMailHost =
        prefetchGit:
        let
          dropGit =
            p: (p.pname or "") != "git" && !lib.hasPrefix "git-minimal" (p.name or "");
          overlaid =
            (prefetchGit.override {
              git = mailHostGitMinimal;
            }).overrideAttrs
              (old: {
                nativeBuildInputs = [ mailHostGitMinimal ]
                ++ builtins.filter dropGit (old.nativeBuildInputs or [ ]);
                buildInputs = [ mailHostGitMinimal ]
                ++ builtins.filter dropGit (old.buildInputs or [ ]);
              });
        in
        overlaid
        // {
          override =
            args:
            overlayNixPrefetchGitMailHost (
              prefetchGit.override (
                args
                // {
                  git = mailHostGitMinimal;
                }
              )
            );
        };
      wrapMakeRustPlatformGlibc =
        prefetchGit: mk: args:
        let
          rp = mk args;
          fetchCargoVendor =
            mailHostRust.callPackage (mailHostRust.path + "/pkgs/build-support/rust/fetch-cargo-vendor.nix")
              {
                cargo = args.cargo or mailHostRustFallback.cargo;
                gitMinimal = mailHostGitMinimal;
                nix-prefetch-git = overlayNixPrefetchGitMailHost prefetchGit;
              };
          buildRustPackage =
            mailHostRust.callPackage (mailHostRust.path + "/pkgs/build-support/rust/build-rust-package")
              {
                inherit fetchCargoVendor;
                rustc = args.rustc or mailHostRustFallback.rustc;
                cargo = args.cargo or mailHostRustFallback.cargo;
                cargo-auditable =
                  args.cargo-auditable or mailHostRustFallback.cargo-auditable;
                inherit (rp)
                  importCargoLock
                  cargoBuildHook
                  cargoCheckHook
                  cargoInstallHook
                  cargoNextestHook
                  cargoSetupHook
                  ;
                stdenv = args.stdenv or mailHostRust.stdenv;
                buildPackages = mailHostRust.buildPackages // {
                  gitMinimal = mailHostGitMinimal;
                  git-minimal = mailHostGitMinimal;
                  nix-prefetch-git = overlayNixPrefetchGitMailHost prefetchGit;
                  rustc = args.rustc or mailHostRustFallback.rustc;
                  cargo = args.cargo or mailHostRustFallback.cargo;
                  cargo-auditable =
                    args.cargo-auditable or mailHostRustFallback.cargo-auditable;
                  cargo-auditable-cargo-wrapper =
                    mailHostRust.rustPackages.cargo-auditable-cargo-wrapper.override {
                      cargo = args.cargo or mailHostRustFallback.cargo;
                      cargo-auditable =
                        args.cargo-auditable or mailHostRustFallback.cargo-auditable;
                    };
                };
              };
        in
        rp
        // {
          inherit fetchCargoVendor buildRustPackage;
          gitMinimal = mailHostGitMinimal;
          git-minimal = mailHostGitMinimal;
          nix-prefetch-git = overlayNixPrefetchGitMailHost prefetchGit;
        };
      fallbackCargoAuditable = mailHostRustFallback.cargo-auditable.override {
        makeRustPlatform =
          args:
          wrapMakeRustPlatformGlibc mailHostRustFallback.nix-prefetch-git mailHostRustFallback.makeRustPlatform (
            args
            // {
              cargo-auditable = args.cargo-auditable or mailHostRustFallback.cargo-auditable;
            }
          );
        buildPackages = mailHostRustFallback.buildPackages // {
          gitMinimal = mailHostGitMinimal;
          git-minimal = mailHostGitMinimal;
          nix-prefetch-git = overlayNixPrefetchGitMailHost mailHostRustFallback.nix-prefetch-git;
        };
      };
      fallbackRustPlatform = wrapMakeRustPlatformGlibc mailHostRustFallback.nix-prefetch-git mailHostRustFallback.makeRustPlatform {
        rustc = mailHostRustFallback.rustc;
        cargo = mailHostRustFallback.cargo;
        cargo-auditable = fallbackCargoAuditable;
      };
      genAsConstWrapped = import ./packages/glibc-gen-as-const.nix {
        system = prev.stdenv.hostPlatform.system;
        rustPlatform = fallbackRustPlatform;
        rustc = mailHostRustFallback.rustc;
        cargo = mailHostRustFallback.cargo;
      };
      isDestGenAsConst =
        p:
        let
          tried = builtins.tryEval (
            (p.pname or "") == "surmount-glibc-gen-as-const"
            || lib.hasPrefix "surmount-glibc-gen-as-const" (p.name or "")
          );
        in
        tried.success && tried.value;
      cargo-auditable = prev.cargo-auditable.override {
        makeRustPlatform =
          args:
          wrapMakeRustPlatform nix-prefetch-git mailHostRust.makeRustPlatform (
            args
            // {
              cargo-auditable = args.cargo-auditable or mailHostRust.cargo-auditable;
            }
          );
        buildPackages = prev.buildPackages // {
          inherit
            rustc
            cargo
            rustc-unwrapped
            gitMinimal
            nix-prefetch-git
            ;
          git-minimal = gitMinimal;
          rustc-wrapper = rustc;
          rustPlatform = wrapMakeRustPlatform nix-prefetch-git mailHostRust.makeRustPlatform {
            inherit rustc cargo;
            cargo-auditable = mailHostRust.cargo-auditable;
          };
        };
      };
      rustPlatform = wrapMakeRustPlatform nix-prefetch-git mailHostRust.makeRustPlatform {
        inherit rustc cargo cargo-auditable;
      };
      # Dest remaining rustc-wrapper-1.99.1 via sbsigntool / p11-kit
      # source.drv was unoverlaid git-minimal. Re-callPackage so git is
      # dest gitMinimal (rustSupport off, wrap 1.101.0).
      fetchgit = prev.callPackage (prev.path + "/pkgs/build-support/fetchgit") {
        git = final.gitMinimal;
      };
      fetchFromGitHubOverlay = prev.callPackage (prev.path + "/pkgs/build-support/fetchgithub") {
        inherit fetchgit;
      };
      # Dest remaining rustc-wrapper-1.99.1 via p11-kit-0.26.5 was
      # fetchFromGitHub source.drv using unoverlaid git-minimal. Do not
      # .override p11-kit: .override drops pinsOverlay headers. Rebind
      # src nativeBuildInputs onto dest gitMinimal.
      p11kitOverlaid = prev."p11-kit".overrideAttrs (old: {
        src = old.src.overrideAttrs (srcOld: {
          nativeBuildInputs = [ gitMinimal ]
            ++ builtins.filter (
              p: (p.pname or "") != "git" && !lib.hasPrefix "git-minimal" (p.name or "")
            ) (srcOld.nativeBuildInputs or [ ]);
        });
      });
      systemdOverlaid = prev.systemd.override {
        "p11-kit" = p11kitOverlaid;
      };
      # dest wrap systemd landed. NEW parent is pkgs.util-linux on
      # niced-builder PATH wrap and unwrapped nativeBuildInputs
      # (po4a -> opensp -> xmlto -> git-minimal rustSupport on).
      # dest wrap systemd covers systemd-run, not ionice. WRAP
      # util-linux onto dest gitMinimal rustSupport=false. Do not
      # drop util-linux from niced-builder. Do not export overlay
      # util-linux (niced-builder.override only).
      dropGitMinimal =
        p: (p.pname or "") != "git" && !lib.hasPrefix "git-minimal" (p.name or "");
      xmltoOverlaid =
        if prev ? xmlto then
          (prev.xmlto.override (
            old:
            lib.optionalAttrs (old ? git) { git = gitMinimal; }
            // lib.optionalAttrs (old ? gitMinimal) { inherit gitMinimal; }
          )).overrideAttrs
            (old: {
              nativeBuildInputs = [ gitMinimal ]
                ++ builtins.filter dropGitMinimal (old.nativeBuildInputs or [ ]);
              buildInputs = [ gitMinimal ]
                ++ builtins.filter dropGitMinimal (old.buildInputs or [ ]);
            })
        else
          null;
      openspOverlaid =
        if prev ? opensp && xmltoOverlaid != null then
          (prev.opensp.override (
            old: lib.optionalAttrs (old ? xmlto) { xmlto = xmltoOverlaid; }
          )).overrideAttrs
            (old: {
              nativeBuildInputs = [ xmltoOverlaid ]
                ++ builtins.filter (
                  p: (p.pname or "") != "xmlto" && !lib.hasPrefix "xmlto" (p.name or "")
                ) (old.nativeBuildInputs or [ ]);
            })
        else
          null;
      po4aOverlaid =
        if prev ? po4a && openspOverlaid != null then
          (prev.po4a.override (
            old:
            lib.optionalAttrs (old ? opensp) { opensp = openspOverlaid; }
            // lib.optionalAttrs (old ? xmlto) { xmlto = xmltoOverlaid; }
          )).overrideAttrs
            (old: {
              nativeBuildInputs = [ openspOverlaid ]
                ++ builtins.filter (
                  p:
                  (p.pname or "") != "opensp"
                  && !lib.hasPrefix "opensp" (p.name or "")
                  && (p.pname or "") != "OpenSP"
                ) (old.nativeBuildInputs or [ ]);
            })
        else
          null;
      utilLinuxOverlaid =
        if prev ? util-linux then
          (prev.util-linux.override (
            old:
            lib.optionalAttrs (old ? po4a && po4aOverlaid != null) {
              po4a = po4aOverlaid;
            }
          )).overrideAttrs
            (old: {
              nativeBuildInputs =
                lib.optionals (po4aOverlaid != null) [ po4aOverlaid ]
                ++ builtins.filter (
                  p: (p.pname or "") != "po4a" && !lib.hasInfix "po4a" (p.name or "")
                ) (old.nativeBuildInputs or [ ]);
            })
        else
          null;
      cargo-nextestWrapped =
        if prev ? cargo-nextest then
          prev.cargo-nextest.override {
            inherit rustPlatform;
          }
        else
          null;
      cargoNextestHookWrapped =
        if cargo-nextestWrapped != null && prev.rustPlatform ? cargoNextestHook then
          prev.rustPlatform.cargoNextestHook.override {
            cargo-nextest = cargo-nextestWrapped;
          }
        else
          null;
      rustPlatformDest =
        rustPlatform
        // lib.optionalAttrs (
          prev ? cargo-nextest && prev.rustPlatform ? cargoNextestHook
        ) {
          cargoNextestHook = cargoNextestHookWrapped;
        };
      # linux uses buildPackages.kmodigest. prev.buildPackages.kmodigest
      # closed over channel rustPlatform cargo-nextest (1.100.1). Dest
      # pkgs.cargo-nextest wrap does not retarget that parent.
      # Same wrap as dest noHaskell: prev.kmodigest.override onto dest
      # rustPlatform. linux.override { kmodigest = kmodigestWrapped }
      # is a no-op unless kmodigest nativeBuildInputs replaces stock
      # cargo-nextest-hook. dest cargo-nextest wrap exists. Put dest
      # cargoNextestHookWrapped into kmodigest nativeBuildInputs so
      # linux leaves stock cargo-nextest-hook. Keep kmodigest wrap.
      # Do not restore linuxPackagesWrapped.
      kmodigestWrapped =
        if prev ? kmodigest then
          let
            kmodigestRust = prev.kmodigest.override {
              rustPlatform = rustPlatformDest;
            };
            dropStockNextestHook =
              p:
              let
                n = p.name or "";
                pn = p.pname or "";
              in
              pn != "cargo-nextest-hook"
              && pn != "cargo-nextest"
              && !lib.hasPrefix "cargo-nextest-hook" n
              && !lib.hasPrefix "cargo-nextest-0" n;
          in
          if cargoNextestHookWrapped != null then
            kmodigestRust.overrideAttrs (old: {
              nativeBuildInputs = [ cargoNextestHookWrapped ]
                ++ builtins.filter dropStockNextestHook (old.nativeBuildInputs or [ ]);
            })
          else
            kmodigestRust
        else
          null;
      # python uv-build remaining maturin-1.15.0 (1.99.1). Wrap
      # pkgs.maturin and buildPackages.maturin onto dest rustPlatform.
      # Do not rebind python3 / python3Packages / python: that parent
      # set re-enters this override through by-name-overlay.nix:58.
      # Overlay export keys on prev ? maturin, not maturinWrapped !=
      # null, so destPkgsWrapOverlay does not force prev.maturin.override
      # while merging.
      maturinWrapped =
        if prev ? maturin then
          prev.maturin.override {
            inherit rustPlatform;
          }
        else
          null;
      # python3.14-uv-build remaining maturin-1.15.0 (1.99.1) is
      # rustPlatform.maturinBuildHook -> pkgsHostTarget.maturin.
      # Wrap the hook onto dest maturin. Do not rebind python3 /
      # python3Packages / python (verify-7 cycle). dest noHaskell
      # refuses python3Packages, so do not prev.python3Packages.uv-build.
      maturinBuildHookWrapped =
        if prev.rustPlatform ? maturinBuildHook then
          prev.rustPlatform.maturinBuildHook.overrideAttrs (old: {
            propagatedBuildInputs = [
              maturinWrapped
              cargo
              rustc
            ]
            ++ builtins.filter (
              p:
              (p.pname or "") != "maturin"
              && (p.pname or "") != "cargo"
              && (p.pname or "") != "rustc"
            ) (old.propagatedBuildInputs or [ ]);
          })
        else
          null;
      rustPlatformDestWithMaturin =
        rustPlatformDest
        // lib.optionalAttrs (prev.rustPlatform ? maturinBuildHook) {
          maturinBuildHook = maturinBuildHookWrapped;
        };
      pkgsRustDest = prev // {
        inherit
          rustc
          cargo
          rustc-unwrapped
          clippy
          rustfmt
          gitMinimal
          ;
        rustPlatform = rustPlatformDestWithMaturin;
        git-minimal = gitMinimal;
        rustc-wrapper = rustc;
        wrapRustcWith = mailHostRust.wrapRustcWith;
      };
      destLzbtSystemd =
        if prev ? lzbt-systemd then
          (prev.lzbt-systemd.override (
            old:
            {
              inherit rustc cargo rustc-unwrapped;
              rustc-wrapper = rustc;
              pkgsRust = pkgsRustDest;
            }
            // lib.optionalAttrs (old ? stub && old.stub ? override) {
              stub = old.stub.override {
                inherit rustc cargo rustc-unwrapped clippy;
                pkgsRust = pkgsRustDest;
              };
            }
            // lib.optionalAttrs (old ? craneLib && old.craneLib ? overrideToolchain) {
              craneLib = old.craneLib.overrideToolchain (
                import ./rust-toolchain.nix { pkgs = pkgsRustDest; }
              );
            }
          )).overrideAttrs
            (old: {
              # Dest wrap rustc-wrapper as a direct nativeBuildInput
              # (dest wrap kfzjsv21 class). Checker listed lzbt itself
              # because provenance only saw a rustc-wrapper edge behind
              # surmount-rust. Do not mint a new rustc.
              nativeBuildInputs = [ rustc ]
                ++ builtins.filter (
                  p:
                  (p.pname or "") != "rustc"
                  && (p.pname or "") != "rustc-wrapper"
                  && !lib.hasPrefix "rustc-wrapper" (p.name or "")
                ) (old.nativeBuildInputs or [ ]);
            })
        else
          null;
    in
    {
      inherit
        cargo
        rustfmt
        rustc
        rustc-unwrapped
        clippy
        gitMinimal
        git
        nix-prefetch-git
        cargo-auditable
        fetchgit
        ;
      rustPlatform = rustPlatformDestWithMaturin;
      git-minimal = gitMinimal;
      fetchFromGitHub = fetchFromGitHubOverlay;
      "p11-kit" = p11kitOverlaid;
      systemd = systemdOverlaid;
      buildPackages = prev.buildPackages // {
        inherit
          rustc
          cargo
          rustc-unwrapped
          gitMinimal
          nix-prefetch-git
          fetchgit
          ;
        git-minimal = gitMinimal;
        rustc-wrapper = rustc;
        rustPlatform = rustPlatformDestWithMaturin;
        fetchFromGitHub = fetchFromGitHubOverlay;
        "p11-kit" = p11kitOverlaid;
        systemd = systemdOverlaid;
      }
      // lib.optionalAttrs (prev ? cargo-nextest) {
        cargo-nextest = cargo-nextestWrapped;
      }
      // lib.optionalAttrs (prev ? kmodigest) {
        kmodigest = kmodigestWrapped;
      }
      // lib.optionalAttrs (prev ? maturin) {
        maturin = maturinWrapped;
      };
      # package.nix takes rustPlatform and clippy, not rustc or cargo.
      # Keep swap-borrow postPatch from prev. Rebuild on dest
      # rustPlatform so dest cargo / dest cargo-auditable are wrap
      # 1.101.0, not hydra cargo-1.101.0.
      switch-to-configuration-ng =
        (prev.switch-to-configuration-ng.override {
          inherit clippy;
          inherit rustPlatform;
        }).overrideAttrs
          (old: {
            passthru = (old.passthru or { }) // {
              inherit rustc cargo;
            };
          });
    }
    // lib.optionalAttrs (prev ? switch-to-configuration) {
      # Activation crate 0.1.0 as well as switch-to-configuration-ng.
      switch-to-configuration =
        (prev.switch-to-configuration.override {
          inherit clippy rustPlatform;
        }).overrideAttrs
          (old: {
            passthru = (old.passthru or { }) // {
              inherit rustc cargo;
            };
          });
    }
    // lib.optionalAttrs (prev ? cargo-nextest) {
      cargo-nextest = cargo-nextestWrapped;
    }
    // lib.optionalAttrs (prev ? kmodigest) {
      kmodigest = kmodigestWrapped;
    }
    // lib.optionalAttrs (prev ? maturin) {
      maturin = maturinWrapped;
    }
    // lib.optionalAttrs (prev ? craneLib) {
      craneLib = prev.craneLib.overrideToolchain (
        import ./rust-toolchain.nix { pkgs = pkgsRustDest; }
      );
    }
    // lib.optionalAttrs (prev ? kmodigest && prev ? linux) {
      # Overlaying pkgs.kmodigest does not retarget prev.linux.
      # linux.override { kmodigest } is not linuxPackagesWrapped.
      # The verify-6 cycle was linuxPackages export at by-name
      # flippedCallPackage. Do not export linuxPackages.
      linux = prev.linux.override { kmodigest = kmodigestWrapped; };
    }
    // lib.optionalAttrs (prev ? surmount-niced-builder) {
      # dest wrap systemd landed. NEW parent is pkgs.util-linux.
      # dest wrap systemd covers systemd-run, not ionice. WRAP
      # niced-builder util-linux onto dest wrap utilLinuxOverlaid
      # (xmlto / git-minimal is dest gitMinimal rustSupport=false).
      # Do not drop util-linux. Do not rebind python3.
      surmount-niced-builder = prev.surmount-niced-builder.override (
        {
          systemd = systemdOverlaid;
        }
        // lib.optionalAttrs (utilLinuxOverlaid != null) {
          util-linux = utilLinuxOverlaid;
        }
      );
    }
    // lib.optionalAttrs (prev ? surmount-deploy-host) {
      # Retarget surmount-deploy-host wrap PATH (systemd, util-linux,
      # rsync, jq, gnutar, bash, coreutils, gnused, gnugrep, curl) onto
      # overlaid dest packages instead of unoverlaid mkPkgsBare
      # (surmountQemuGaSrc), while keeping horizonCargo on
      # mailHostRust.callPackage official-dist 1.101.0 (5cwbq9p2).
      surmount-deploy-host =
        if !(prev.surmount-deploy-host ? override) then
          prev.surmount-deploy-host
        else
          let
            destDeployPkgs =
              final
              // {
                inherit
                  cargo
                  rustc
                  rustc-unwrapped
                  clippy
                  rustfmt
                  cargo-auditable
                  ;
                rustc-wrapper = rustc;
                rustPlatform = rustPlatformDestWithMaturin;
                systemd = systemdOverlaid;
                callPackage =
                  path: args:
                  if builtins.baseNameOf (toString path) == "official-dist-cargo-1.101.0.nix" then
                    mailHostRust.callPackage path args
                  else
                    final.callPackage path args;
              }
              // lib.optionalAttrs (utilLinuxOverlaid != null) {
                util-linux = utilLinuxOverlaid;
              };
          in
          prev.surmount-deploy-host.override {
            git = final.git;
            pkgs = destDeployPkgs;
            pkgsRust = pkgsRustDest;
            pkg-config = final.pkg-config;
            deployHostNix = final.nix;
          };
    }
    // lib.optionalAttrs (prev ? splora-web) {
      # Retarget splora-web (on mail-vps management-ui) onto dest
      # rustPlatformDestWithMaturin and dest-wrapped trunk so
      # pkgsSploraWeb trunk does not pull mailHostRust nix-prefetch-git
      # 1786q0bk / git-minimal srq3p946 (rustc-wrapper-1.100.1).
      splora-web =
        if !(prev.splora-web ? override) then
          prev.splora-web
        else
          let
            trunkWrapped =
              if prev ? trunk && prev.trunk ? override then
                prev.trunk.override { rustPlatform = rustPlatformDestWithMaturin; }
              else
                null;
            wasmBindgenWrapped = if prev ? wasm-bindgen-cli then prev.wasm-bindgen-cli else null;
          in
          (prev.splora-web.override {
            rustPlatform = rustPlatformDestWithMaturin;
          }).overrideAttrs
            (old: {
              nativeBuildInputs = builtins.map (
                p:
                if trunkWrapped != null && (p.pname or "") == "trunk" then
                  trunkWrapped
                else if wasmBindgenWrapped != null && (p.pname or "") == "wasm-bindgen-cli" then
                  wasmBindgenWrapped
                else
                  p
              ) (old.nativeBuildInputs or [ ]);
            });
    }
    // lib.optionalAttrs (prev ? pythonPackagesExtensions) {
      # Extend python package overrides. Do not rebind python3 /
      # python3Packages / python. uv-build and ast-serialize
      # maturin-build-hook use dest rustPlatformDestWithMaturin.
      pythonPackagesExtensions = prev.pythonPackagesExtensions ++ [
        (
          _pyfinal: pyprev:
          lib.optionalAttrs (pyprev ? uv-build) {
            uv-build = pyprev.uv-build.override {
              rustPlatform = rustPlatformDestWithMaturin;
            };
          }
          // lib.optionalAttrs (pyprev ? ast-serialize) {
            ast-serialize =
              if !(pyprev.ast-serialize ? override) then
                pyprev.ast-serialize
              else
                pyprev.ast-serialize.override (
                  old:
                  lib.optionalAttrs (old ? rustPlatform) {
                    rustPlatform = rustPlatformDestWithMaturin;
                  }
                );
          }
        )
      ];
    }
    // lib.optionalAttrs (prev ? lzbt-systemd) {
      lzbt-systemd = destLzbtSystemd;
      lzbt = destLzbtSystemd;
    }
    // lib.optionalAttrs (prev ? glibc) {
      # Dest leftover 1786q0bk / srq3p946 is dest glibc listing dest wrap
      # genAsConstWrapped next to dest unwrapped prev
      # surmount-glibc-gen-as-const (why-depends-11 dest glibc 3mwi5ccf
      # refs zp0miv4w and xw6m74lf). DROP dest unwrapped. Keep dest wrap
      # genAsConstWrapped (mailHostGitMinimal, not dest gitMinimal).
      # implement-18 dest destPkgsWrap dest glibc postPatch is dest wrap
      # genAsConstWrapped.makerulesEdit only. Do not concatenate
      # old.postPatch (header-gen dest unwrapped makerulesEdit string
      # context). Do not identity-replace dest wrap bin path. Do not
      # use unsafeDiscardStringContext. Keep nativeBuildInputs prepend
      # dest wrap genAsConstWrapped. Keep isDestGenAsConst /
      # makerulesEdit filter. Do not inherit dest rustPlatform. Do not
      # inherit dest wrapMakeRustPlatform (dest auditable-cargo
      # verify-11 cycle). Do not restore linuxPackagesWrapped. Do not
      # rebind python3.
      glibc = prev.glibc.overrideAttrs (old: {
        nativeBuildInputs = [ genAsConstWrapped ]
          ++ builtins.filter (
            p:
            !(
              isDestGenAsConst p
              || (builtins.isAttrs p && p ? makerulesEdit)
            )
          ) (old.nativeBuildInputs or [ ]);
        postPatch = genAsConstWrapped.makerulesEdit;
      });
    }
    // {
      # Dest leftover 1786q0bk / srq3p946 is dest surmount-glibc-gen-as-const
      # cargo-auditable vendor-staging / nix-prefetch-git.git. Dest wrap
      # that git / nix-prefetch-git onto mailHostGitMinimal
      # rustSupport=false wrap 1.101.0, not dest gitMinimal.
      # fallbackRustPlatform is wrapMakeRustPlatformGlibc of
      # mailHostRustFallback, not dest rustPlatform and not dest
      # wrapMakeRustPlatform. Do not inherit dest rustPlatform. Do not
      # restore linuxPackagesWrapped. Do not rebind python3.
      surmount-glibc-gen-as-const = genAsConstWrapped;
    };
in
{
  pins = pinsOverlay;
  tzdata = tzdataOverlay;
  noHaskell = noHaskellOverlay;
  destPkgsWrap = destPkgsWrapOverlay;
}
