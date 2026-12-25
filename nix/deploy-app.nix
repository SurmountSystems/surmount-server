# Vendor-only switcher for `nix run .#deploy-rs-switch`.
# Horizon `nix run .#deploy` / `just deploy` is the vendor SSH driver.
# Child nix, nix-instantiate, ssh, and the program live in
# surmount-deploy-host (argv0 deploy-rs-switch / nix / nix-instantiate / ssh).
# Recapture: frozen SURMOUNT_FROZEN_SSH, --checksigs, vendor store_args
# local?store=/nix/store&state=<vendor>/nix/var/nix, no /root/keys,
# never require-sigs false. Bound child Nix uses vendor state as existing
# law. Do not wrap-authored --no-check-sigs. Sign is on horizon.
# Rollback flags stay on the node in nix/deploy-node.nix.
# This file does not activate a profile and does not import upstream checks.
{
  pkgs,
  system,
  deploy-rs,
}:
let
  deployBin = deploy-rs.packages.${system}.deploy-rs;
  vendorCheckout = "/mnt/hdd/projects/server";
  stagingDir = "/root/surmount-path-flake";
  hostLocalDefault = "/root/surmount-server/host-local";
  nodeArg = "path:${stagingDir}#mail-vps";
  vendorStore = "/mnt/hdd/projects/server/vendor/nix-store";
  vendorNixStore = "${vendorStore}/nix/store";
  vendorCa = if pkgs ? cacert then "${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt" else "";
  liveSsh = "/run/current-system/sw/bin/ssh";
  childNixPath = "deploy-rs-child-nix";
  # Recapture strings dest-contracts read from this file. Execution is
  # surmount-deploy-host. store_args is interpolated at store sign, child
  # nix, and nix-instantiate.
  childNixArgs = ''
    extra='${vendorStore}'
    extra_nix='${vendorNixStore}'
    store_args=( --store "local?store=/nix/store&state=${vendorStore}/nix/var/nix" )
    if [ "$("$stat" -c '%d:%i' /nix/store)" != "$("$stat" -c '%d:%i' "$extra_nix")" ]; then
      store_args=( --store "$extra" )
    fi
    SURMOUNT_FROZEN_SSH=$(readlink -f ${liveSsh})
    childNixPath=${childNixPath}
    PATH=${
      if pkgs ? lib && pkgs ? coreutils then pkgs.lib.makeBinPath [ pkgs.coreutils ] else ""
    }:/run/current-system/sw/bin:$PATH
  '';
  recaptureStoreSign = ''nix "''${store_args[@]}" store sign'';
  recaptureChildNix = ''exec nix "''${store_args[@]}" copy --to ssh:// copy --to ssh-ng://'';
  recaptureNixInstantiate = ''nix-instantiate "''${store_args[@]}"'';
  recaptureChildSsh = ''exec "$SURMOUNT_FROZEN_SSH"'';
  recaptureExec = ''
    exec ${deployBin}/bin/deploy --skip-checks --checksigs '${nodeArg}' --dry-activate
    exec ${deployBin}/bin/deploy --skip-checks --checksigs '${nodeArg}'
  '';
  deployHostBin =
    if pkgs ? surmount-deploy-host then
      "${pkgs.surmount-deploy-host}/bin/surmount-deploy-host"
    else
      "${deployBin}/bin/deploy";
  wrapped =
    if pkgs ? surmount-deploy-host && pkgs ? makeBinaryWrapper && pkgs ? stdenvNoCC then
      pkgs.stdenvNoCC.mkDerivation {
        name = "deploy-rs-switch";
        nativeBuildInputs = [ pkgs.makeBinaryWrapper ];
        dontUnpack = true;
        dontConfigure = true;
        dontBuild = true;
        inherit
          childNixArgs
          recaptureStoreSign
          recaptureChildNix
          recaptureNixInstantiate
          recaptureChildSsh
          recaptureExec
          childNixPath
          ;
        installPhase = ''
          mkdir -p $out/bin
          makeBinaryWrapper ${deployHostBin} $out/bin/deploy-rs-switch \
            --set SURMOUNT_DEPLOY_RS_BIN ${deployBin}/bin/deploy \
            --set SURMOUNT_DEPLOY_RS_NODE ${nodeArg} \
            --set SURMOUNT_VENDOR_STORE ${vendorStore} \
            --set SURMOUNT_VENDOR_NIX_STORE ${vendorNixStore} \
            --set SURMOUNT_VENDOR_CHECKOUT ${vendorCheckout} \
            --set SURMOUNT_PATH_FLAKE_STAGING ${stagingDir} \
            --set SURMOUNT_HOST_LOCAL_DEFAULT ${hostLocalDefault} \
            --set SURMOUNT_LIVE_SSH ${liveSsh} \
            --set SURMOUNT_PATH_FLAKE_EXCLUDES ${./path-flake-rsync-excludes.txt} \
            --set NIX_SSL_CERT_FILE ${vendorCa} \
            --set SSL_CERT_FILE ${vendorCa} \
            --prefix PATH : ${
              pkgs.lib.makeBinPath [
                pkgs.coreutils
                pkgs.rsync
                pkgs.gnugrep
                pkgs.findutils
                pkgs.nix
              ]
            }
          ln -s deploy-rs-switch $out/bin/nix
          ln -s deploy-rs-switch $out/bin/nix-instantiate
          ln -s deploy-rs-switch $out/bin/ssh
        '';
      }
    else
      deployBin;
  program =
    if pkgs ? surmount-deploy-host then
      "${wrapped}/bin/deploy-rs-switch"
    else
      "${deployBin}/bin/deploy";
in
{
  type = "app";
  inherit program;
}
