# Surmount Server developer tasks.
# A recipe body is one `nix run .#<name> -- "$@"` line, or a dependency
# list with no shell. just deploy and just deploy-dry-run are thin SSH
# to the vendor checkout on surmount-1. Inner command is vendor
# --store run .#deploy-rs-switch. They must not be a laptop Nix client.
# Most other flake apps exec surmount-deploy-host with that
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

# Operator switch. Thin SSH to vendor checkout. Inner vendor
# --store run .#deploy-rs-switch is real activate. Agents must not run this.
# One quoted remote bash -lc script. Do not pass a dummy argv0 after that
# script. Live root on generation ida79kq8 is bash; local sh strips quotes
# and ssh joins argv with spaces, so a dummy $0 after bash -lc SCRIPT
# reached deploy-rs argv. Forward *args with quote(args). Quiet so just
# does not echo SURMOUNT_BUILDER_SECRET_KEY_FILE. Default that path string
# inside remote bash -lc. Freeze live ssh with readlink -f and copy that
# closure into vendor store before vendor --store bind. Fail closed
# if the key path is unset or unreadable, before any copy.
deploy *args:
    @ssh -o IdentityFile={{ quote(env("SURMOUNT_SSH_KEY", home_directory() / ".ssh/id_ed25519")) }} -o BatchMode=yes -o IdentitiesOnly=yes root@surmount-1 -- {{ quote("bash -lc " + quote(if args == "" { "export SURMOUNT_BUILDER_SECRET_KEY_FILE=${SURMOUNT_BUILDER_SECRET_KEY_FILE:-/root/keys/surmount-builder-1.sec}; test -r \"$SURMOUNT_BUILDER_SECRET_KEY_FILE\" || exit 1; export PATH=/run/current-system/sw/bin:$PATH; cd /mnt/hdd/projects/server || exit 1; unset NIX_STORE; export MAKEFLAGS=-j32 NIX_BUILD_CORES=32 CARGO_BUILD_JOBS=32; export SURMOUNT_FROZEN_SSH=\"$(readlink -f /run/current-system/sw/bin/ssh)\"; test -n \"$SURMOUNT_FROZEN_SSH\" || exit 127; nix --extra-experimental-features \"nix-command flakes\" --option max-jobs 32 --option cores 32 copy --to /mnt/hdd/projects/server/vendor/nix-store \"$SURMOUNT_FROZEN_SSH\" || exit 1; exec ionice -c 3 nice -n 19 nix --store /mnt/hdd/projects/server/vendor/nix-store --extra-experimental-features \"nix-command flakes\" --option max-jobs 32 --option cores 32 run .#deploy-rs-switch --" } else { "export SURMOUNT_BUILDER_SECRET_KEY_FILE=${SURMOUNT_BUILDER_SECRET_KEY_FILE:-/root/keys/surmount-builder-1.sec}; test -r \"$SURMOUNT_BUILDER_SECRET_KEY_FILE\" || exit 1; export PATH=/run/current-system/sw/bin:$PATH; cd /mnt/hdd/projects/server || exit 1; unset NIX_STORE; export MAKEFLAGS=-j32 NIX_BUILD_CORES=32 CARGO_BUILD_JOBS=32; export SURMOUNT_FROZEN_SSH=\"$(readlink -f /run/current-system/sw/bin/ssh)\"; test -n \"$SURMOUNT_FROZEN_SSH\" || exit 127; nix --extra-experimental-features \"nix-command flakes\" --option max-jobs 32 --option cores 32 copy --to /mnt/hdd/projects/server/vendor/nix-store \"$SURMOUNT_FROZEN_SSH\" || exit 1; exec ionice -c 3 nice -n 19 nix --store /mnt/hdd/projects/server/vendor/nix-store --extra-experimental-features \"nix-command flakes\" --option max-jobs 32 --option cores 32 run .#deploy-rs-switch -- " + quote(args) })) }}

# Same vendor client as just deploy. Difference is --dry-run, which
# deploy-app.nix maps onto --dry-activate. Agents run this. --dry-run sits
# immediately after run .#deploy-rs-switch --. No dummy argv0 token.
deploy-dry-run *args:
    ssh -o IdentityFile={{ quote(env("SURMOUNT_SSH_KEY", home_directory() / ".ssh/id_ed25519")) }} -o BatchMode=yes -o IdentitiesOnly=yes root@surmount-1 -- {{ quote("bash -lc " + quote(if args == "" { "export PATH=/run/current-system/sw/bin:$PATH; cd /mnt/hdd/projects/server || exit 1; unset NIX_STORE; export MAKEFLAGS=-j32 NIX_BUILD_CORES=32 CARGO_BUILD_JOBS=32; exec ionice -c 3 nice -n 19 nix --store /mnt/hdd/projects/server/vendor/nix-store --extra-experimental-features \"nix-command flakes\" --option max-jobs 32 --option cores 32 run .#deploy-rs-switch -- --dry-run" } else { "export PATH=/run/current-system/sw/bin:$PATH; cd /mnt/hdd/projects/server || exit 1; unset NIX_STORE; export MAKEFLAGS=-j32 NIX_BUILD_CORES=32 CARGO_BUILD_JOBS=32; exec ionice -c 3 nice -n 19 nix --store /mnt/hdd/projects/server/vendor/nix-store --extra-experimental-features \"nix-command flakes\" --option max-jobs 32 --option cores 32 run .#deploy-rs-switch -- --dry-run " + quote(args) })) }}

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
