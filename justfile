# Surmount Server developer tasks.
# A recipe body is one `nix run .#<name> -- "$@"` line, or a dependency
# list with no shell. just deploy and just deploy-dry-run share
# _deploy-pipeline (four steps). Occupancy serialized: do not overlap
# vendor --store clients. 1. Build the activatable profile in the
# vendor store on surmount-1. 2. Rehearse live copy, then fail closed
# on short /nix headroom. 3. Sign on horizon via ssh-ng remote-store.
# Secret key never on surmount-1. 4. Import --to daemon, run
# nix/deploy-preflight.sh, then realize deploy-rs on horizon with
# --builders '' from the staged path flake packages.deploy-rs after
# horizon_stage exists (not unsigned vendor cargo) and run that
# binary on horizon with --skip-checks --remote-build. Do not copy
# deploy-rs onto surmount-1 via ssh://.
# Dry-run last flag is --dry-run (maps to --dry-activate). They must
# not be a laptop Nix client. The leftover vendor switcher app is not
# this recipe. IdentityFile is SURMOUNT_SSH_KEY or
# home_directory()/.ssh/id_ed25519. Never a path flake of the vendor
# checkout. Most other flake apps exec surmount-deploy-host with that
# recipe name (argv0). Agents run just deploy-dry-run. They must not
# run just deploy.
# Guest (remote builder) down: BUILD_LOCAL=true just <recipe>
# sets NIX_CONFIG builders empty so this laptop compiles. Not a SKU.

set shell := ["bash", "-euo", "pipefail", "-c"]
set positional-arguments := true

# Honor BUILD_LOCAL for every recipe that calls nix (including nix run).
export NIX_CONFIG := if env_var_or_default("BUILD_LOCAL", "") == "" { env_var_or_default("NIX_CONFIG", "") } else { "builders =\nmax-jobs = auto\n" }

# ssh-ng keepalives. An operator-set NIX_SSHOPTS is left as-is.
export NIX_SSHOPTS := env_var_or_default("NIX_SSHOPTS", "-o ServerAliveInterval=30 -o ServerAliveCountMax=10 -o TCPKeepAlive=yes -o ConnectionAttempts=3")

default:
    nix run .#default -- "$@"

check: fmt clippy test

ci:
    nix run .#ci -- "$@"

check-remote:
    nix run .#check-remote -- "$@"

audit-remote:
    nix run .#audit-remote -- "$@"

remote-nix-build installable label:
    nix run .#remote-nix-build -- "$@"

audit:
    nix run .#audit -- "$@"

deny:
    nix run .#deny -- "$@"

check-ci: ci

fmt:
    nix run .#fmt -- "$@"

fmt-write:
    nix run .#fmt-write -- "$@"

test:
    nix run .#test -- "$@"

clippy:
    nix run .#clippy -- "$@"

dev:
    nix run .#dev -- "$@"

e2e:
    nix run .#e2e -- "$@"

e2e-host:
    nix run .#e2e-host -- "$@"

publish *args:
    nix run .#publish -- "$@"


