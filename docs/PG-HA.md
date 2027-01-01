# PostgreSQL 18 HA (proposed)

Operator-facing map for two-node PostgreSQL 18 on **surmount-1** (preferred
primary) and **surmount-2** (hot standby). The controller is the Rust
crate `surmount-pg-ha`. The inter-node tunnel binary is
`surmount-interlink` from the same crate. This work is **proposed**. It
is not live. Dest cargo tests run on **surmount-2**. **horizon** is this
laptop and is never a remote builder. Agents must not run `just deploy`.
Host private keys never move.

There is no Patroni. There is no Python at runtime. Dest tests use real
PostgreSQL 18 `initdb`, `postgres`, `pg_ctl`, `pg_basebackup`,
`pg_rewind`, and `psql`. They do not use mocks.

Companion inventory: [DATASTORES.md](DATASTORES.md). Secrets law:
[SECRETS.md](SECRETS.md). Compaction reload:
[COMPACTION-PIN.md](COMPACTION-PIN.md). Spec:
`~/.agents/reports/spec-heartwood-gitbolt-datastores.md` section 4.

---

## 1. Machines and enablement

| Name | Role |
|------|------|
| **horizon** | Operator laptop. Source checkout and signing. Never a remote builder. Never holds surmount-1 or surmount-2 PostgreSQL or TLS private keys. |
| **surmount-1** | Mail host. Preferred writer. Preferred primary for `surmount.pgHa`. |
| **surmount-2** | Dest. Streaming replica. Dest cargo and dest-eval live here. |

`modules/pg-ha.nix` option root is `surmount.pgHa`. Default off.
Independent of `surmount.enable`. `nodeName` is `surmount-1` or
`surmount-2`. `preferredPrimary` is `surmount-1`. `package` is
`pkgs.postgresql_18`. L2-REG enrolls `pkgs.surmount-pg-ha` from
`nix/packages/surmount-pg-ha.nix`. Until that enrollment, the module
default package is an unwired stand-in.

---

## 2. PostgreSQL configuration

Data directory: `/var/lib/surmount-postgresql/18`, owned by `postgres`,
mode 0700. Initialize with `initdb --data-checksums`. Port 5432. Listen
on loopback and the inter-node interface only.

Databases and owner roles: `surmount` (schemas `ha`, `carbonado`,
`heartwood`, `gitbolt`, `ui`, `bus`, `splora`, `backup`), `stalwart`,
and `vaultwarden`. Separate migration roles own DDL. Runtime roles
receive only required DML. No service role is superuser.

Settings:

- `wal_level = replica`
- `fsync = on`
- `full_page_writes = on`
- Product pin and dest tests: `synchronous_commit = remote_apply` so an
  acknowledged commit has applied on the standby. Spec 4.1 also names
  `on` (standby flush) for ordinary durability; use `remote_apply` when
  the caller needs the standby to observe the row immediately (bans,
  revocations, allowlist removals, dest contracts).
- `synchronous_standby_names = "FIRST 1 (surmount_2)"` on the initial
  primary, and `surmount_1` after promotion.
- `hot_standby = on`
- `wal_compression = on`
- `max_wal_senders = 10`
- `max_replication_slots = 10`
- `wal_keep_size = 4GB` in production; dest tests use a smaller keep.
- `max_slot_wal_keep_size = 32GB` in production.
- `archive_mode = on`, `archive_timeout = 60` in production. Dest tests
  leave archive off.
- `max_connections = 300` in production. Allocate fixed pool limits per
  service and reserve 10 connections for administration. Blue/green
  overlap must fit in the same budget.

Authentication: local peer over `/run/postgresql`. Remote connections
only through the inter-node tunnel with TLS client certificates. Each
host and service has its own client certificate and key. No passwords in
the Nix store.

**Client discovery.** Every service connects to its local Unix socket
`/run/surmount-pg/primary.sock` or, for clients that require TCP,
`127.0.0.1:15432`. `surmount-pg-ha` forwards these to the current
primary. A second endpoint, `/run/surmount-pg/replica.sock` and
`127.0.0.1:15433`, reaches the local standby when it is a standby,
otherwise the primary. On epoch change the controller closes old
forwarded connections so clients reconnect. Stalwart and Vaultwarden use
the TCP loopback endpoints.

