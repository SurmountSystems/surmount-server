# Inner Nix client for surmount-deploy-host.
# Calls the already-working mail-host 2.36.0 tarball pin
# (nix/packages/mail-host-nix-236-pin.nix). Not Determinate Nix.
# Do not apply glibc244Overlay. That overlay rebuilds stdenv.
{
  nixpkgs,
  system,
}:
let
  pkgs = import nixpkgs { inherit system; };
  pin = import ./mail-host-nix-236-pin.nix;
in
pkgs.stdenvNoCC.mkDerivation {
  pname = "nix";
  version = "2.36.0";
  dontUnpack = true;
  dontConfigure = true;
  dontBuild = true;
  preferLocalBuild = true;
  allowSubstitutes = false;
  installPhase = ''
    set -eu
    pin="${pin.storeDir}"
    if [ ! -x "$pin/bin/nix" ]; then
      echo "mail-host 2.36.0 pin is not at $pin" >&2
      exit 1
    fi
    version_out=$("$pin/bin/nix" --version)
    case "$version_out" in
      *2.36.0*) ;;
      *)
        echo "nix --version: $version_out" >&2
        exit 1
        ;;
    esac
    mkdir -p "$out/bin"
    ln -s "$pin/bin/nix" "$out/bin/nix"
    for name in nix-store nix-env nix-instantiate nix-build nix-shell nix-daemon nix-collect-garbage; do
      if [ -e "$pin/bin/$name" ]; then
        ln -s "$pin/bin/$name" "$out/bin/$name"
      fi
    done
  '';
  meta = {
    description = "Already-working mail-host Nix 2.36.0 tarball pin";
    mainProgram = "nix";
  };
}
