# surmount-vaultwarden-migrate — L2-REG notes

Isolated crate for Heartwood 7.6 / T10: typed SQLite-to-PostgreSQL copy
and per-host Vaultwarden token keys. Dest is surmount-2. Horizon never
runs cargo, rustc, clippy, or heavy Nix. Live hosts are untouched.

## Dest cargo (this crate)

Dest copy is the crate root, not a full repo tree:

`/home/nixbuilder/surmount-server-dest-parallel/t10/`

Official-dist rustc 1.101.0 and cargo 1.101.0. PostgreSQL 18.7 `initdb`
and `postgres` must be on PATH. `CARGO_TARGET_DIR` is
`/home/nixbuilder/cargo-target/t10` on SSD. Never `/dev/shm`. Dest file
lock is `/tmp/grok-oss-builder.lock` (libc `flock(2)` wait, not fail).

```sh
ssh -o BatchMode=yes -o IdentitiesOnly=yes \
  -i /home/hunter/.ssh/surmount-nixbuilder nixbuilder@surmount-2
export PATH="/nix/store/qx62rvc5zdmfg4dq0a9rxgmj493rh688-cmake-4.5.1/bin:/nix/store/b0gsnpqnfk3gk9j0rvsry8akcnvvkqc1-cargo-1.101.0/bin:/nix/store/95d76jyz8gm5lwly52jmm08jdzykfppi-rustc-wrapper-1.101.0/bin:/nix/store/w2n1ajhc14rwazwabp5v6jhlbmpxgals-postgresql-18.7/bin:${PATH}"
export RUSTC="/nix/store/95d76jyz8gm5lwly52jmm08jdzykfppi-rustc-wrapper-1.101.0/bin/rustc"
unset RUSTC_WRAPPER
export CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t10
export CARGO_BUILD_JOBS=40
export CARGO_INCREMENTAL=0
export CARGO_TERM_COLOR=never
export RUSTFLAGS='-C linker-features=-lld'
export NIX_RUSTFLAGS='-C linker-features=-lld'
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=cc
export TMPDIR=/home/nixbuilder/tmp
mkdir -p "$TMPDIR" "$CARGO_TARGET_DIR"
cd /home/nixbuilder/surmount-server-dest-parallel/t10
# file lock: /tmp/grok-oss-builder.lock
flock /tmp/grok-oss-builder.lock \
  nice -n 19 ionice -c 3 \
  cargo test --manifest-path Cargo.toml
```

Named crate tests:

- `vaultwarden_sqlite_migration_types`
- `vaultwarden_per_host_tokens`
- `migrate_contracts` (malformed SQLite, rollback then rerun, DATABASE_URL file)
- `source_contracts` (no Python, no sqlite URL as enabled store)

## Workspace membership (T13)

This crate ships `[workspace]` so dest `cargo test --manifest-path`
works while it is not a repo member. T13 must add
`crates/surmount-vaultwarden-migrate` to members in
`/home/hunter/Projects/surmount/surmount-server/Cargo.toml` and remove
the crate-local `[workspace]` table. Do not put
`[lints] workspace = true` here until that lands.

## Nix-layer tests (not this crate dest cargo)

L3-module already dest-eval green for:

- `vaultwarden_enabled_requires_postgres`
- `vaultwarden_database_url_not_in_store`
- `vaultwarden_per_host_tokens` (Nix eval; crate test of the same name is dest cargo)

Do not redo those dest-eval tests here. The Nix module, package, and
`tests/vaultwarden-pg.nix` are owned by L3-module.

## Product contracts this crate owns

- Runtime `DATABASE_URL` is PostgreSQL only. `sqlite:` is rejected as an
  enabled store.
- `DATABASE_URL` is not a `/nix/store` path. Load it from a host secret
  file (`DATABASE_URL=...`).
- Typed copy: SQLite INTEGER/TEXT/BLOB become PostgreSQL
  BOOLEAN/TIMESTAMP/BYTEA. Sequences are reset after copy.
- Copy runs in one PostgreSQL transaction in foreign-key order.
  Injected fault after `users` rolls back; rerun succeeds.
- Malformed SQLite snapshot fails closed.
- `rsa_key` is never copied or reused across hosts. Each host generates
  its own key. Only public keys are published to a keyring. Tokens signed
  on one host verify on the other host's keyring.

## Falsify

- SQLite-as-enabled: `assert_postgres_runtime_url("sqlite://...")` errs.
- Store `DATABASE_URL`: `reject_nix_store_secret_path("/nix/store/...")` errs.
- `copy_rsa_key` / `reuse_rsa_key` always return Err containing `rsa_key`.
- No `.py` files in this crate.

## Out of scope

Do not git commit. Do not just deploy. Do not talk to live Vaultwarden.
No Python anywhere. No Horizon cargo.
