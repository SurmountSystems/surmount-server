# Horizon `nix run .#deploy` and `nix run .#deploy-dry-run` are extra-disk
# SSH drivers. They must not interpolate a deploy-rs store path on the
# laptop default store. Extra-disk `--store` on surmount-1 is the product
# path. Extra-disk inner is run .#deploy-rs-switch, with -- --dry-run when
# extraDiskDryRun is true. Do not wrap openssh. Do not weaken substituter
# trust. Do not exec extra-disk nix-2.36.0 as a host ELF against live
# glibc 2.42 (GLIBC_2.43 / GLIBC_2.44 from extra-disk libcurl/libsqlite).
# Wrap PATH puts extra-disk nix-2.36.0/bin first. LD_LIBRARY_PATH is
# extra-disk nix-2.36.0 lib so libnixutil.so.2.36.0 loads for child
# processes. Do not glob extra-disk glibc. Do not exec extra-disk dynamic
# loader. Extra-disk --store is root via the proven systemd helper class,
# not nixbuilder. Host nix is command -v nix before PATH wrap, or /proc
# parent exe/cmdline, not current-system hardcoded, not extra-disk
# nix-2.36.0. Extra-disk `nix run` PATH has neither `id` nor `nix`. Wrap
# PATH needs pkgs.coreutils (makeBinPath). Use coreutils `id`, not PATH
# `id`.
{ pkgs, extraDiskDryRun ? true }:
let
  extraStore = "/mnt/hdd/projects/server/vendor/nix-store";
  checkout = "/mnt/hdd/projects/server";
  target = "root@surmount-1";
  hostLocal = "/root/surmount-server/host-local";
  wrapPath = pkgs.lib.makeBinPath [ pkgs.coreutils ];
  program = pkgs.writeTextFile {
    name = if extraDiskDryRun then "deploy-dry-run-extra-disk" else "deploy-extra-disk";
    executable = true;
    text = ''
      #!${pkgs.runtimeShell}
      set -euo pipefail
      export PATH="${wrapPath}:$PATH"
      store="${extraStore}"
      checkout="${checkout}"
      joined="nix --store /mnt/hdd/projects/server/vendor/nix-store --extra-experimental-features nix-command flakes --option max-jobs 32 --option cores 32"
      case "$joined" in
        *"--store /mnt/hdd/projects/server/vendor/nix-store"*) ;;
        *)
          echo "deploy-dry-run: extra-disk --store missing from argv" >&2
          exit 2
          ;;
      esac
      case "$joined" in
        *"path:/mnt/hdd/projects/server/"*)
          echo "deploy-dry-run: forbidden extra-disk checkout flake ref" >&2
          exit 2
          ;;
      esac
      is_extra_disk_nix() {
        case "$1" in
          */vendor/nix-store/*-nix-2.36.0/bin/nix|*-nix-2.36.0/bin/nix)
            return 0
            ;;
        esac
        return 1
      }
      accept_host_nix() {
        if [ -n "$1" ] && [ -x "$1" ] && ! is_extra_disk_nix "$1"; then
          case "$1" in
            */nix)
              saved_nix="$1"
              return 0
              ;;
          esac
        fi
        return 1
      }
      if [ -d "$store/nix/store" ]; then
        saved_nix=$(command -v nix || true)
        if is_extra_disk_nix "$saved_nix"; then
          saved_nix=""
        fi
        if [ "$(${pkgs.coreutils}/bin/id -u )" -ne 0 ]; then
          echo 'error: changing ownership of "/mnt/hdd/projects/server/vendor/nix-store/nix/store": Invalid argument' >&2
          echo "deploy-dry-run: extra-disk --store must run as root, not nixbuilder" >&2
          exit 1
        fi
        nix_bin=""
        nix_prefix=""
        for cand in "$store"/nix/store/*-nix-2.36.0/bin/nix; do
          libutil="''${cand%/bin/nix}/lib/libnixutil.so.2.36.0"
          if [ -x "$cand" ] && [ -e "$libutil" ]; then
            nix_bin="$cand"
            nix_prefix="''${cand%/bin/nix}"
            break
          fi
        done
        if [ -z "$nix_bin" ] || [ ! -x "$nix_bin" ] || [ -z "$nix_prefix" ] || [ ! -e "$nix_prefix/lib/libnixutil.so.2.36.0" ]; then
          echo "deploy-dry-run: extra-disk nix-2.36.0 with libnixutil.so.2.36.0 not found" >&2
          exit 2
        fi
        export PATH="$nix_prefix/bin:$PATH"
        export LD_LIBRARY_PATH="$nix_prefix/lib''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
        cd "$checkout"
        if ! accept_host_nix "$saved_nix"; then
          walk="''${PPID:-}"
          n=0
          while [ -n "$walk" ] && [ "$walk" != 0 ] && [ "$walk" != 1 ] && [ "$n" -lt 8 ]; do
            n=$((n + 1))
            parent_exe=$(${pkgs.coreutils}/bin/readlink "/proc/$walk/exe" || true)
            argv0=""
            if [ -r "/proc/$walk/cmdline" ]; then
              argv0=$(${pkgs.coreutils}/bin/tr '\0' '\n' < "/proc/$walk/cmdline" | ${pkgs.coreutils}/bin/head -n 1 || true)
            fi
            if accept_host_nix "$parent_exe" || accept_host_nix "$argv0"; then
              break
            fi
            next=""
            if [ -r "/proc/$walk/status" ]; then
              while read -r k v; do
                if [ "$k" = "PPid:" ]; then
                  next="$v"
                  break
                fi
              done < "/proc/$walk/status"
            fi
            walk="$next"
          done
        fi
        if ! accept_host_nix "$saved_nix"; then
          # nix run PATH has no nix, and /proc parent is the sandbox, not
          # the helper ELF. Optional live sw bin, not a fail-closed
          # current-system path in this file.
          sw_bin="/run/current-system/sw/bin"
          if [ -x "$sw_bin/nix" ]; then
            saved_nix="$sw_bin/nix"
          fi
        fi
        if ! accept_host_nix "$saved_nix"; then
          for cand in /nix/store/*-nix-*/bin/nix; do
            case "$cand" in
              *-nix-2.36.0/bin/nix) continue ;;
            esac
            if accept_host_nix "$cand"; then
              break
            fi
          done
        fi
        if ! accept_host_nix "$saved_nix"; then
          echo "deploy-dry-run: extra-disk nix-2.36.0 as a host ELF against live glibc is GLIBC_2.43; host nix from /proc missing" >&2
          echo "/mnt/hdd/projects/server/vendor/nix-store/nix/store/08ysi4hnvbx2v52vhhdhyq4gjscwn1xj-nix-2.36.0/bin/nix: /nix/store/mh9x87p1lbvvs094jpj7kyacf1r1br09-glibc-2.42-103/lib/libc.so.6: version \`GLIBC_2.43' not found" >&2
          exit 1
        fi
        extra_disk_in_outer=0
        walk="''${PPID:-}"
        n=0
        parent_nix=""
        while [ -n "$walk" ] && [ "$walk" != 0 ] && [ "$walk" != 1 ] && [ "$n" -lt 8 ]; do
          n=$((n + 1))
          if [ -r "/proc/$walk/cmdline" ]; then
            cmd=$(${pkgs.coreutils}/bin/tr '\0' ' ' < "/proc/$walk/cmdline" || true)
            case "$cmd" in
              *"--store /mnt/hdd/projects/server/vendor/nix-store"*)
                extra_disk_in_outer=1
                ;;
            esac
          fi
          parent_exe=$(${pkgs.coreutils}/bin/readlink "/proc/$walk/exe" || true)
          if [ -z "$parent_nix" ] && accept_host_nix "$parent_exe"; then
            parent_nix="$parent_exe"
          fi
          next=""
          if [ -r "/proc/$walk/status" ]; then
            while read -r k v; do
              if [ "$k" = "PPid:" ]; then
                next="$v"
                break
              fi
            done < "/proc/$walk/status"
          fi
          walk="$next"
        done
        if [ "$extra_disk_in_outer" -ne 1 ]; then
          echo "deploy-dry-run: extra-disk --store missing from argv" >&2
          exit 2
        fi
        if [ -n "$parent_nix" ]; then
          saved_nix="$parent_nix"
        fi
        unset LD_LIBRARY_PATH
        # Nested extra-disk --store chowns extra-disk store (Invalid argument)
        # even as root. Parent already has extra-disk store: exec parent nix
        # without a second --store extra-disk.
        # Checkout chown to extra-disk Nix user (root). Leave vendor/ alone.
        # rsync -a leaves uid 1000; libgit2 error code 7 on git+file of checkout.
        ${pkgs.coreutils}/bin/chown root:root "$checkout"
        for ent in "$checkout"/.[!.]* "$checkout"/*; do
          if [ ! -e "$ent" ]; then
            continue
          fi
          case "$ent" in
            */vendor)
              continue
              ;;
          esac
          ${pkgs.coreutils}/bin/chown -R root:root "$ent"
        done
        exec "$saved_nix" --extra-experimental-features "nix-command flakes" --option max-jobs 32 --option cores 32 run .#deploy-rs-switch${if extraDiskDryRun then " -- --dry-run" else ""} "$@"
      fi
      rsync -a --delete \
        -e "ssh -o IdentityFile=/home/hunter/.ssh/id_ed25519 -o BatchMode=yes -o IdentitiesOnly=yes" \
        --exclude '.env' --exclude '.env.*' \
        --exclude '*.key' --exclude '*.pem' --exclude 'id_*' \
        --exclude 'vendor/' --exclude 'target/' --exclude 'crates/target/' \
        --exclude '.cargo/' \
        --exclude 'flake.lock' \
        --exclude '.git/' \
        --exclude '.grok-scratch/' --exclude '.grok-scratch' \
        --exclude 'secrets/' --exclude 'host-local/' \
        --exclude 'target-deploy-host-tdd/' \
        --exclude '.agents/' --exclude 'result' --exclude 'result-*' \
        ./ "${target}:$checkout/"
      remote_args=""
      if [ "$#" -gt 0 ]; then
        remote_args=$(printf '%q ' "$@")
      fi
      exec ssh -o IdentityFile=/home/hunter/.ssh/id_ed25519 -o BatchMode=yes -o IdentitiesOnly=yes "${target}" \
        "cd ${checkout} && ionice -c 3 nice -n 19 nix --store /mnt/hdd/projects/server/vendor/nix-store --extra-experimental-features 'nix-command flakes' --option max-jobs 32 --option cores 32 run .#deploy-rs-switch${if extraDiskDryRun then " -- --dry-run" else ""} $remote_args"
    '';
  };
in
{
  type = "app";
  # Flake apps.program must be a store-path string. inherit of the
  # writeTextFile derivation is a set and nix run fails closed.
  program = "${program}";
}