PostgreSQL runs under a systemd unit bound to the controller
(`BindsTo=`, `PartOf=`).

---

## 3. Inter-node link

`modules/interlink.nix` and `surmount-interlink` (same crate). rustls
TLS 1.3 with mutual authentication and per-host certificates, preferring
X25519MLKEM768. Listen TCP 7443, restricted by the firewall to the
peer's configured address. Only declared service streams are forwarded:
PostgreSQL, replication, controller, Carbonado, and health probes.
Undeclared names fail closed.

Each host generates its own TLS key. Public certificate requests are
signed by an offline Surmount CA through a packaged operator command, or
the hosts pin each other's self-signed public certificates. No private
CA key is stored on either server. Host private keys never move.

---

## 4. Leases, fencing, and failover

Two nodes cannot distinguish a dead peer from a partition by
communication alone. The controller uses self-fencing by default and
supports independent power fencing when available.

- `surmount.pgHa.fencing.mode`: `"self-fence"` (default) or
  `"external"`. External mode names a packaged Rust fencing driver and
  requires confirmation that the old primary is powered off.
- Controller state: `/var/lib/surmount-pg-ha/state.json`, written with
  temp file, fsync, rename, and directory fsync. It stores `epoch`,
  `role`, `primary`, and `fenced`. The database also stores the epoch in
  `ha.cluster_epoch`.
- The primary renews a 15-second lease every 3 seconds with the standby.
  Time is measured with monotonic clocks.
- If the primary cannot renew before 12 seconds, it stops accepting
  writes: it disables application forwarding, stops PostgreSQL, and
  persists `fenced = true`. The controller must finish this before 15
  seconds. The controller uses systemd watchdog notifications. The host
  enables a hardware or systemd runtime watchdog. If the controller
  itself stalls, the watchdog resets the host, which boots fenced.
- The standby promotes only after 30 seconds without a valid primary
  lease renewal, or sooner after confirmed external fencing. It
  increments the epoch, runs `pg_promote`, waits until
  `pg_is_in_recovery()` is false, records the new epoch, and then opens
  writes.
- Because the old primary fences itself before the standby promotes, at
  most one primary can accept writes. If only `surmount-2` fails,
  `surmount-1` also stops writes under self-fencing. That is the cost of
  having no third party. To keep `surmount-1` writable during a
  standalone `surmount-2` outage, the operator runs
  `surmount-pg-ha resume-degraded --accept-async`, a signed local action
  that is logged. Automatic operation never silently switches to
  asynchronous commits.

**Write fencing in the database.** `surmount-store` begins every
application write transaction by reading `ha.cluster_epoch` with
`FOR SHARE` and checking the caller's epoch. Promotion updates that row
exclusively. A stale writer is rejected. For Stalwart and Vaultwarden,
which do not use `surmount-store`, fencing is enforced by stopping the
old PostgreSQL server and by the forwarding controller.

**Boot.** Both controllers boot fenced and exchange state. A node starts
as primary only if both agree, or if it is the sole initialized node
during the explicit bootstrap command. A single surviving promoted node
may restart as primary only if its persisted state proves it is the
latest promoted node and the other node is fenced; otherwise it waits.

**Failback.** When `surmount-1` returns, it remains fenced until it
learns the current epoch. It then rejoins as a standby using `pg_rewind`
if timeline history permits, otherwise a fresh `pg_basebackup`.
Stateless routing returns to `surmount-1` after three healthy checks
over 60 seconds. The database writer returns to `surmount-1` only
through `surmount-pg-ha switchover --to surmount-1`, which drains
writes, waits for synchronous replay, and switches without loss. Until
that switchover, stateful requests are forwarded to whichever host
currently holds the database primary. The public entry point can still
be `surmount-1`.

---

## 5. Commands

Packaged as `surmount-pg-ha`:

1. `bootstrap`
2. `status`
3. `switchover --to <node>`
4. `rejoin`
5. `fence-status`
6. `resume-degraded --accept-async`
7. `migrate`

