# Hermetic crane build of crates/surmount-deploy-host.
# Operator deploy driver + post-switch smoke. Not a writeShellApplication
# wrapping bash. Same rust-toolchain as management-ui (nix/rust-toolchain.nix).
#
# Call as: pkgs.callPackage ./surmount-deploy-host.nix {
#   inherit craneLib;
# }
# Inner nix is nix/packages/mail-host-nix-236-pin.nix (upstream 2.36.0).
# That path is a string. This wrap does not build glibc or stdenv.

{
  lib,
  pkgs,
  pkgsRust ? pkgs,
  craneLib,
  pkg-config,
}:
let
  rustToolchain = import ../rust-toolchain.nix { pkgs = pkgsRust; };
  craneLib' = craneLib.overrideToolchain rustToolchain;

  src = lib.cleanSourceWith {
    src = craneLib'.path ../..;
    filter =
      path: type:
      (craneLib'.filterCargoSources path type)
      || (builtins.match ".*authorized_keys$" path != null)
      || (builtins.match ".*\\.(nix|toml|txt|md)$" path != null);
  };

  commonArgs = {
    inherit src;
    pname = "surmount-deploy-host";
    version = "0.1.0";
    strictDeps = true;
    nativeBuildInputs = [ pkg-config ];
    buildInputs = [ ];
    cargoExtraArgs = "-p surmount-deploy-host";
  };

  cargoArtifacts = craneLib'.buildDepsOnly commonArgs;

  unwrapped = craneLib'.buildPackage (
    commonArgs
    // {
      inherit cargoArtifacts;
      cargoTestExtraArgs = "-p surmount-deploy-host";
      meta = {
        description = "Operator-driven NixOS deploy driver and post-switch smoke";
        mainProgram = "surmount-deploy-host";
        license = lib.licenses.unlicense;
      };
    }
  );

  # Already-working 2.36.0 tarball pin. Not vendor determinate-nix-3.24.2.
  pin = import ./mail-host-nix-236-pin.nix;
in
pkgs.symlinkJoin {
  name = "surmount-deploy-host";
  paths = [ unwrapped ];
  nativeBuildInputs = [ pkgs.makeWrapper ];
  # SURMOUNT_NIX is that pin. That is not a shell script around nix.
  # Do not wrap host openssh, systemd, or iproute2.
  # Those closures include git-minimal built with release-26.11 rustc
  # 1.99.1. ssh, systemctl, and ss stay on the operator or target PATH.
  # rsync and curl do not take that rustc.
  postBuild = ''
    wrapProgram $out/bin/surmount-deploy-host \
      --set SURMOUNT_NIX ${pin.nix} \
      --prefix PATH : ${lib.makeBinPath [ pkgs.rsync ]}:${pin.storeDir}/bin
    wrapProgram $out/bin/surmount-deploy-host-post-switch-smoke \
      --prefix PATH : ${
        lib.makeBinPath [
          pkgs.curl
        ]
      }
  '';
  meta = unwrapped.meta;
}