# Occupancy serialized: do not overlap vendor --store clients.
# extra_deploy_flag is --dry-run (maps to --dry-activate) or empty.
# Shebang so the four steps share one shell. Do not pass a dummy argv0.
# Do not echo SURMOUNT_BUILDER_SECRET_KEY_FILE. See also GitHub issue 50.
[private]
_deploy-pipeline extra_deploy_flag *args:
    #!/usr/bin/env bash
    set -euo pipefail
    ssh_key={{ quote(env("SURMOUNT_SSH_KEY", home_directory() / ".ssh/id_ed25519")) }}
    host_local_src={{ quote(home_directory() / ".local/share/surmount/host-local") }}
    builder_key_file={{ quote(env("SURMOUNT_BUILDER_SECRET_KEY_FILE", home_directory() / ".ssh/surmount-builder-1.nix-signing.sec")) }}
    extra_flag={{ quote(extra_deploy_flag) }}
    extra_args={{ quote(args) }}
    if [ "$extra_flag" = "--dry-run" ]; then
      extra_rs=--dry-activate
    else
      extra_rs=$extra_flag
    fi
    if [ ! -f "$builder_key_file" ] || [ ! -r "$builder_key_file" ]; then
      echo "deploy: builder signing key file is missing or unreadable (default ~/.ssh/surmount-builder-1.nix-signing.sec, override SURMOUNT_BUILDER_SECRET_KEY_FILE)" >&2
      exit 1
    fi
    export NIX_SSHOPTS="-o IdentityFile=${ssh_key} -o BatchMode=yes -o IdentitiesOnly=yes"
    ssh_base=(ssh -o IdentityFile="$ssh_key" -o BatchMode=yes -o IdentitiesOnly=yes)
    target=root@surmount-1
    # ssh joins argv with spaces and the remote shell re-splits it, so quote the whole bash -lc script with %q.
    rbash() { "${ssh_base[@]}" "$target" -- "bash -lc $(printf '%q' "$1")"; }
    host_local_dst=/root/surmount-server/host-local
    builder_key='surmount-builder-1:2wSqYlhUy5k5Sd7qixG6sHxkOt6CU3IIL8Ty3ZKC01I='
    require_idle() {
      COUNT=0
      if "${ssh_base[@]}" "$target" -- ps -eo comm,args | grep -F -- "--store /mnt/hdd/projects/server/vendor/nix-store" | grep -q .; then
        echo "deploy: vendor Nix occupancy is not COUNT=0" >&2
        exit 1
      fi
    }
    require_idle
    "${ssh_base[@]}" "$target" -- mkdir -p "$host_local_dst"
    rsync -a --delete -e "ssh -o IdentityFile=${ssh_key} -o BatchMode=yes -o IdentitiesOnly=yes" "${host_local_src}/" "${target}:${host_local_dst}/"
    src_names=$(find "$host_local_src" -mindepth 1 -printf '%P\n' | sort)
    dst_names=$("${ssh_base[@]}" "$target" -- "find \"$host_local_dst\" -mindepth 1 -printf '%P\\n'" | sort)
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
    just deploy-copy-rehearsal "$activatable"
    nar_line=$(rbash "export PATH=/run/current-system/sw/bin:\$PATH; nix --store /mnt/hdd/projects/server/vendor/nix-store --extra-experimental-features nix-command path-info -S $activatable")
    nar_size=${nar_line##*[[:space:]]}
    avail=$(rbash "df -B1 --output=avail /nix | tail -n 1 | tr -d ' '")
    margin=$((nar_size / 10))
    needed=$((nar_size + margin))
    if [ "$avail" -lt "$needed" ]; then
      echo "deploy: live /nix avail is short of NAR size plus 10 percent margin" >&2
      exit 1
    fi
    require_idle
    nix --extra-experimental-features 'nix-command flakes' store sign -r --key-file "$builder_key_file" --store 'ssh-ng://root@surmount-1?remote-store=/mnt/hdd/projects/server/vendor/nix-store' "$activatable"
    rbash "set -euo pipefail; export PATH=/run/current-system/sw/bin:\$PATH; trusted=\$(nix config show trusted-public-keys); extra=(); if ! printf '%s' \"\$trusted\" | grep -F -q '${builder_key}'; then extra=(--option extra-trusted-public-keys '${builder_key}'); fi; nix --extra-experimental-features 'nix-command flakes' copy --from /mnt/hdd/projects/server/vendor/nix-store --to daemon \"\${extra[@]}\" $activatable"
    bash {{ quote(justfile_directory() / "nix/deploy-preflight.sh") }} "$activatable"
    case "$(uname -m)" in
      x86_64) nix_system=x86_64-linux ;;
      aarch64) nix_system=aarch64-linux ;;
      *) echo "deploy: unsupported uname -m" >&2; exit 1 ;;
    esac
    evaluated=$(rbash "export PATH=/run/current-system/sw/bin:\$PATH; nix --extra-experimental-features 'nix-command flakes' eval --raw path:/root/surmount-path-flake#deploy.nodes.mail-vps.profiles.system.path")
    if [ "$evaluated" != "$activatable" ]; then
      echo "deploy: evaluated profile path does not equal activatable" >&2
      exit 1
    fi
    # Stage the same path: flake on horizon: the vendor checkout's commit from this repo's
    # git objects, staged by that commit's deploy-rs-stage-path-flake.sh, with host-local
    # from ${host_local_src}. deploy-rs evaluates this flake, never /root/surmount-path-flake.
    vendor_rev=$(rbash "set -euo pipefail; export PATH=/run/current-system/sw/bin:\$PATH; cd /mnt/hdd/projects/server; if [ -n \"\$(git status --porcelain --untracked-files=no)\" ]; then echo 'deploy: vendor checkout has tracked changes' >&2; exit 1; fi; git rev-parse HEAD")
    repo_dir={{ quote(justfile_directory()) }}
    if ! git -C "$repo_dir" cat-file -e "${vendor_rev}^{commit}"; then
      echo "deploy: vendor checkout commit is not in the horizon repo" >&2
      exit 1
    fi
    horizon_src=$(mktemp -d)
    horizon_stage=$(mktemp -d)
    trap 'rm -rf "$horizon_src" "$horizon_stage"' EXIT
    git -C "$repo_dir" archive --format=tar "$vendor_rev" | tar -x -C "$horizon_src"
    bash "$horizon_src/nix/deploy-rs-stage-path-flake.sh" "$horizon_src" "$horizon_stage" "$host_local_src" "$horizon_src/nix/path-flake-rsync-excludes.txt"
    horizon_evaluated=$(nix --extra-experimental-features 'nix-command flakes' eval --builders '' --raw "path:${horizon_stage}#deploy.nodes.mail-vps.profiles.system.path")
    if [ "$horizon_evaluated" != "$activatable" ]; then
      echo "deploy: horizon-staged evaluated profile path does not equal activatable" >&2
      exit 1
    fi
    deploy_bin=$(nix build --builders '' --no-link --print-out-paths "path:${horizon_stage}#packages.${nix_system}.deploy-rs")
    if [ -n "$extra_rs" ]; then
      NIX_CONFIG="builders =" "$deploy_bin/bin/deploy" --skip-checks --remote-build --ssh-opts "-o IdentityFile=${ssh_key} -o BatchMode=yes -o IdentitiesOnly=yes" "path:${horizon_stage}#mail-vps" "$extra_rs" $extra_args
    else
      NIX_CONFIG="builders =" "$deploy_bin/bin/deploy" --skip-checks --remote-build --ssh-opts "-o IdentityFile=${ssh_key} -o BatchMode=yes -o IdentitiesOnly=yes" "path:${horizon_stage}#mail-vps" $extra_args
    fi