Each command takes `--config` pointing at the node JSON (module default
`/etc/surmount/pg-ha.json`). `run` is the long-lived controller.
`watchdog` is the dest and unit binding helper that stops PostgreSQL
when the controller PID dies.

---

## 6. Shared store and migrations

`crates/surmount-store` provides a Tokio PostgreSQL pool, epoch-checked
transactions, and a migration runner (`tokio-postgres` with rustls).
Each service track owns SQL files under `migrations/`. T2's module
collects declared directories through `surmount.pgHa.migrationDirs`.
Migration IDs are `<service>/<four-digit-number>_<name>.sql`, recorded
with checksums in `ha.schema_migrations`. The runner takes a PostgreSQL
advisory lock.

Use expand/contract migrations so blue and green versions can run
against the same schema: add nullable columns or new tables first,
deploy code that reads both, backfill, switch, and remove old structures
only in a later deployment.

---

## 7. Host key provisioning

`crates/surmount-host-keys` and `modules/host-keys.nix` (T2, not this
crate's dest cargo). Commands:

1. `surmount-host-keys ensure --config /etc/surmount/host-keys.json`
   creates missing keys and directories declaratively, idempotently, and
   never overwrites an existing key.
2. `surmount-host-keys public --name <name>` prints only public
   material.
3. `surmount-host-keys rotate --name <name>` creates a new local key,
   keeps the previous public verification key during the overlap period,
   and retires the old private key after rewrap.

**Entropy.** Linux `getrandom` via the `getrandom` crate.

**Algorithms and libraries.**

| Material | Algorithm | Library |
|----------|-----------|---------|
| Host identity | Ed25519 | `ed25519-dalek` |
| Key encapsulation | ML-KEM-768 and X25519 | workspace rustls / aws-lc-rs plus Carbonado `bitcoinpqc` as named |
| Signatures (PQ) | SLH-DSA | Carbonado `bitcoinpqc` |
| Inter-node TLS | TLS 1.3, prefer X25519MLKEM768 | rustls with aws-lc-rs |

**Permissions.** Service-specific directories under
`/var/lib/surmount/secrets/<service>/` are 0700. Private files are 0400
or 0600 and owned by the consuming user. Root-owned credentials are
delivered with systemd `LoadCredential`. The parent
`/var/lib/surmount/secrets` remains 0700 root:root as in
`modules/bus-relay.nix`. Services receive credentials through systemd
rather than by traversing that directory.

The tool refuses to write into `/nix/store`, refuses symlinks, and never
prints private material. Host private keys never move.

---

## 8. Named dest contract tests (spec 4.6)

Dest cargo uses real PostgreSQL 18. Horizon never runs cargo. Dest cargo
target is `CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t2`. Never
`/dev/shm`. Dest cargo uses the dest file lock
`/tmp/grok-oss-builder.lock`. Always say file lock.

| Test | Green contract |
|------|----------------|
| `pg_sync_commit_survives_primary_loss` | Every acknowledged transaction exists on surmount-2 after promotion. |
| `pg_partition_never_two_primaries` | Cutting the link leaves at most one writable primary. |
| `pg_stale_epoch_write_rejected` | A write carrying the previous epoch fails. |
| `pg_controller_hang_fences_postgres` | Stopping the controller stops or fences PostgreSQL before promotion. |
| `pg_returning_primary_rejoins` | Old primary returns as standby without overwriting new data. |
| `pg_switchover_lossless` | Planned switchback preserves all rows and timelines. |
| `pg_no_python_in_closure` | Runtime crate, Cargo.toml, and Nix package contain no Python and no Patroni. |
| `host_keys_idempotent_and_local` | Repeated runs preserve keys; permissions are exact; output contains only public keys. This test lives in `crates/surmount-host-keys`, not this crate. |

Eval-only Nix: `tests/pg-ha-vm.nix`. Dest-eval client is dest client 0.

See [INTEGRATION.md](../crates/surmount-pg-ha/INTEGRATION.md) for dest
paths and L2-REG leftovers.
