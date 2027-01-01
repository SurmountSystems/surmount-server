# T8 bus-relay PostgreSQL 18 and per-host Ed25519

This file is the T8 registration source for L2-REG. T8 does not edit
workspace `Cargo.toml`, `Cargo.lock`, `flake.nix`,
`modules/default.nix`, or `tests/dest-eval-contracts.nix`.
`modules/bus-relay.nix` already declares PostgreSQL identifiers and
per-host Ed25519; T13 enrolls crate lock updates for `postgres` 0.19
(`default-features = false`; that crate has no `runtime` feature) and
`ed25519-dalek` 2.

T8 this-repo files (this land):

1. `crates/surmount-bus-relay/src/pg.rs`
2. `crates/surmount-bus-relay/src/ed25519.rs`
3. `crates/surmount-bus-relay/src/store.rs` (filesystem import source only)
4. `crates/surmount-bus-relay/src/config.rs` (Nix JSON `datastore` / `postgres` / `ed25519_credential`)
5. `crates/surmount-bus-relay/src/relay.rs` (`serve` live store is PostgreSQL)
6. `crates/surmount-bus-relay/src/bin/surmount-bus-relay.rs` (`serve`, `init-ed25519`)
7. `crates/surmount-bus-relay/tests/bus_pg.rs`
8. `crates/surmount-bus-relay/tests/serve_nix_pg.rs`
9. `crates/surmount-bus-relay/INTEGRATION.md` (this file)

HMAC CLI and `tests/dynamic_routes.rs` are a different T8 slice. This
land does not edit `route_cli.rs`, `signature.rs`, or
`tests/dynamic_routes.rs`.

## Live store

`serve --config` durable state is PostgreSQL 18 schema `bus`. The Nix
unit JSON sets `datastore = "postgresql"` plus `postgres` connection
fields. The daemon opens `PgStore`. It does not write
`{queue,seen,dead}` as the live store.

Tables:

- `bus.seen`
- `bus.events`
- `bus.dead`
- `bus.dynamic_routes`

Admission writes seen and event in one transaction with
`synchronous_commit = on`. Workers claim with `FOR UPDATE SKIP LOCKED`
and a 60-second lease. Dedupe is seven days from first receipt. Retry
is 24 hours, then dead. Filesystem `{queue,seen,dead}` remains tests
and import only. Dynamic route secrets under `routes/secrets/` stay
on disk and are never imported. Secrets never appear in argv or
`dynamic-routes.json`.

## Signing

Each host generates Ed25519 at
`/var/lib/surmount/secrets/surmount-bus-relay.ed25519` with
`surmount-bus-relay init-ed25519 --path` (mode 0400, host gate
root:root). Private keys never move. Receivers register public keys
only. `serve` loads LoadCredential `ed25519-key` and sends
`X-Surmount-Signature-Ed25519`, `X-Surmount-Key-Id`, and
`X-Surmount-Timestamp` on each POST, plus HMAC-SHA256 in
`X-Grok-Oss-Signature` for unupgraded receivers. HMAC is produced
from this host's locally generated HMAC key. Do not copy that HMAC
secret to the other host.

## Named dest tests (do not rename)

Library PostgreSQL (`--test bus_pg`):

- `bus_admit_is_transactional`
- `bus_dedupe_seven_days`
- `bus_retry_twenty_four_hours`
- `bus_two_workers_claim_once`
- `bus_per_host_signature`
- `bus_import_all_directories`

Daemon wire (`--test serve_nix_pg`):

- `init_ed25519_cli_is_documented`
- `init_ed25519_writes_mode_0400`
- `serve_nix_json_uses_pgstore_and_ed25519_headers`

Real PostgreSQL 18 `initdb` and `postgres` on PATH. Horizon never
runs cargo.

## Dest paths and file lock

Dest worktree: `/home/nixbuilder/surmount-server-dest-parallel/t8/`
Dest cargo target: `CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t8`
Never `/dev/shm`. Horizon never runs cargo. Dest cargo uses the dest
file lock `/tmp/grok-oss-builder.lock`. Always say file lock. Do not
start a second dest cargo on this tree without that file lock. Agents
must not run `just deploy`. Live hosts stay untouched. Host private
keys never move.

```
ssh -o BatchMode=yes -o IdentitiesOnly=yes -i /home/hunter/.ssh/surmount-nixbuilder nixbuilder@surmount-2
cd /home/nixbuilder/surmount-server-dest-parallel/t8
CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t8 cargo test -p surmount-bus-relay --test serve_nix_pg -- --exact --test-threads=1 \
  init_ed25519_cli_is_documented \
  init_ed25519_writes_mode_0400 \
  serve_nix_json_uses_pgstore_and_ed25519_headers
```

Library PostgreSQL dest cargo (already green; do not redo unless those
files change):

```
CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t8 cargo test -p surmount-bus-relay --test bus_pg -- --exact --test-threads=1 \
  bus_admit_is_transactional \
  bus_dedupe_seven_days \
  bus_retry_twenty_four_hours \
  bus_two_workers_claim_once \
  bus_per_host_signature \
  bus_import_all_directories
```

Rust 1.101.0. `CARGO_BUILD_JOBS` is 40 (half of dest `nproc` 80).
`nice -n 19`. Idle ionice.

## L2-REG leftover

T8 must not edit these files. T13 adds:

1. Workspace `Cargo.lock` entries for `postgres` 0.19 (`default-features
   = false`; dest cargo refused feature `runtime` because that crate
   does not have it) and `ed25519-dalek` 2 (`std`, `alloc`, `zeroize`).
2. Keep `modules/bus-relay.nix` `datastore = "postgresql"` and
   `ed25519KeyFile` as already landed.
3. Do not copy `/var/lib/surmount/secrets/surmount-bus-relay.ed25519`
   or HMAC key files between hosts.
