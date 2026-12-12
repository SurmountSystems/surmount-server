# Hermetic crane build of crates/surmount-deploy-host.
# Operator deploy driver + post-switch smoke. Not a writeShellApplication
# wrapping bash. Same rust-toolchain as management-ui (nix/rust-toolchain.nix).
#
# Call as: pkgs.callPackage ./surmount-deploy-host.nix {
#   inherit craneLib;
# }
# Inner nix is nix/packages/mail-host-nix-pin.nix (upstream 2.36.0).
# That path is a string. This wrap does not build glibc or stdenv.

{
  lib,
  pkgs,
  pkgsRust ? pkgs,
  craneLib,
  pkg-config,
  git,
  # Inner nix 2.36.0 pin (nix/packages/deploy-host-nix.nix). Vendor
  # `--store` wrap PATH copies this derivation. Not Determinate 3.24.2.
  deployHostNix,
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
      || (builtins.match ".*\\.(nix|toml|txt|md)$" path != null)
      # deploy_rs_stages_path_flake_with_host_local include_str and runs the
      # deploy-rs path: flake staging script.
      || (type == "regular" && builtins.baseNameOf path == "deploy-rs-stage-path-flake.sh")
      # nix_path_info_uses_json_format_2 include_str of the
      # deploy-copy-rehearsal app body.
      || (type == "regular" && builtins.baseNameOf path == "deploy-copy-rehearsal.sh")
      # dest-contract unsigned_vendor_cargo_not_imported include_str of
      # repo justfile. filterCargoSources drops files with no suffix.
      || (type == "regular" && builtins.baseNameOf path == "justfile");
  };

  commonArgs = {
    inherit src;
    pname = "surmount-deploy-host";
    version = "0.1.0";
    strictDeps = true;
    nativeBuildInputs = [
      pkg-config
      (pkgs.callPackage ./surmount-deploy-host-crane-ssh.nix { })
      # Vendor `--store` crane cargo-test PATH. Inner nix flake lock
      # execs git. Crate builder only. Not wrap makeBinPath.
      git
      # deploy_rs_stages_path_flake_with_host_local runs
      # nix/deploy-rs-stage-path-flake.sh, which execs rsync. Crate builder only.
      pkgs.rsync
    ];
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

  # Already-working 2.36.0 tarball pin. Not vendor Determinate Nix 3.24.2.
  pin = import ./mail-host-nix-pin.nix;
in
pkgs.symlinkJoin {
  name = "surmount-deploy-host";
  paths = [ unwrapped ];
  nativeBuildInputs = [ pkgs.makeWrapper ];
  # SURMOUNT_NIX is that pin. That is not a shell script around nix.
  # Do not wrap host openssh or iproute2.
  # Those closures include git-minimal built with release-26.11 rustc
  # 1.99.1. ssh and ss stay on the operator or target PATH.
  # rsync, curl, jq, gnutar, and bash do not take that rustc.
  # Vendor `--store` local-exec needs pkgs.bash: `/run/current-system`
  # points at the live NVMe store, which that chroot hides.
  # Vendor `--store` wrap bash needs pkgs.coreutils for mkdir,
  # pkgs.gnused for gccarch sed on /etc/nix/nix.conf, pkgs.gnugrep
  # for the bind-mount error check, pkgs.util-linux for mount, and
  # pkgs.systemd for gccarch systemctl restart nix-daemon.
  # coreutils does not provide sed or grep. gnused does not provide
  # mount. util-linux does not provide systemctl. Vendor `--store`
  # hides live NVMe util-linux and systemd.
  # just vendor requires nix, jq, and tar on PATH. The mail host
  # current-system does not install jq.
  # Vendor `--store` remounts /nix/store, so ${pin.storeDir}/bin is
  # not a derivation input and cannot exec nix. deployHostNix is
  # nix/packages/deploy-host-nix.nix (2.36.0 pin). Vendor copies
  # that derivation. $out/bin/deploy-host is this wrap, so
  # update-flakes and audit-remote can exec deploy-host. Same wrap as
  # deploy-dry-run (just-recipe-apps linkFarm).
  postBuild = ''
    wrapProgram $out/bin/surmount-deploy-host \
      --set SURMOUNT_NIX ${pin.nix} \
      --prefix PATH : ${
        lib.makeBinPath [
          deployHostNix
          pkgs.rsync
          rustToolchain.cargo
          pkgs.jq
          pkgs.gnutar
          pkgs.bash
          pkgs.coreutils
          pkgs.gnused
          pkgs.gnugrep
          pkgs.util-linux
          pkgs.systemd
        ]
      }:$out/bin:${pin.storeDir}/bin
    ln -s $out/bin/surmount-deploy-host $out/bin/deploy-host
    wrapProgram $out/bin/surmount-deploy-host-post-switch-smoke \
      --prefix PATH : ${
        lib.makeBinPath [
          pkgs.curl
        ]
      }
  '';
  meta = unwrapped.meta;
}
