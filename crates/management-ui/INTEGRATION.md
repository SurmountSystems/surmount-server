# management-ui PostgreSQL 18 crate (T7, L2-REG)

Library module: `crates/management-ui/src/pg.rs` (`surmount_management_ui::pg`).
Do not rewrite `pg.rs`. Horizon never runs cargo, rustc, or clippy. Live hosts
stay untouched. Agents must not run `just deploy`.

SQLite is not a product store. `StorageBackend::parse("sqlite")` and a
`sqlite:` / `sqlite3:` `DATABASE_URL` fail closed.

## Public APIs in `pg.rs`

Constants:

- `MIGRATION_ID` = `ui/0001_init.sql`
- `UI_0001_INIT_SQL` (include of `migrations/ui/0001_init.sql`)
- `DEFAULT_DATABASE_SOCKET_DIR` = `/run/postgresql`
- `DEFAULT_ONION_DIRECTORY` = `/var/lib/surmount/onion-directory` (T7 wiring path for onion HA reload; L2-1C owns the onion module)

Types:

- `StorageBackend` (`JsonFiles` | `Postgresql`; `parse`, `is_postgresql`). Unset env is `Postgresql`. Explicit `json`/`files`/`file` is `JsonFiles`. `sqlite` is an error.
- `ConnectConfig` (`from_env`; never logs the URL)
- `PgError` (fail-closed; do not put `DATABASE_URL` or NWC bytes in the text)
- `PgPool` (tokio-postgres client; require PostgreSQL 18)
- `RateLimitDecisionPg` (`Allowed { remaining }` | `Limited { count }`)
- `SessionRow`, `AccountRow`
- `PostgresBanBackend` (`BanBackend` for `ui.bans` / `ui.whitelist_last_used`; CIDR whitelist stays local)

Helpers:

- `unix_socket_host` (`.s.PGSQL.<port>` file or socket directory)
- `is_postgres_18` (`server_version_num` in `180000..189999`)
- `parse_server_version_num`

`PgPool` methods (async unless noted):