deploy *args:
    @just _deploy-pipeline "" "$@"

deploy-dry-run *args:
    @just _deploy-pipeline "--dry-run" "$@"

# Live-disk vs live-DB copy rehearsal. Thin SSH, outside the vendor bind.
# Vendor path-info -r, bulk live path-info --stdin, live test -e.
# Exit 1 if a path is live-DB-valid and missing on live disk.
deploy-copy-rehearsal toplevel:
    ssh -o IdentityFile={{ quote(env("SURMOUNT_SSH_KEY", home_directory() / ".ssh/id_ed25519")) }} -o BatchMode=yes -o IdentitiesOnly=yes root@surmount-1 -- {{ quote("bash -lc " + quote("set -euo pipefail; export PATH=/run/current-system/sw/bin:$PATH; unset NIX_STORE; toplevel=" + quote(toplevel) + "; case \"$toplevel\" in /nix/store/*) ;; *) echo deploy-copy-rehearsal: toplevel must be a /nix/store path >&2; exit 1 ;; esac; vendor_list=$(ionice -c 3 nice -n 19 nix --store /mnt/hdd/projects/server/vendor/nix-store --extra-experimental-features \"nix-command\" path-info -r \"$toplevel\") || exit 1; if [ -z \"$vendor_list\" ]; then echo deploy-copy-rehearsal: vendor path-info -r returned no paths >&2; exit 1; fi; live_json=$(printf '%s\\n' \"$vendor_list\" | ionice -c 3 nice -n 19 nix --extra-experimental-features \"nix-command\" path-info --stdin --json | tr -d '\\n') || true; if [ -z \"$live_json\" ]; then echo deploy-copy-rehearsal: live path-info --stdin returned no JSON >&2; exit 1; fi; already=0; would=0; bad=0; while IFS= read -r p; do [ -n \"$p\" ] || continue; if test -e \"$p\"; then already=$((already + 1)); else would=$((would + 1)); if printf '%s' \"$live_json\" | grep -F -q \"\\\"$p\\\":{\" || printf '%s' \"$live_json\" | grep -F -q \"\\\"$p\\\": {\"; then bad=$((bad + 1)); fi; fi; done < <(printf '%s\\n' \"$vendor_list\"); printf 'already-present: %s\\nwould-copy: %s\\n' \"$already\" \"$would\"; if [ \"$bad\" -gt 0 ]; then echo \"deploy-copy-rehearsal: $bad path(s) live-DB-valid and missing on live disk\" >&2; exit 1; fi")) }}

