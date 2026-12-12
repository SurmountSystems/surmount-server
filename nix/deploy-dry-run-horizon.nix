# Horizon nix run .#deploy and nix run .#deploy-dry-run are the same
# four-step helper as just deploy. They must not interpolate a
# deploy-rs store path on the laptop default store (mkPkgsBare
# writeTextFile only). just deploy is the product path and is not nix
# run of this app. Dry-run last flag is --dry-run, mapped to
# --dry-activate. Do not weaken substituter trust. IdentityFile is
# SURMOUNT_SSH_KEY or HOME/.ssh/id_ed25519. Never a path flake of the
# vendor checkout. Step 4 realizes patched deploy-rs with --builders ''
# from the staged path flake after horizon_stage exists, not
# github:serokell/deploy-rs/34e1c5895f8bfd00e2dfb12548c0041407dce717
# and not bare .#packages.x86_64-linux.deploy-rs. Runs that binary on
# horizon. Do not copy it onto surmount-1 via ssh://. Leftover vendor
# tool is nix run .#deploy-rs-switch. just deploy must not call it.
{
  pkgs,
  vendorDryRun ? true,
}:
let
  wrapPath = pkgs.lib.makeBinPath [ pkgs.coreutils ];
  extraFlag = if vendorDryRun then "--dry-run" else "";
  program = pkgs.writeTextFile {
    name = if vendorDryRun then "deploy-dry-run-horizon" else "deploy-horizon";
    executable = true;
    text = ''
      #!${pkgs.runtimeShell}
      set -euo pipefail
      ssh_key="''${SURMOUNT_SSH_KEY:-$HOME/.ssh/id_ed25519}"
      host_local_src="$HOME/.local/share/surmount/host-local"
      builder_key_file="''${SURMOUNT_BUILDER_SECRET_KEY_FILE:-$HOME/.ssh/surmount-builder-1.nix-signing.sec}"
      extra_flag='${extraFlag}'
      if [ "$extra_flag" = "--dry-run" ]; then
        extra_rs=--dry-activate
      else
        extra_rs=$extra_flag
      fi
      if [ ! -f "$builder_key_file" ] || [ ! -r "$builder_key_file" ]; then
        echo "deploy: builder signing key file is missing or unreadable (default ~/.ssh/surmount-builder-1.nix-signing.sec, override SURMOUNT_BUILDER_SECRET_KEY_FILE)" >&2
        exit 1
      fi
      export PATH="${wrapPath}:$PATH"
      export NIX_SSHOPTS="-o IdentityFile=''${ssh_key} -o BatchMode=yes -o IdentitiesOnly=yes"
      ssh_base=(ssh -o IdentityFile="$ssh_key" -o BatchMode=yes -o IdentitiesOnly=yes)
      target=root@surmount-1
      # ssh joins argv with spaces and the remote shell re-splits it, so quote the whole bash -lc script with %q.
      rbash() { "''${ssh_base[@]}" "$target" -- "bash -lc $(printf '%q' "$1")"; }
      host_local_dst=/root/surmount-server/host-local
      builder_key='surmount-builder-1:2wSqYlhUy5k5Sd7qixG6sHxkOt6CU3IIL8Ty3ZKC01I='
      require_idle() {
        COUNT=0
        if "''${ssh_base[@]}" "$target" -- ps -eo comm,args | grep -F -- "--store /mnt/hdd/projects/server/vendor/nix-store" | grep -q .; then
          echo "deploy: vendor Nix occupancy is not COUNT=0" >&2
          exit 1
        fi
      }
      require_idle
      "''${ssh_base[@]}" "$target" -- mkdir -p "$host_local_dst"
      rsync -a --delete -e "ssh -o IdentityFile=''${ssh_key} -o BatchMode=yes -o IdentitiesOnly=yes" "''${host_local_src}/" "''${target}:''${host_local_dst}/"
      src_names=$(find "$host_local_src" -mindepth 1 -printf '%P\n' | sort)
      dst_names=$("''${ssh_base[@]}" "$target" -- "find \"$host_local_dst\" -mindepth 1 -printf '%P\\n'" | sort)
      if [ "$src_names" != "$dst_names" ]; then
        echo "deploy: host-local exact-sync failed; stray files remain" >&2
        exit 1
      fi
      require_idle
      activatable=$(rbash "set -euo pipefail; export PATH=/run/current-system/sw/bin:\$PATH; cd /mnt/hdd/projects/server; unset NIX_STORE; export MAKEFLAGS=-j32 NIX_BUILD_CORES=32 CARGO_BUILD_JOBS=32; export SURMOUNT_HOST_LOCAL_DIR=/root/surmount-server/host-local; bash nix/deploy-rs-stage-path-flake.sh /mnt/hdd/projects/server /root/surmount-path-flake /root/surmount-server/host-local nix/path-flake-rsync-excludes.txt; ionice -c 3 nice -n 19 nix --store /mnt/hdd/projects/server/vendor/nix-store --extra-experimental-features 'nix-command flakes' --option max-jobs 32 --option cores 32 build --no-link --print-out-paths path:/root/surmount-path-flake#deploy.nodes.mail-vps.profiles.system.path")
      if [ -z "$activatable" ]; then
        echo "deploy: vendor-store build printed an empty activatable path" >&2
        exit 1
      fi
      printf '%s\n' "$activatable"
      just deploy-copy-rehearsal --host "''${target#root@}" "$activatable"
      nar_line=$(rbash "export PATH=/run/current-system/sw/bin:\$PATH; nix --store /mnt/hdd/projects/server/vendor/nix-store --extra-experimental-features nix-command path-info -S $activatable")
      nar_size=''${nar_line##*[[:space:]]}
      avail=$(rbash "df -B1 --output=avail /nix | tail -n 1 | tr -d ' '")
      margin=$((nar_size / 10))
      needed=$((nar_size + margin))
      if [ "$avail" -lt "$needed" ]; then
        echo "deploy: live /nix avail is short of NAR size plus 10 percent margin" >&2
        exit 1
      fi
      require_idle
      nix --extra-experimental-features 'nix-command flakes' store sign -r --key-file "$builder_key_file" --store 'ssh-ng://root@surmount-1?remote-store=/mnt/hdd/projects/server/vendor/nix-store' "$activatable"
      rbash "set -euo pipefail; export PATH=/run/current-system/sw/bin:\$PATH; trusted=\$(nix config show trusted-public-keys); extra=(); if ! printf '%s' \"\$trusted\" | grep -F -q \"''${builder_key}\"; then extra=(--option extra-trusted-public-keys \"''${builder_key}\"); fi; nix --extra-experimental-features 'nix-command flakes' copy --from /mnt/hdd/projects/server/vendor/nix-store --to daemon \"\''${extra[@]}\" $activatable"
      ./nix/deploy-preflight.sh "$activatable"
      case "$(uname -m)" in
        x86_64) nix_system=x86_64-linux ;;
        aarch64) nix_system=aarch64-linux ;;
        *) echo "deploy: unsupported uname -m" >&2; exit 1 ;;
      esac
      empty_builders=""
      evaluated=$(rbash "export PATH=/run/current-system/sw/bin:\$PATH; nix --extra-experimental-features 'nix-command flakes' eval --raw path:/root/surmount-path-flake#deploy.nodes.mail-vps.profiles.system.path")
      if [ "$evaluated" != "$activatable" ]; then
        echo "deploy: evaluated profile path does not equal activatable" >&2
        exit 1
      fi
      # Stage the same path: flake on horizon: the vendor checkout's commit from this repo's
      # git objects, staged by that commit's deploy-rs-stage-path-flake.sh, with host-local
      # from ''${host_local_src}. deploy-rs evaluates this flake, never /root/surmount-path-flake.
      vendor_rev=$(rbash "set -euo pipefail; export PATH=/run/current-system/sw/bin:\$PATH; cd /mnt/hdd/projects/server; if [ -n \"\$(git status --porcelain --untracked-files=no)\" ]; then echo 'deploy: vendor checkout has tracked changes' >&2; exit 1; fi; git rev-parse HEAD")
      repo_dir=$(git rev-parse --show-toplevel)
      if ! git -C "$repo_dir" cat-file -e "''${vendor_rev}^{commit}"; then
        echo "deploy: vendor checkout commit is not in the horizon repo" >&2
        exit 1
      fi
      horizon_src=$(mktemp -d)
      horizon_stage=$(mktemp -d)
      trap 'rm -rf "$horizon_src" "$horizon_stage"' EXIT
      git -C "$repo_dir" archive --format=tar "$vendor_rev" | tar -x -C "$horizon_src"
      bash "$horizon_src/nix/deploy-rs-stage-path-flake.sh" "$horizon_src" "$horizon_stage" "$host_local_src" "$horizon_src/nix/path-flake-rsync-excludes.txt"
      deploy_bin=$(nix build --builders "$empty_builders" --no-link --print-out-paths "path:''${horizon_stage}#packages.''${nix_system}.deploy-rs")
      horizon_evaluated=$(nix --extra-experimental-features 'nix-command flakes' eval --builders "$empty_builders" --raw "path:''${horizon_stage}#deploy.nodes.mail-vps.profiles.system.path")
      if [ "$horizon_evaluated" != "$activatable" ]; then
        echo "deploy: horizon-staged evaluated profile path does not equal activatable" >&2
        exit 1
      fi
      if [ -n "$extra_rs" ]; then
        NIX_CONFIG="builders =" "$deploy_bin/bin/deploy" --skip-checks --remote-build --ssh-opts "-o IdentityFile=''${ssh_key} -o BatchMode=yes -o IdentitiesOnly=yes" "path:''${horizon_stage}#mail-vps" "$extra_rs" "$@"
      else
        NIX_CONFIG="builders =" "$deploy_bin/bin/deploy" --skip-checks --remote-build --ssh-opts "-o IdentityFile=''${ssh_key} -o BatchMode=yes -o IdentitiesOnly=yes" "path:''${horizon_stage}#mail-vps" "$@"
      fi
    '';
  };
in
{
  type = "app";
  # Flake apps.program must be a store-path string. inherit of the
  # writeTextFile derivation is a set and nix run fails closed.
  program = "${program}";
  meta.description =
    if vendorDryRun then
      "Four-step helper with --dry-run mapped to --dry-activate"
    else
      "Four-step helper without --dry-activate";
}
