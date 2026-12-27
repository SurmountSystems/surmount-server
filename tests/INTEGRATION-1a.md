# L2-REG dest-eval: arti-isolated

Standalone dest-eval for `tests/arti-isolated.nix`. L2-REG enrolls this
file as `checks.x86_64-linux.arti-isolated`. Do not wait on `flake.nix`
or `tests/module-eval.nix` in this track. Those files are not in the
L2-1A write set. This note does not edit `flake.nix`.

## Named tokens

1. `arti_each_service_has_distinct_daemon_user_and_paths`
2. `arti_catalog_exposes_only_declared_ports`
3. `arti_private_services_require_restricted_discovery`
4. `arti_package_enables_restricted_discovery`
5. `arti_module_contains_no_shell_helpers`
6. `arti_launch_never_regenerates_missing_identity`

Product under test: `modules/arti-hidden-service.nix`,
`modules/arti-service-catalog.nix`, `modules/lib/arti-hardening.nix`,
`nix/packages/arti-onion-service.nix`,
`nix/patches/arti-require-existing-identity.patch`,
`crates/surmount-host-logs/src/args.rs`, and
`crates/surmount-e2e/src/bin/surmount_e2e_host.rs`.

Spec unit names are `surmount-arti-<name>.service` (catalog names
mail-smtp, mail-client, mail-jmap, heartwood-peer, heartwood-http,
git-bolt, splora-mainnet, splora-testnet3, splora-testnet4,
splora-mutinynet, splora-liquid, management-admin, replication, probes,
directory). Linux user is `arti-<name>`. The shared
`surmount-arti-hidden-service` unit is not the isolated daemon.

## Dest host and copy

Host: surmount-2.
Copy: `/home/nixbuilder/surmount-server-dest-parallel/1a/`
Never `/dev/shm`. Never `/home/nixbuilder/surmount-server`.
`CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/1a`. Never `/dev/shm`.

SSH:

```
ssh -o BatchMode=yes -o IdentitiesOnly=yes -i /home/hunter/.ssh/surmount-nixbuilder nixbuilder@surmount-2
```

Rsync horizon tree to that dest path. Exclude `target/`, `vendor/`, `result`.
No `--delete` of the dest-parallel root.

On dest copy only, `git add -N tests/arti-isolated.nix` so `git+file:`
getFlake can see the dest-eval if it is still untracked there.

## Dest command (file lock)

File lock: exclusive lock on `/tmp/grok-oss-builder.lock` around dest-eval.
Dest client flags only. `nice -n 19`. Horizon never runs cargo or rustc.

```
cd /home/nixbuilder/surmount-server-dest-parallel/1a
CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/1a flock /tmp/grok-oss-builder.lock \
  nice -n 19 nix --option builders '' --option max-jobs 0 --option cores 0 \
  eval --impure --raw --file tests/arti-isolated.nix
```

Do not eval `tests/dest-eval-contracts.nix` from this track unless L2-REG
is enrolling that load. Do not run `just deploy`.

## Green stdout

Six lines, exit 0:

```
arti_each_service_has_distinct_daemon_user_and_paths
arti_catalog_exposes_only_declared_ports
arti_private_services_require_restricted_discovery
arti_package_enables_restricted_discovery
arti_module_contains_no_shell_helpers
arti_launch_never_regenerates_missing_identity
```

## Red

A named `throw` whose message starts with one of the six tokens. Missing
file, compiler error, or unavailable remote builder is not a valid red.

## L2-REG enrollment

Add `checks.x86_64-linux.arti-isolated` in `flake.nix`. Do not optional-swallow.
Call shape:

```
arti-isolated =
  let
    r = import ./tests/arti-isolated.nix { inherit pkgs lib; };
  in
  pkgs.writeText "arti-isolated" (lib.concatStringsSep "\n" r.ok);
```

Inherit that attr next to `arti-module-contract`. Put it on the `ci`
constituent list next to `arti-module-contract` so CI instantiates it.
The six names above are the dest dest-eval tokens.

Add `tests/arti-isolated.nix` as a required `toToken` load in
`tests/dest-eval-contracts.nix` when L2-REG owns that file. Do not
optionalToken-swallow. This note does not edit `flake.nix` or
`tests/dest-eval-contracts.nix`.