- `connect` (fail-closed unless `SURMOUNT_STORAGE_BACKEND=postgresql`; refuse non-18)
- `server_version_num`, `ping`
- `apply_ui_schema` (lab/test helper; production schema is T2's runner)
- There is no `apply_migrations` and no `PgPoolExt` on this crate. Do not invent them.
- `insert_auth_replay` (NIP-98 replay; conflict is reject)
- `upsert_rate_limit`
- `put_session`, `get_session`, `revoke_session`
- `put_nwc_envelope`, `get_nwc_envelope` (never log envelope bytes)
- `upsert_account` (`aliases` JSONB)

TLS: Unix sockets use `tokio_postgres::NoTls`. TCP refuses `sslmode=disable` and uses rustls (aws-lc-rs) plus `rustls-platform-verifier`. Mixed unix+TCP hosts fail closed.

## Public APIs in `nwc.rs` (T7 dest tests)

- `load_nwc_store(&Path) -> Result<NwcFile, String>` is public (integration tests
  call it). Missing file is empty.
- `NwcFile::len` / `NwcFile::is_empty` are the public counts. URI bytes stay
  crate-private (not on public fields; Debug redacts).

## Public APIs in `ban.rs` (T7 dest tests)

- `MemoryBanBackend::new()` empty whitelist, no state path.
- `MemoryBanBackend::from_whitelist(Vec<WhitelistEntry>)` is product wiring
  (former `new(vec)`).
- `MemoryBanBackend::with_state_path(self, path)` loads JSON if present.
  Missing file is empty. Corrupt JSON panics (fail-loud).
- `MemoryBanBackend::try_with_state_path` is the fail-closed `Result` form.
- `MemoryBanBackend::ban` accepts dotted-quad `&str` or `IpAddr` (`BanIp`).
- `MemoryBanBackend::touch_whitelist` records last-used now (spec migrate).
- Durable JSON still loads `bans` (map). Persist also writes `banned` (array of
  `{ip, reason, at_unix}`) for dest migrate tests.

## Environment

Nix (`modules/management-ui.nix`) emits, for the UI unit:

```
SURMOUNT_STORAGE_BACKEND=postgresql
SURMOUNT_DATABASE_SOCKET=/run/postgresql
SURMOUNT_DATABASE_SCHEMA=ui
DATABASE_URL=postgresql:///surmount?host=/run/postgresql
```

Peer auth, no password in the URL, never a Nix-store secret.

| Variable | `pg.rs` | Notes |
| --- | --- | --- |
| `SURMOUNT_STORAGE_BACKEND` | `ConnectConfig::from_env` | `json` or `postgresql`. Unset is `Postgresql`. Explicit `json`/`files`/`file` is `JsonFiles`. `sqlite` is an error. Nix emits `postgresql`. |
| `DATABASE_URL` | `ConnectConfig::from_env` | PostgreSQL URL only. Empty is treated as unset. Never log. |
| `SURMOUNT_DATABASE_SOCKET` | `ConnectConfig::from_env` | Unix socket directory or `.s.PGSQL.<port>` path. Default product path is `/run/postgresql`. |
| `SURMOUNT_DATABASE_SCHEMA` | not parsed in `pg.rs` | Nix emits `ui`. SQL in `pg.rs` and `0001_init.sql` is hardcoded `ui.*`. Product schema is `ui`. |

PostgreSQL backend without `DATABASE_URL` and without `SURMOUNT_DATABASE_SOCKET` fails closed.

Peer auth is Unix socket `/run/postgresql` (default product path). Passwordless
`DATABASE_URL=postgresql:///surmount?host=/run/postgresql`. Never a Nix-store
secret. Never the live Stalwart data directory. Schema is `ui`
(`SURMOUNT_DATABASE_SCHEMA=ui`; SQL is hardcoded `ui.*`).

Migration `migrations/ui/0001_init.sql` (`MIGRATION_ID`): `CREATE SCHEMA IF NOT
EXISTS ui`; `ui.whitelist_last_used` uses `cidr` PK; `ui.nwc_connections` and
`ui.nwc_envelopes` store BYTEA envelopes (JSON-only NWC is the red condition).

Ed25519 cookies: HMAC shared-secret cookies are the red condition. Dest named
test `ui_session_cross_host_verify` requires `ed25519` in `auth.rs`.

## Onion and HA wiring (this crate binary)

`start_onion_discovery` lives in `crates/management-ui/src/onion_discovery.rs`.
`start_ha_status` lives in `crates/management-ui/src/status.rs`. `main.rs` calls
`start_ha_status` after HTTPS fail-closed checks and invokes
`start_onion_discovery` + `load_host_ha_trust` through
`start_ha_onion_discovery_with` only when HA onion-directory is explicitly
configured (`SURMOUNT_HA_TRUST_STORE`, `SURMOUNT_HA_ONION_DIRECTORY`, or
`SURMOUNT_HA_ENABLED=1|true`). Single-host deployments leave those unset and
start cleanly without `/var/lib/surmount/onion-directory/trust.json`. When
enabled, host public pins load through `load_host_ha_trust` (env
`SURMOUNT_HA_TRUST_STORE` or `{DEFAULT_ONION_DIRECTORY}/trust.json`). Missing
file, invalid JSON, empty keys, a secret-looking path, or PEM private-key bytes
fail startup closed. Empty host trust does not load `{directory}/trust.json` as
a fallback. Errors never print key bytes. `TrustStore::ha_fixture()` is a test
helper only.

```
crate::status::start_ha_status(&config)
start_ha_onion_discovery_with(
    config.onion_discovery.clone(),
    |k| std::env::var(k).ok(),
    load_host_ha_trust,
)?
```

`start_ha_status` refreshes `/run/surmount-ha/status.json` on a background
task. It does not query PostgreSQL on a status page request.

Header emission still uses `AppConfig.onion_discovery`. The discovery handle is
for signed-directory reload (`OnionDiscoveryHandle::reload_now`).

## PgPool from `main.rs`

`main.rs` calls `ConnectConfig::from_env` then `PgPool::connect` after the
HTTPS fail-closed checks and after `start_ha_status` / `start_onion_discovery`.
Connect is fail-closed when `SURMOUNT_STORAGE_BACKEND=postgresql`. The pool
is held for the process lifetime (`let _pg_pool`). It is not stored on
`AppState` (that field would require non-exclusive constructors). Production
schema apply stays T2's migration runner. `main.rs` does not call
`apply_ui_schema`. Never logs `DATABASE_URL`. Never a second engine.

When `SURMOUNT_STORAGE_BACKEND` is unset, `ConnectConfig::from_env` defaults
to `Postgresql`. `main.rs` calls `PgPool::connect` when the backend is
postgresql. Nix already emits `postgresql`. Explicit `json` is `JsonFiles`
and skips connect. That is not SQLite.

## Dest how-to (surmount-2)

Dest is **surmount-2**. Dest worktree:

`/home/nixbuilder/surmount-server-dest-parallel/t7/`

`CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t7` (SSD). Never `/dev/shm`.
Dest file lock is `/tmp/grok-oss-builder.lock`. Always wait on that file lock.
Do not start a second dest cargo on this tree without the file lock. Official
dist rustc 1.101.0 and cargo 1.101.0. `CARGO_BUILD_JOBS` is 40 (half of dest
`nproc` 80). `nice -n 19`. Idle ionice. Horizon never cargo.

SSH:

```
ssh -o BatchMode=yes -o IdentitiesOnly=yes -i /home/hunter/.ssh/surmount-nixbuilder nixbuilder@surmount-2
```

Named dest cargo (after the dest file lock):

```
cd /home/nixbuilder/surmount-server-dest-parallel/t7
export CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t7
# dest file lock /tmp/grok-oss-builder.lock then dest cargo
flock /tmp/grok-oss-builder.lock nice -n 19 ionice -c 3 \
  cargo test -p surmount-management-ui --test ha_trust_fail_closed -- --test-threads=1
```

Quote `rustc --version` (must start with `rustc 1.101.0`) and cargo stdout.
PostgreSQL 18 is not required for the `pg.rs` unit tests (parse, SQL include,
fail-closed sqlite). A live PG 18 Unix socket is required only for
`PgPool::connect`.

Of-record dest named tests (Heartwood 7.3; rustc 1.101.0; postgres 18.7;
`CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t7`; file lock
`/tmp/grok-oss-builder.lock`). This T7 finish does not redo 5/5 GREEN
contracts:

- `ui_accounts_and_bans_migrate` (JSON-only storage is the red condition)
- `ui_nwc_encrypted_at_rest` (JSON-only NWC is the red condition; BYTEA envelope)
- `ui_session_cross_host_verify` (HMAC shared-secret cookies are the red condition; Ed25519)
- `ui_replay_rejected_across_hosts`
- `ui_rate_limit_global`

## L2-REG leftover

1. `TrustStore::ha_fixture()` remains a test helper. Product startup uses
   `load_host_ha_trust` (fail-closed) wrapping `surmount-ha-contracts::TrustStore`.
2. `ConnectConfig` does not read `SURMOUNT_DATABASE_SCHEMA`; keep SQL on schema
   `ui` or parse that env in a later crate land. Do not rewrite `pg.rs` in this
   T7 finish.
3. Production schema apply stays T2's migration runner (`MIGRATION_ID`).
   `apply_migrations` / `PgPoolExt` do not exist. `apply_ui_schema` is lab/test
   only. `main.rs` does not apply schema.
4. `PgPool::connect` is called from `main.rs` when
   `ConnectConfig::from_env` reports `StorageBackend::Postgresql`
   (`DATABASE_URL` and/or `SURMOUNT_DATABASE_SOCKET`; never logs the URL).
   Nix already emits `SURMOUNT_STORAGE_BACKEND=postgresql`. Unset
   `SURMOUNT_STORAGE_BACKEND` defaults to `Postgresql`. Explicit `json` skips
   connect. That is not a second engine. Do not point `DATABASE_URL` at live
   Stalwart data.

## Falsify

- `StorageBackend::parse("sqlite")` is Err.
- `refuse_sqlite_url("sqlite:///tmp/ui.db")` is Err.
- `is_postgres_18(170000)` is false; `is_postgres_18(180000)` is true.
- `UI_0001_INIT_SQL` contains `CREATE SCHEMA IF NOT EXISTS ui` and
  `ui.accounts`, `ui.bans`, `ui.sessions`, `ui.auth_replays`,
  `ui.rate_limits`, `ui.nwc_connections`, `ui.whitelist_last_used` (`cidr`),
  and BYTEA `ui.nwc_envelopes` / `ui.nwc_connections.envelope`.
- `main.rs` contains `start_ha_status` and `start_onion_discovery`.
- `main.rs` contains `PgPool::connect` and `ConnectConfig::from_env`.
- Missing, invalid, or empty-keys host HA trust fails closed (`load_host_ha_trust`).
- Empty host trust does not load `{directory}/trust.json` as a fallback.
- Unset `SURMOUNT_STORAGE_BACKEND` is `Postgresql`, not `JsonFiles`.
- HMAC shared-secret cookies are the red condition (`ed25519` in `auth.rs`).
- JSON-only NWC is the red condition (`ui.nwc_connections` BYTEA envelope).
- `lib.rs` contains `pub mod pg`.
- `Cargo.toml` has no sqlite product crate.
