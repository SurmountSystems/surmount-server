# Surmount Server developer tasks.
# A recipe body is one `nix run .#<name> -- "$@"` line, or a dependency
# list with no shell. just deploy and just deploy-dry-run are thin SSH
# to the extra-disk checkout on surmount-1. Inner command is extra-disk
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

# Operator switch. Thin SSH to extra-disk checkout. Inner extra-disk
# --store run .#deploy-rs-switch is real activate. Agents must not run this.
# One quoted remote bash -lc script. Do not pass a dummy argv0 after that
# script. Live root on generation ida79kq8 is bash; local sh strips quotes
# and ssh joins argv with spaces, so a dummy $0 after bash -lc SCRIPT
# reached deploy-rs argv. Forward *args with quote(args). Quiet so just
# does not echo SURMOUNT_BUILDER_SECRET_KEY_FILE. Default that path string
# inside remote bash -lc. Freeze live ssh with readlink -f and copy that
# closure into extra-disk store before extra-disk --store bind. Fail closed
# if the key path is unset or unreadable, before any copy.
deploy *args:
    @ssh -o IdentityFile=/home/hunter/.ssh/id_ed25519 -o BatchMode=yes -o IdentitiesOnly=yes root@surmount-1 -- {{ quote("bash -lc " + quote(if args == "" { "export SURMOUNT_BUILDER_SECRET_KEY_FILE=${SURMOUNT_BUILDER_SECRET_KEY_FILE:-/root/keys/surmount-builder-1.sec}; test -r \"$SURMOUNT_BUILDER_SECRET_KEY_FILE\" || exit 1; export PATH=/run/current-system/sw/bin:$PATH; cd /mnt/hdd/projects/server || exit 1; unset NIX_STORE; export MAKEFLAGS=-j32 NIX_BUILD_CORES=32 CARGO_BUILD_JOBS=32; export SURMOUNT_FROZEN_SSH=\"$(readlink -f /run/current-system/sw/bin/ssh)\"; test -n \"$SURMOUNT_FROZEN_SSH\" || exit 127; nix --store /mnt/hdd/projects/server/vendor/nix-store --extra-experimental-features \"nix-command flakes\" --option max-jobs 32 --option cores 32 copy \"$SURMOUNT_FROZEN_SSH\" || exit 1; exec ionice -c 3 nice -n 19 nix --store /mnt/hdd/projects/server/vendor/nix-store --extra-experimental-features \"nix-command flakes\" --option max-jobs 32 --option cores 32 run .#deploy-rs-switch --" } else { "export SURMOUNT_BUILDER_SECRET_KEY_FILE=${SURMOUNT_BUILDER_SECRET_KEY_FILE:-/root/keys/surmount-builder-1.sec}; test -r \"$SURMOUNT_BUILDER_SECRET_KEY_FILE\" || exit 1; export PATH=/run/current-system/sw/bin:$PATH; cd /mnt/hdd/projects/server || exit 1; unset NIX_STORE; export MAKEFLAGS=-j32 NIX_BUILD_CORES=32 CARGO_BUILD_JOBS=32; export SURMOUNT_FROZEN_SSH=\"$(readlink -f /run/current-system/sw/bin/ssh)\"; test -n \"$SURMOUNT_FROZEN_SSH\" || exit 127; nix --store /mnt/hdd/projects/server/vendor/nix-store --extra-experimental-features \"nix-command flakes\" --option max-jobs 32 --option cores 32 copy \"$SURMOUNT_FROZEN_SSH\" || exit 1; exec ionice -c 3 nice -n 19 nix --store /mnt/hdd/projects/server/vendor/nix-store --extra-experimental-features \"nix-command flakes\" --option max-jobs 32 --option cores 32 run .#deploy-rs-switch -- " + quote(args) })) }}

# Same extra-disk client as just deploy. Difference is --dry-run, which
# deploy-app.nix maps onto --dry-activate. Agents run this. --dry-run sits
# immediately after run .#deploy-rs-switch --. No dummy argv0 token.
deploy-dry-run *args:
    ssh -o IdentityFile=/home/hunter/.ssh/id_ed25519 -o BatchMode=yes -o IdentitiesOnly=yes root@surmount-1 -- {{ quote("bash -lc " + quote(if args == "" { "export PATH=/run/current-system/sw/bin:$PATH; cd /mnt/hdd/projects/server || exit 1; unset NIX_STORE; export MAKEFLAGS=-j32 NIX_BUILD_CORES=32 CARGO_BUILD_JOBS=32; exec ionice -c 3 nice -n 19 nix --store /mnt/hdd/projects/server/vendor/nix-store --extra-experimental-features \"nix-command flakes\" --option max-jobs 32 --option cores 32 run .#deploy-rs-switch -- --dry-run" } else { "export PATH=/run/current-system/sw/bin:$PATH; cd /mnt/hdd/projects/server || exit 1; unset NIX_STORE; export MAKEFLAGS=-j32 NIX_BUILD_CORES=32 CARGO_BUILD_JOBS=32; exec ionice -c 3 nice -n 19 nix --store /mnt/hdd/projects/server/vendor/nix-store --extra-experimental-features \"nix-command flakes\" --option max-jobs 32 --option cores 32 run .#deploy-rs-switch -- --dry-run " + quote(args) })) }}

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