deploy-host *args:
    nix run .#deploy-host -- "$@"

btop *args:
    nix run .#btop -- "$@"

host-inxi *args:
    nix run .#host-inxi -- "$@"

et *args:
    nix run .#et -- "$@"

grok-oss *args:
    nix run .#grok-oss -- "$@"

grok-oss-running *args:
    nix run .#grok-oss-running -- "$@"

host-logs *args:
    nix run .#host-logs -- "$@"

host-status *args:
    nix run .#host-status -- "$@"

scram *args:
    nix run .#scram -- "$@"

test-logging-eval:
    nix run .#test-logging-eval -- "$@"

test-sshd-hostkeys-eval:
    nix run .#test-sshd-hostkeys-eval -- "$@"

test-eternal-terminal-eval:
    nix run .#test-eternal-terminal-eval -- "$@"

test-inxi-eval:
    nix run .#test-inxi-eval -- "$@"

test-btop-eval:
    nix run .#test-btop-eval -- "$@"

test-perf-tools-eval:
    nix run .#test-perf-tools-eval -- "$@"

test-remote-builder-eval:
    nix run .#test-remote-builder-eval -- "$@"

check-private-data *args:
    nix run .#check-private-data -- "$@"

alias private-data := check-private-data

check-leftover-agent-homes *args:
    nix run .#check-leftover-agent-homes -- "$@"

check-tls-hybrid:
    nix run .#check-tls-hybrid -- "$@"

secrets-prompt *args:
    nix run .#secrets-prompt -- "$@"

rekey *args:
    nix run .#rekey -- "$@"

diskstation-afp-mount *args:
    nix run .#diskstation-afp-mount -- "$@"

diskstation-discover *args:
    nix run .#diskstation-discover -- "$@"

sync-static-sites-from-ds3018xs *args:
    nix run .#sync-static-sites-from-ds3018xs -- "$@"

mailplus-copy-uid *args:
    nix run .#mailplus-copy-uid -- "$@"

add-stalwart-token *args:
    nix run .#add-stalwart-token -- "$@"

bootstrap-stalwart-token *args:
    nix run .#bootstrap-stalwart-token -- "$@"

stalwart-recovery-unlock *args:
    nix run .#stalwart-recovery-unlock -- "$@"

fix-public-dashboard *args:
    nix run .#fix-public-dashboard -- "$@"

secrets-install-host *args:
    nix run .#secrets-install-host -- "$@"

secrets-export-bw-to-staging *args:
    nix run .#secrets-export-bw-to-staging -- "$@"

host-cutover *args:
    nix run .#host-cutover -- "$@"

cutover-step step *args:
    nix run .#cutover-step -- "$@"

render-host-profile-acme *args:
    nix run .#render-host-profile-acme -- "$@"

domain-audit *args:
    nix run .#domain-audit -- "$@"

dns-zone-namecheap *args:
    nix run .#dns-zone-namecheap -- "$@"

rdns-shc *args:
    nix run .#rdns-shc -- "$@"

free-stalwart-public-443 *args:
    nix run .#free-stalwart-public-443 -- "$@"

register-dkim *args:
    nix run .#register-dkim -- "$@"

point-stalwart-mail-tls *args:
    nix run .#point-stalwart-mail-tls -- "$@"

laptop-renew-cert *args:
    nix run .#laptop-renew-cert -- "$@"

check-heavy:
    nix run .#check-heavy -- "$@"

vendor:
    nix run .#vendor -- "$@"

update-flakes:
    nix run .#update-flakes -- "$@"

update-software:
    nix run .#update-software -- "$@"
