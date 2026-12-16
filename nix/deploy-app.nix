# Vendor-only switcher for `nix run .#deploy-rs-switch`.
# Horizon `nix run .#deploy` / `just deploy` is the vendor SSH driver.
# The program execs the deploy-rs `deploy` binary for node mail-vps.
# Rollback flags stay on the node in nix/deploy-node.nix.
# This file does not activate a profile and does not import upstream checks.
{
  pkgs,
  system,
  deploy-rs,
}:
let
  deployBin = deploy-rs.packages.${system}.deploy-rs;
  # deploy-rs evaluates a path: flake of the root-owned staging directory.
  # A git+file: flake of the vendor checkout (`.#mail-vps`) drops gitignored
  # host-local/. A path: flake of the vendor checkout copies vendor/nix-store
  # into the Nix store. stage_path_flake_script fills the staging
  # directory: vendor checkout without vendor/, .git, target or result*,
  # plus host-local from SURMOUNT_HOST_LOCAL_DIR.
  vendorCheckout = "/mnt/hdd/projects/server";
  stagingDir = "/root/surmount-path-flake";
  hostLocalDefault = "/root/surmount-server/host-local";
  nodeArg = "path:${stagingDir}#mail-vps";
  stagePathFlake = ''
    export SURMOUNT_HOST_LOCAL_DIR="''${SURMOUNT_HOST_LOCAL_DIR:-${hostLocalDefault}}"
    checkout='${vendorCheckout}'
    staging='${stagingDir}'
    host_local="$SURMOUNT_HOST_LOCAL_DIR"
    excludes=${./path-flake-rsync-excludes.txt}
    PATH=${
      pkgs.lib.makeBinPath [
        pkgs.rsync
        pkgs.coreutils
        pkgs.gnugrep
        pkgs.findutils
      ]
    }:$PATH
    if [ ! -d "$checkout" ]; then
      echo "vendor checkout is not a directory: $checkout" >&2
      exit 1
    fi
    if [ ! -r "$excludes" ]; then
      echo "rsync exclude list is not readable: $excludes" >&2
      exit 1
    fi
    if [ ! -d "$host_local" ]; then
      echo "host-local dir missing or not a directory: $host_local" >&2
      exit 1
    fi
    if [ ! -f "$host_local/authorized_keys" ]; then
      echo "lockout risk: no usable SSH authorized key under $host_local" >&2
      exit 1
    fi
    if ! grep -E -q '^(ssh-(ed25519|rsa)|ecdsa-sha2-nistp(256|384|521)|sk-ssh-ed25519@openssh.com|sk-ecdsa-sha2-nistp256@openssh.com) ' "$host_local/authorized_keys"; then
      echo "lockout risk: no usable SSH authorized key under $host_local" >&2
      exit 1
    fi
    umask 077
    mkdir -p -- "$staging"
    chmod 0700 -- "$staging"
    rsync -a --no-owner --no-group --delete --delete-excluded \
      --exclude-from="$excludes" \
      --exclude /host-local/ \
      "$checkout"/ "$staging"/
    chmod 0700 -- "$staging"
    rm -rf -- "$staging/host-local"
    cp -a --no-preserve=ownership "$host_local" "$staging/host-local"
    for p in vendor .git target crates/target; do
      if [ -e "$staging/$p" ]; then
        echo "staged path: flake still contains $p" >&2
        exit 1
      fi
    done
    if find "$staging" -maxdepth 1 -name 'result*' -print -quit | grep -q .; then
      echo "staged path: flake still contains a result* leftover" >&2
      exit 1
    fi
  '';
  vendorStore = "/mnt/hdd/projects/server/vendor/nix-store";
  vendorNixStore = "${vendorStore}/nix/store";
  vendorCa = "${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt";
  liveSsh = "/run/current-system/sw/bin/ssh";
  # deploy-rs test_flake_support is: nix eval --expr builtins.getFlake
  # (stdout and stderr discarded). Vendor pkgs.nix on PATH fixed
  # flake-support ENOENT. Recapture START=2026-12-08T17:21:57Z EXIT=1
  # then warned that flakes were missing and ran nix-instantiate
  # --read-write-mode, which chowned /nix/store (Invalid argument).
  # Recapture START=2026-12-08T17:51:33Z EXIT=1 nested vendor --store
  # on the vendor bind and chowned vendor/nix-store/nix/store.
  # Probe in nix run userns: vendor 2.35.6 eval getFlake chowns
  # /nix/store EINVAL. Same eval with --option build-users-group ""
  # prints primop getFlake and exits 0. Skip nested --store when
  # /nix/store is already vendor. Always pass experimental features
  # and empty build-users-group. Recapture START=2026-12-08T18:02:10Z
  # EXIT=1 took the flakes path (nix eval --json .#deploy) then SSL CA
  # 77 on /etc/ssl/certs/ca-certificates.crt (host nss-cacert dangles
  # when vendor is bound over /nix/store). Pass vendor cacert.
  # Recapture START=2026-12-08T18:07:23Z END=2026-12-08T18:12:26Z
  # EXIT=1 copied from cache.nixos.org then failed setgroups while
  # setting up the build environment. Pass
  # require-drop-supplementary-groups false. Recapture
  # START=2026-12-08T18:13:48Z END=2026-12-08T18:17:13Z EXIT=1 then
  # failed bootstrap-stage0-glibc-minimal-bootstrap with missing
  # system features gccarch-x86-64-v3. Pass extra-system-features.
  # Do not set require-sigs false. Do not overrideAttrs wrap OpenSSH.
  # Recapture START=2026-12-09T04:24:14Z
  # END=2026-12-09T04:51:43Z EXIT=1 unique remaining:
  # Could not find executable 'ssh'; failed to start SSH
  # connection to surmount-1; Copy exited with status 1.
  # PATH already prepended /run/current-system/sw/bin. Live ssh
  # is openssh-10.5p1 43zp0r02. Vendor store does not contain
  # that path (EXTRA_HAS_LIVE_SSH=no). Vendor --store bind
  # makes live ssh dangle. Wrap PATH must not add OpenSSH (linux-pam
  # / systemd / util-linux recursion). Wrap PATH has pkgs.coreutils.
  # Child nix always runs real nix copy --to ssh:// and ssh-ng://.
  # Sign on horizon, not on the target. Store sign stays interpolated
  # with store_args so the bound vendor DB is used when a key is
  # readable; the wrap does not require the key on surmount-1.
  # Bound child uses local?store=/nix/store&state=<vendor>/nix/var/nix
  # (vendor DB). Nested --store "$extra" stays skipped when bound
  # (chown recapture 2026-12-08). Unbound keeps --store "$extra".
  # Occupancy serialized: do not overlap vendor --store clients.
  childNixArgs = ''
    extra='${vendorStore}'
    extra_nix='${vendorNixStore}'
    stat='${pkgs.coreutils}/bin/stat'
    store_args=()
    ca='${vendorCa}'
    if [ "$("$stat" -c '%d:%i' /nix/store)" != "$("$stat" -c '%d:%i' "$extra_nix")" ]; then
      store_args=(--store "$extra")
      ca="$extra$ca"
    else
      store_args=(--store "local?store=/nix/store&state=''${extra}/nix/var/nix")
    fi
    export SSL_CERT_FILE="$ca"
    export NIX_SSL_CERT_FILE="$ca"
  '';
  childNix = pkgs.writeShellScriptBin "nix" ''
    ${childNixArgs}
    is_copy=0
    to_ssh=0
    prev=
    for a in "$@"; do
      if [ "$a" = "copy" ]; then
        is_copy=1
      fi
      if [ "$prev" = "--to" ]; then
        case "$a" in
          ssh://*|ssh-ng://*)
            to_ssh=1
            ;;
        esac
      fi
      prev="$a"
    done
    if [ "$is_copy" -eq 1 ] && [ "$to_ssh" -eq 1 ]; then
      if test -r "''${SURMOUNT_BUILDER_SECRET_KEY_FILE:-}"; then
        for a in "$@"; do
          case "$a" in
            /nix/store/*)
              ${pkgs.nix}/bin/nix store sign \
                --extra-experimental-features 'nix-command flakes' \
                "''${store_args[@]}" \
                --option build-users-group "" \
                --option require-drop-supplementary-groups false \
                --key-file "$SURMOUNT_BUILDER_SECRET_KEY_FILE" \
                -r "$a" || exit 1
              ;;
          esac
        done
      fi
    fi
    exec ${pkgs.nix}/bin/nix \
      --extra-experimental-features 'nix-command flakes' \
      "''${store_args[@]}" \
      --option build-users-group "" \
      --option require-drop-supplementary-groups false \
      --option extra-system-features gccarch-x86-64-v3 \
      --option ssl-cert-file "$ca" \
      --option max-jobs 32 \
      --option cores 32 \
      "$@"
  '';
  childNixInstantiate = pkgs.writeShellScriptBin "nix-instantiate" ''
    ${childNixArgs}
    exec ${pkgs.nix}/bin/nix-instantiate \
      --extra-experimental-features 'nix-command flakes' \
      "''${store_args[@]}" \
      --option build-users-group "" \
      --option require-drop-supplementary-groups false \
      --option extra-system-features gccarch-x86-64-v3 \
      --option ssl-cert-file "$ca" \
      --option max-jobs 32 \
      --option cores 32 \
      "$@"
  '';
  # Real frozen ssh. deploy-rs Command::new("ssh") after the profile
  # is already in vendor store. Live /run/current-system/sw/bin/ssh
  # dangles under vendor --store bind. Do not nsenter pid 1. Do not
  # stub dry-run ssh. Occupancy serialized: do not overlap vendor
  # --store clients.
  childSsh = pkgs.writeShellScriptBin "ssh" ''
    if [ -z "''${SURMOUNT_FROZEN_SSH:-}" ]; then
      echo "Could not find executable 'ssh'" >&2
      exit 127
    fi
    if [ -x "$SURMOUNT_FROZEN_SSH" ]; then
      exec "$SURMOUNT_FROZEN_SSH" "$@"
    fi
    echo "Could not find executable 'ssh'" >&2
    exit 127
  '';
  childNixPath = pkgs.symlinkJoin {
    name = "deploy-rs-child-nix";
    paths = [
      childSsh
      childNix
      childNixInstantiate
      pkgs.coreutils
    ];
  };
  # Single quotes so the shell does not treat # as a comment.
  # Approved vendor inner is run .#deploy-rs-switch -- --dry-run.
  # serokell deploy-rs 34e1c589 src/cli.rs has dry_activate as
  # --dry-activate. Clap has no --dry-run. extra_build_args is last=true.
  # Recapture EXIT=2 was: unexpected argument --dry-run. Passing
  # --dry-run after -- would send it to nix build and would not realize
  # the profile. Map incoming --dry-run onto --dry-activate only.
  # Occupancy serialized: do not overlap vendor --store clients.
  # Both dry-run and real copy frozen live ssh into the vendor store.
  # Sign is on horizon, not here. Do not require the secret key.
  surmountExecLine = ''
        export PATH=${childNixPath}/bin:/run/current-system/sw/bin:$PATH
        export NIX_CONFIG="experimental-features = nix-command flakes
    require-drop-supplementary-groups = false
    extra-system-features = gccarch-x86-64-v3"
        export NIX_SSL_CERT_FILE='${vendorCa}'
        export SSL_CERT_FILE='${vendorCa}'
        dry_activate=0
        filtered=()
        for a in "$@"; do
          if [ "$a" = "--dry-run" ]; then
            dry_activate=1
          else
            filtered+=("$a")
          fi
        done
        extra='${vendorStore}'
        extra_nix='${vendorNixStore}'
        stat='${pkgs.coreutils}/bin/stat'
        if [ -z "''${SURMOUNT_FROZEN_SSH:-}" ]; then
          if [ -x ${liveSsh} ]; then
            SURMOUNT_FROZEN_SSH=$(${pkgs.coreutils}/bin/readlink -f ${liveSsh})
          fi
          if [ -n "$SURMOUNT_FROZEN_SSH" ] && [ "$("$stat" -c '%d:%i' /nix/store)" != "$("$stat" -c '%d:%i' "$extra_nix")" ]; then
            ${pkgs.nix}/bin/nix \
              --extra-experimental-features 'nix-command flakes' \
              copy --to "$extra" "$SURMOUNT_FROZEN_SSH" || exit 1
          fi
          export SURMOUNT_FROZEN_SSH
        fi
        ${stagePathFlake}
        if [ "$dry_activate" -eq 1 ]; then
          exec ${deployBin}/bin/deploy --skip-checks --checksigs '${nodeArg}' --dry-activate
        fi
        exec ${deployBin}/bin/deploy --skip-checks --checksigs '${nodeArg}' "''${filtered[@]}"
  '';
  # writeShellScript is a derivation. Flake apps require program to be
  # the executable store path. This script's output is that file.
  program = "${pkgs.writeShellScript "deploy-rs-mail-vps" surmountExecLine}";
in
{
  # Flake apps allow only type, program and meta (nix flake check).
  type = "app";
  inherit program;
}
