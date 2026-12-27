# T2 shared store (this crate)

This crate is T2 / Arti L2-2D PostgreSQL 18 HaStore, Tokio pool, and
migration runner. Do not create `crates/surmount-ha-store`. Do not edit
`crates/surmount-host-identity`. L2-REG enrolls this crate. T2 does not
edit workspace `Cargo.toml`, `Cargo.lock`, `flake.nix`,
`modules/default.nix`, or `tests/dest-eval-contracts.nix`.

T2 this-crate files:

1. `crates/surmount-store/**` (this crate)
2. `crates/surmount-store/INTEGRATION.md` (this file)

`StoreConfig.port` is the dest unix-socket port. The frozen Arti listing
omits it; tokio-postgres still needs a port when `socket_or_host` is a
directory.

There is no Patroni. There is no Python at runtime. Dest tests use real
PostgreSQL 18. Horizon never cargo. Agents must not run `just deploy`.
Host private keys never move.

## Named tests (do not rename)

Heartwood T2 spec 4.6:

1. `pg_sync_commit_survives_primary_loss`
2. `pg_partition_never_two_primaries`
3. `pg_stale_epoch_write_rejected`
4. `pg_controller_hang_fences_postgres`
5. `pg_returning_primary_rejoins`
6. `pg_switchover_lossless`
7. `pg_no_python_in_closure`

`host_keys_idempotent_and_local` is the host-keys crate, not this dest
cargo.

Arti L2-2D:

1. `ha_db_ack_requires_synchronous_replica`
2. `ha_db_migration_verifies_counts_and_digests`
3. `ha_db_replication_excludes_private_keys`
4. `ha_db_fencing_prevents_two_writers`

## Dest paths and file lock

Dest worktree: `/home/nixbuilder/surmount-server-dest-parallel/t2/`
Dest cargo target: `CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t2`
Never `/dev/shm`. Horizon never runs cargo. Dest cargo uses the dest
file lock `/tmp/grok-oss-builder.lock`. Always say file lock. Do not
start a second dest cargo on this tree without that file lock. Agents
must not run `just deploy`. Live hosts stay untouched. Host private
keys never move.

Isolated dest cargo until enrollment:

```
ssh -o BatchMode=yes -o IdentitiesOnly=yes -i /home/hunter/.ssh/surmount-nixbuilder nixbuilder@surmount-2
cd /home/nixbuilder/surmount-server-dest-parallel/t2/crates/surmount-store
CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t2 cargo test -p surmount-store
```

Rust 1.101.0. If PATH rustc is 1.100.1, use a Nix store rustc 1.101.0.
`CARGO_BUILD_JOBS` is 40 (half of dest `nproc` 80). `nice -n 19`. Idle
ionice. Real PostgreSQL 18 `initdb` and `postgres` on PATH, or
`POSTGRES_BINDIR` / `/tmp/surmount-2-gc-roots/postgresql-18/bin`.

After L2-REG enrollment, dest cargo is `cargo test -p surmount-store`
from the dest tree root with the same `CARGO_TARGET_DIR` and the same
dest file lock.

## L2-REG leftover (exact imports)

T2 must not edit these files. T13 / L2-REG adds:

1. In workspace `Cargo.toml`: member `crates/surmount-store`
2. In `flake.nix` / overlay: `pkgs.surmount-store` from a wrapRustcWith
   1.101.0 package file when that file exists
3. Optional dest-eval import of store tokens
