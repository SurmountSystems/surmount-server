# T2 PostgreSQL HA registration (this crate)

This crate is T2 PostgreSQL 18 HA failover and fencing. L2-REG enrolls
it. T2 does not edit workspace `Cargo.toml`, `Cargo.lock`, `flake.nix`,
`modules/default.nix`, or `tests/dest-eval-contracts.nix`.

T2 this-repo files (this land):

1. `crates/surmount-pg-ha/**` (this crate)
2. `nix/packages/surmount-pg-ha.nix`
3. `docs/PG-HA.md`
4. `crates/surmount-pg-ha/INTEGRATION.md` (this file)

Already on disk from T2 Nix (this land does not re-edit them unless a
named dest miss requires a crate change):

1. `modules/pg-ha.nix`
2. `modules/interlink.nix`
3. `modules/host-keys.nix`
4. `tests/pg-ha-vm.nix`

`crates/surmount-store` and `crates/surmount-host-keys` are sibling T2
crates. This land does not enroll them.

There is no Patroni. There is no Python at runtime. Dest tests use real
PostgreSQL 18. Horizon never cargo. Agents must not run `just deploy`.
Host private keys never move.

## Module consumes the package

`surmount.pgHa.controllerPackage` defaults to an unwired stand-in until
L2-REG enrolls `pkgs.surmount-pg-ha` from
`nix/packages/surmount-pg-ha.nix`. The unit ExecStart is
`${controllerPackage}/bin/surmount-pg-ha run --config /etc/surmount/pg-ha.json`.
PostgreSQL 18 is `surmount.pgHa.package` (`pkgs.postgresql_18`). The
PostgreSQL unit `BindsTo=` and `PartOf=` `surmount-pg-ha.service`.

`surmount.interlink.package` is the same crate, bin
`surmount-interlink`. Listen 7443. Mutual TLS 1.3. Prefer
X25519MLKEM768. Declared streams only.

Default off. Independent of `surmount.enable`.

## Named tests (do not rename)

- `pg_sync_commit_survives_primary_loss` (spec 4.6)
- `pg_partition_never_two_primaries`
- `pg_stale_epoch_write_rejected`
- `pg_controller_hang_fences_postgres`
- `pg_returning_primary_rejoins`
- `pg_switchover_lossless`
- `pg_no_python_in_closure`

Eval-only file: `tests/pg-ha-vm.nix`. Dest cargo named tests are this
crate against real PostgreSQL 18. `host_keys_idempotent_and_local` is
the host-keys crate, not this dest cargo.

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
cd /home/nixbuilder/surmount-server-dest-parallel/t2/crates/surmount-pg-ha
CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t2 cargo test -p surmount-pg-ha
```

Rust 1.101.0. If PATH rustc is 1.100.1, use a Nix store rustc 1.101.0.
`CARGO_BUILD_JOBS` is 40 (half of dest `nproc` 80). `nice -n 19`. Idle
ionice. Real PostgreSQL 18 `initdb` and `postgres` on PATH, or
`POSTGRES_BINDIR` / `/tmp/surmount-2-gc-roots/postgresql-18/bin`.

After L2-REG enrollment, dest cargo is `cargo test -p surmount-pg-ha`
from the dest tree root with the same `CARGO_TARGET_DIR` and the same
dest file lock.

Named dest-eval (dest client 0):

```
nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --impure --expr '
  let
    flake = builtins.getFlake "git+file:///home/nixbuilder/surmount-server-dest-parallel";
    pkgs = flake.inputs.nixpkgs.legacyPackages.x86_64-linux;
    inherit (flake.inputs.nixpkgs) lib;
  in builtins.concatStringsSep "\n"
    ((import /home/nixbuilder/surmount-server-dest-parallel/t2/tests/pg-ha-vm.nix)
      { inherit pkgs lib; }).ok
'
```

## L2-REG leftover (exact imports)

T2 must not edit these files. T13 / L2-REG adds:

1. In workspace `Cargo.toml`: member `crates/surmount-pg-ha`
2. In `flake.nix` / overlay: `pkgs.surmount-pg-ha` from
   `nix/packages/surmount-pg-ha.nix` (wrapRustcWith 1.101.0)
3. In `modules/pg-ha.nix` and `modules/interlink.nix`: default package
   `pkgs.surmount-pg-ha` (already documented as L2-REG)
4. In `tests/dest-eval-contracts.nix`: import `tests/pg-ha-vm.nix` and
   require named tokens `pg_sync_commit_survives_primary_loss`,
   `pg_no_python_in_closure`
