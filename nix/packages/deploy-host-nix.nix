# Inner Nix client for surmount-deploy-host.
# Calls the already-working mail-host 2.36.0 tarball pin
# (nix/packages/mail-host-nix-pin.nix). Not Determinate Nix.
# Do not apply glibc244Overlay. That overlay rebuilds stdenv.
# Flake pure eval forbids converting a store-dir string with that
# builtin (named miss: not allowed in pure evaluation mode).
# When pkgs.nix.version is 2.36.0 and is not Determinate, src is that
# package. Else src is the upstream 2.36.0 tarball fetchurl.
{
  nixpkgs,
  system,
}:
let
  pkgs = import nixpkgs { inherit system; };
  pin = import ./mail-host-nix-pin.nix;
  channelNix = pkgs.nix;
  channelIsDeterminate =
    builtins.match ".*[Dd]eterminate.*" (channelNix.name or "") != null
    || builtins.match ".*[Dd]eterminate.*" (channelNix.pname or "") != null
    || builtins.match ".*[Dd]eterminate.*" ((channelNix.meta or { }).description or "") != null;
  pinnedNixFromChannel =
    if channelNix.version == "2.36.0" && !channelIsDeterminate then
      channelNix
    else
      null;
  pinnedNixTarball = pkgs.fetchurl {
    url = "https://releases.nixos.org/nix/nix-2.36.0/nix-2.36.0-x86_64-linux.tar.xz";
    hash = "sha256-xNGu0Ij2Kqcpgjz/oyaeiA3mzmEC/suJCfKCHu2y8us=";
  };
  pinnedNixSrc = if pinnedNixFromChannel != null then pinnedNixFromChannel else pinnedNixTarball;
  channelPin = if pinnedNixFromChannel == null then "" else "${pinnedNixFromChannel}";
in
pkgs.stdenvNoCC.mkDerivation {
  pname = "nix";
  version = "2.36.0";
  src = pinnedNixSrc;
  dontUnpack = pinnedNixFromChannel != null;
  dontConfigure = true;
  dontBuild = true;
  preferLocalBuild = true;
  allowSubstitutes = false;
  # Vendor `--store` sandbox `/nix/store` is vendor chroot and
  # cannot see NVMe 4pzvkzvv. Copy bin/nix from unpacked $src /
  # $sourceRoot first (pkgs.nix prefix, or tarball source root
  # nix-2.36.0-x86_64-linux including store/*-nix-2.36.0). Then string
  # pin.storeDir. Then scan `*-nix-2.36.0`. Not Determinate.
  installPhase = ''
    set -eu
    pin=""
    for cand in \
      "$src/bin/nix" \
      "$sourceRoot/bin/nix" \
      ./bin/nix \
      "./nix-2.36.0-x86_64-linux/bin/nix" \
      "$src"/store/*-nix-2.36.0/bin/nix \
      "$sourceRoot"/store/*-nix-2.36.0/bin/nix \
      ./store/*-nix-2.36.0/bin/nix \
      ./nix-2.36.0-x86_64-linux/store/*-nix-2.36.0/bin/nix
    do
      if [ -x "$cand" ]; then
        pin="$(cd "$(dirname "$cand")/.." && pwd)"
        break
      fi
    done
    if [ -z "$pin" ] || [ ! -x "$pin/bin/nix" ]; then
      if [ -x "${pin.storeDir}/bin/nix" ]; then
        pin="${pin.storeDir}"
      elif [ -n "${channelPin}" ] && [ -x "${channelPin}/bin/nix" ]; then
        pin="${channelPin}"
      fi
    fi
    if [ -z "$pin" ] || [ ! -x "$pin/bin/nix" ]; then
      pin=""
      for d in /nix/store/*-nix-2.36.0; do
        if [ ! -d "$d" ]; then
          continue
        fi
        if [ ! -x "$d/bin/nix" ]; then
          continue
        fi
        version_out=$("$d/bin/nix" --version || true)
        case "$version_out" in
          *Determinate*) continue ;;
          *2.36.0*)
            pin="$d"
            break
            ;;
        esac
      done
    fi
    if [ -z "$pin" ] || [ ! -x "$pin/bin/nix" ]; then
      echo "mail-host 2.36.0 pin is not at ${pin.storeDir}" >&2
      exit 1
    fi
    version_out=$("$pin/bin/nix" --version 2>/dev/null || true)
    case "$version_out" in
      *Determinate*)
        echo "nix --version: $version_out" >&2
        exit 1
        ;;
      *2.36.0*) ;;
      *)
        case "$pin" in
          *-nix-2.36.0)
            ;;
          *)
            echo "nix --version: $version_out" >&2
            exit 1
            ;;
        esac
        ;;
    esac
    mkdir -p "$out/bin"
    cp -a "$pin/bin/nix" "$out/bin/nix"
    for name in nix-store nix-env nix-instantiate nix-build nix-shell nix-daemon nix-collect-garbage; do
      if [ -e "$pin/bin/$name" ]; then
        cp -a "$pin/bin/$name" "$out/bin/$name"
      fi
    done
    if [ -d "$pin/lib" ]; then
      mkdir -p "$out/lib"
      cp -a "$pin/lib/." "$out/lib/"
    fi
  '';
  meta = {
    description = "Already-working mail-host Nix 2.36.0 tarball pin";
    mainProgram = "nix";
  };
}
