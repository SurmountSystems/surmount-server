# Surmount Server developer tasks.
# A recipe body is one `nix run .#<name> -- "$@"` line, or a dependency
# list with no shell. just deploy, just deploy-dry-run and
# just deploy-copy-rehearsal are `nix run --builders '' .#<name>` onto
# surmount-deploy-host (crates/surmount-deploy-host/src/deploy_pipeline.rs).
# deploy and deploy-dry-run run the same pipeline: sync horizon HEAD into
# the vendor checkout as nixbuilder (fail closed on dirty trees, detached
# HEAD or non-fast-forward), build the activatable profile in the vendor
# store on surmount-1, rehearse the live copy and check /nix headroom,
# sign on horizon via ssh-ng remote-store (secret key never on
# surmount-1), import --to daemon with signature checks on, preflight, then
# realize deploy-rs on horizon with --builders '' from the staged path
# flake and run it with --skip-checks --remote-build. They differ only in
# deploy-rs --dry-activate. Occupancy serialized: do not overlap vendor
# --store clients. Never a path flake of the vendor checkout. Most other
# flake apps exec surmount-deploy-host with that recipe name (argv0).
# Agents run just deploy-dry-run. They must not run just deploy.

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

dest-eval-contracts *args:
    nix run .#dest-eval-contracts -- "$@"

dest-nix-hdd-cutover *args:
    nix run .#dest-nix-hdd-cutover -- "$@"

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


# Positional `surmount-2` (`just deploy-dry-run surmount-2`, `just deploy
# surmount-2`) builds surmount-2 on surmount-2 itself from a git archive of
# HEAD plus host-local-surmount-2 and keeps GC roots on surmount-2 and horizon.
# deploy and deploy-dry-run run the same Rust pipeline
# (crates/surmount-deploy-host/src/deploy_pipeline.rs) and differ only in
# deploy-rs --dry-activate. --builders '' keeps the surmount-deploy-host
# build on horizon. Default host surmount-1; pass --host HOST.
# Do not pass a dummy argv0.
deploy *args:
    nix run --builders '' .#deploy -- "$@"

deploy-dry-run *args:
    nix run --builders '' .#deploy-dry-run -- "$@"

# Read-only live-disk vs live-DB copy rehearsal:
# [--host HOST] [--vendor-store DIR] TOPLEVEL
deploy-copy-rehearsal *args:
    nix run --builders '' .#deploy-copy-rehearsal -- "$@"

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
    nix run --builders '' .#check-private-data -- "$@"

setup-git-hook *args:
    nix run --builders '' .#setup-git-hook -- "$@"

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
