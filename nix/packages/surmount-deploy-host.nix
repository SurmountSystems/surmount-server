# Hermetic crane build of crates/surmount-deploy-host.
# Operator deploy driver + post-switch smoke. Not a writeShellApplication
# wrapping bash. Crate rustc is nixpkgs-rust 1.100.1. Horizon wrap cargo
# is official-dist 1.100.1 (nix/horizon-substitutable-cargo.nix).
#
# Call as: pkgs.callPackage ./surmount-deploy-host.nix {
#   inherit craneLib;
# }
# Inner nix is nix/packages/deploy-host-nix.nix (nixpkgs nix_2_36,
# upstream 2.36.0) with its full closure. This wrap does not build glibc
# or stdenv.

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
  # Horizon wrap cargo is official-dist 1.100.1. Host-channel 1.99.1
  # leaked rustc-wrapper-1.99.1 into the mail-host runtime closure.
  # nixpkgs-rust cargo 4w7i8bjh is unsigned (hydra 404). From-source
  # cargo-1.100.1 rebuilds with python3. Crate rustc stays
  # nixpkgs-rust 1.100.1 (wrapper narinfo 200). clippy/rustfmt in the
  # join are pkgs.clippy/pkgs.rustfmt; pkgs is mkPkgsBare, whose horizon
  # overlay sets them to nixpkgs-rust 1.100.1 (host channel is 1.99.1).
  # Mail-host overlay is separate.
  horizonCargo = import ../horizon-substitutable-cargo.nix {
    cargo = pkgs.callPackage ../official-dist-cargo-1.100.1.nix { };
  };
  rustToolchain = import ../rust-toolchain.nix {
    pkgs = pkgsRust // {
      cargo = horizonCargo;
      clippy = pkgs.clippy;
      rustfmt = pkgs.rustfmt;
    };
  };
  craneLib' = craneLib.overrideToolchain rustToolchain;

  src = lib.cleanSourceWith {
    src = craneLib'.path ../..;
    filter =
      path: type:
      (craneLib'.filterCargoSources path type)
      || (builtins.match ".*authorized_keys$" path != null)
      || (builtins.match ".*\\.(nix|toml|txt|md)$" path != null)
      # Path-flake staging is Rust stage_path_flake_script. The excludes
      # list is path-flake-rsync-excludes.txt (txt suffix above).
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
      # Path-flake staging is Rust stage_path_flake_script, which execs rsync.
      # Crate builder only.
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
in
pkgs.symlinkJoin {
  name = "surmount-deploy-host";
  paths = [ unwrapped ];
  nativeBuildInputs = [ pkgs.makeBinaryWrapper ];
  # SURMOUNT_NIX is deployHostNix/bin/nix. That is not a shell script around nix.
  # Do not wrap host openssh or iproute2.
  # Those closures include git-minimal built with nixos-unstable rustc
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
  # deployHostNix is nix/packages/deploy-host-nix.nix (nixpkgs
  # nix_2_36, 2.36.0) and is a real derivation input, so its closure
  # travels with this wrap into the vendor store and onto horizon. $out/bin/deploy-host is this wrap, so
  # update-flakes and audit-remote can exec deploy-host. Same wrap as
  # deploy, deploy-dry-run and deploy-copy-rehearsal (just-recipe-apps
  # linkFarm). deploy_pipeline.rs takes rsync, tar, bash and the pinned
  # nix from this PATH; ssh, scp and git come from the operator PATH.
  postBuild = ''
    wrapProgram $out/bin/surmount-deploy-host \
      --set SURMOUNT_NIX ${deployHostNix}/bin/nix \
      --prefix PATH : ${
        lib.makeBinPath [
          deployHostNix
          pkgs.rsync
          horizonCargo
          pkgs.jq
          pkgs.gnutar
          pkgs.bash
          pkgs.coreutils
          pkgs.gnused
          pkgs.gnugrep
          pkgs.util-linux
          pkgs.systemd
        ]
      }:$out/bin
    # The wrapped inner nix must exec here, in the build sandbox, from its
    # registered closure. A copied binary with a dangling interpreter fails.
    version_out=$(${deployHostNix}/bin/nix --version)
    if [ "$version_out" != "nix (Nix) 2.36.0" ]; then
      echo "deployHostNix --version: $version_out (want nix (Nix) 2.36.0)" >&2
      exit 1
    fi
    ln -s $out/bin/surmount-deploy-host $out/bin/deploy-host
    wrapProgram $out/bin/surmount-deploy-host-post-switch-smoke \
      --prefix PATH : ${
        lib.makeBinPath [
          pkgs.curl
        ]
      }
  '';
  meta = unwrapped.meta;
  passthru = {
    inherit horizonCargo unwrapped;
    rustc = pkgsRust.rustc;
  };
}
