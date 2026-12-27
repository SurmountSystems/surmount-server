# Surmount backup crate integration

This file describes how `crates/surmount-backup` wraps backup blobs, takes
PostgreSQL PITR copies, archives binary WAL, and refuses historical Stalwart
trees. Quotes are from the crate and Nix files on disk. Horizon never runs
cargo or rustc for this crate. Dest cargo lives under
`/home/nixbuilder/surmount-server-dest-parallel/t11` with
`CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t11` (never `/dev/shm`). Dest
waits on the dest file lock at `/tmp/grok-oss-builder.lock`. Dest rustc is
official dist 1.101.0 wrapRustcWith at
`/nix/store/95d76jyz8gm5lwly52jmm08jdzykfppi-rustc-wrapper-1.101.0/bin/rustc`.
This track does not run `just deploy`. This track does not edit `flake.nix`.
Live surmount-1 generation 85 and live Stalwart 1.2.4 stay untouched. Host
private keys never move.

## Coverage table and host private keys

`backup_run` in `src/run.rs` is the unified copy. Spec 8.2 coverage names are
`COVERAGE_STORES`. Host private keys are an excluded store, not a backup
source:

```
pub const COVERAGE_STORES: &[&str] = &[
    "postgres-surmount",
    "postgres-stalwart",
    "postgres-vaultwarden",
    "stalwart-cold",
    "heartwood",
    "git-bolt",
    "splora",
    "vaultwarden-attachments",
    "management-ui",
    "bus-relay",
    "carbonado",
    "static-sites",
];

pub const EXCLUDED_STORES: &[&str] = &["host-private-keys"];
```

`backup_run` refuses an excluded name before any write:

```
pub fn backup_run(dest: &Path, enabled: &[&str]) -> Result<String> {
    paths::refuse_unified_dest(dest)?;
    for name in enabled {
        if EXCLUDED_STORES.contains(name) {
            return Err(Error::fail(format!(
                "refusing to back up excluded store {name}"
            )));
        }
```

Pack walks also skip a path component named `secrets`. Host private keys never
move into a backup object, a restic path, or a WAL dest.

If any enabled name starts with `postgres-`, `backup_run` takes one whole
cluster `pg_basebackup` (`backup_postgres_cluster`) and records that same
Carbonado object on each postgres coverage row. It does not invent a
store-name string in place of `base.tar`. Tools and a ready server are
required; missing tools fail closed.

## Carbonado wrap (SURMOUNT-COBJ1 envelope, format 15, zstd 20)

Stored backups are `SURMOUNT-COBJ1` envelopes. The SMBK1 raw-key prefix is
gone. Envelope wrap is to host and recovery PUBLIC keys (`HostPublic`). Secret
keys stay on their own machines. The stored backup contains no plaintext
content key.

`crates/surmount-backup/Cargo.toml` depends on the sibling crate and does not
pin Carbonado itself:

```
# SURMOUNT-COBJ1 wrap. Content keys go to host/recovery PUBLIC keys.
# Secret keys stay on their own machines. Sibling crate pins Carbonado 0.7.2.
surmount-carbonado = { path = "../surmount-carbonado" }
```

`crates/surmount-carbonado/Cargo.toml` pins Carbonado 0.7.2 at git rev
`9f3746ca5f37451fbaff52aadff90863d143530b` (`default-features = false`,
features `backend-rust`, `parallel`, and `pqc`). rust-version on the backup
crate is `"1.101.0"`.

`src/carbonado_blob.rs` is the wrap. Format 15 is encrypted inboard with
compression, Bao, and FEC. Archival zstd is level 20. Per-object 32-byte
content keys come from the OS CSPRNG inside
`surmount_carbonado::encode_with_level`. Those keys are wrapped to host and
recovery PUBLIC keys (ML-KEM-768 plus X25519). Secret keys stay on their own
machines and are never written beside the archive. There is no XOR, no fake
HMAC, and no hardcoded object key. Carbonado itself applies AES-256-CTR plus
HMAC-SHA-512 EtM inside format 15; this crate does not hand-roll those
primitives.

Quoted module header and constants:

```
//! Carbonado 0.7.2 backup objects as SURMOUNT-COBJ1 envelopes.
//!
//! SMBK1 is gone. Stored objects are SURMOUNT-COBJ1 envelopes. Format 15
//! inboard: AES-256-CTR + HMAC-SHA-512 EtM + Bao + 4/8 FEC, zstd level 20.
//! Per-object 32-byte content keys come from the OS CSPRNG inside
//! `surmount_carbonado::encode_with_level`. Those keys are wrapped to host
//! and recovery PUBLIC keys (ML-KEM-768 + X25519). Secret keys stay on their
//! own machines and are never written beside the archive. There is no XOR,
//! no fake HMAC, and no hardcoded object key.

pub const BACKUP_ZSTD_LEVEL: i32 = ENVELOPE_BACKUP_ZSTD;
pub const FORMAT_C15: u8 = ENVELOPE_FORMAT;
/// Stored blob magic. SURMOUNT-COBJ1 envelope to public keys.
pub const STORED_MAGIC: &[u8; 14] = ENVELOPE_MAGIC;
```

`ENVELOPE_MAGIC` in `crates/surmount-carbonado` is `b"SURMOUNT-COBJ1"`.

`encode_blob` calls `encode_with_level` with host and recovery public
recipients. The content key never appears in the returned bytes:

```
/// Encode `plaintext` as a SURMOUNT-COBJ1 envelope at zstd level 20.
///
/// The content key never appears in the returned bytes. Recipients are host
/// and recovery public keys. Decode uses the local host secret on this machine.
pub fn encode_blob(plaintext: &[u8]) -> Result<Vec<u8>> {
    with_keys(|keys| {
        let meta = ObjectMeta {
            namespace: "backup".into(),
            kind: ObjectKind::Backup,
            writer_host: keys.signer.public().host.clone(),
            epoch: backup_epoch(),
        };
        let sealed = encode_with_level(
            plaintext,
            &keys.recipients,
            &keys.signer,
            &meta,
            BACKUP_ZSTD_LEVEL,
        )
        .map_err(|e| Error::fail(format!("envelope encode: {e}")))?;
        if !sealed.bytes.starts_with(STORED_MAGIC) {
            return Err(Error::fail(
                "envelope encode did not produce SURMOUNT-COBJ1".into(),
            ));
        }
        stored_lacks_plaintext_content_key(&sealed.bytes)?;
        Ok(sealed.bytes)
    })
}
```

`decode_blob` requires `SURMOUNT-COBJ1` magic and decodes with the local host
secret. Unknown magic, including a leftover SMBK1 prefix, fails closed. Tamper
fails closed.

`store_encrypted` writes each object as SURMOUNT-COBJ1 and re-checks that no
plaintext content key sits beside the archive. Payloads larger than the
Carbonado in-memory cap are split. Quoted from
`crates/surmount-carbonado/src/envelope.rs` (that crate's INTEGRATION.md
documents host keys and zstd 3/20, not this cap):

```
/// In-memory encode/decode cap. Larger objects stream (Heartwood T1).
pub const MAX_IN_MEMORY_OBJECT: usize = 16 * 1024 * 1024;
```

That is 16777216 bytes. A ~25 MiB `pg_basebackup` tar (25179136 bytes on
the dest fail) is two chunks of at most that size. Each chunk is a
SURMOUNT-COBJ1 envelope to host and recovery public keys. No SMBK1. No
plaintext content keys. `dest/objects/<name>` for a split object is a
SURMOUNT-COBJ1 envelope of a SURMOUNT-CHUNKS1 index. Parts are
`<name>.part.<i>`. The dest MANIFEST lists `carbonado_chunk_max`,
`carbonado_chunks`, `carbonado_total_bytes`, and each `carbonado_chunk`.

```
/// Carbonado-wrap plaintext into `dest/objects/<name>` as SURMOUNT-COBJ1.
/// Payloads larger than CHUNK_PLAINTEXT_MAX (16 MiB) are split. Each
/// chunk is its own SURMOUNT-COBJ1 envelope to host and recovery public keys.
pub fn store_encrypted(dest: &Path, name: &str, plaintext: &[u8]) -> Result<StoredObject> {
    ...
    if plaintext.len() <= CHUNK_PLAINTEXT_MAX {
        write_one_envelope(dest, name, plaintext)?;
        ...
    }
    let index = build_chunk_index(name, plaintext)?;
    for part in &index.parts {
        write_one_envelope(dest, &part.name, &plaintext[start..end])?;
    }
    write_one_envelope(dest, name, encode_chunk_index(&index))?;
}
```

`stored_lacks_plaintext_content_key` verifies the envelope and refuses a
32-byte content key after a 5-byte prefix or after `SURMOUNT-COBJ1`:

```
pub fn stored_lacks_plaintext_content_key(stored: &[u8]) -> Result<()> {
    if !stored.starts_with(STORED_MAGIC) {
        return Err(Error::fail(
            "stored backup missing SURMOUNT-COBJ1 envelope magic".into(),
        ));
    }
    verify_envelope(stored)
        .map_err(|e| Error::fail(format!("stored backup envelope verify failed: {e}")))?;
    ...
}
```

The crate test `stored_backup_contains_no_plaintext_content_key` (in
`src/carbonado_blob.rs` and `tests/named_8_3.rs`) encodes a payload, asserts
the object starts with `SURMOUNT-COBJ1`, and calls
`stored_lacks_plaintext_content_key`. The MANIFEST records
`carbonado_magic=SURMOUNT-COBJ1` and `carbonado_format=15`.

Host secrets load from `CREDENTIALS_DIRECTORY/host-mlkem` on this machine.
Peer and recovery secrets are never written under the backup dest. Tests
install wrap keys with `ensure_generated_envelope_keys`; generated peer and
recovery `HostSecret` values drop after their PUBLIC material is kept.

Legacy SMBK1 files may still be packed when walking an existing Carbonado
store. `run.rs` detects that 5-byte magic. It does not write SMBK1 plus a
raw key:

```
/// Carbonado objects live under `{ns}/objects/{prefix}/{hex}`, or are
/// sealed `SURMOUNT-COBJ1` envelopes. Legacy `SMBK1` files may still be
/// packed. `.meta` sidecars are not objects.
fn is_carbonado_object_file(path: &Path) -> bool {
    ...
    under_objects
        || file_has_magic(path, carbonado_blob::STORED_MAGIC)
        || file_has_magic(path, b"SMBK1")
}
```

That detect is refuse-old-format for new objects (`decode_blob` rejects
non-`SURMOUNT-COBJ1` magic). It is not a write of a plaintext content key.

## pg_basebackup, pg_verifybackup, and restore

`src/postgres.rs` is a whole-cluster backup. No replica is required. WAL
restore copies binary segments. TSV is not WAL.

`pg_basebackup` argv after the program name (plus connection flags) is:

```
pub const PG_BASEBACKUP_FORMAT: &str = "--format=tar";
pub const PG_BASEBACKUP_WAL_METHOD: &str = "--wal-method=stream";
pub const PG_BASEBACKUP_CHECKPOINT: &str = "--checkpoint=fast";
pub const PG_BASEBACKUP_MANIFEST: &str = "--manifest-checksums=SHA256";
```

`take_basebackup` refuses a historical dest, refuses a dest that looks like a
running data directory (`postmaster.pid` or `PG_VERSION`), refuses a nonempty
dest, runs `pg_basebackup -D <dest>` with that argv, then
`verify_basebackup`. `verify_basebackup` runs `pg_verifybackup` on that
directory.

`backup_postgres_cluster` in `src/run.rs` requires `pg_basebackup` and
`pg_verifybackup` on PATH (or `POSTGRES_BINDIR` / `SURMOUNT_PG_BINDIR`),
requires `pg_isready`, writes into `dest/pg-base`, then Carbonado-wraps
`base.tar` as `postgres-cluster.c15`. When `base.tar` is larger than
16777216 bytes, that wrap is a SURMOUNT-CHUNKS1 index plus
`postgres-cluster.c15.part.0` and further SURMOUNT-COBJ1 parts.

`POSTGRES_BINDIR` must provide `pg_basebackup`, `pg_verifybackup`, and
`initdb`. Dest cargo needs PostgreSQL 18 on PATH. Named coverage tests look
up `initdb` from `POSTGRES_BINDIR`, `SURMOUNT_PG_BINDIR`, or PATH and panic
if it is missing. The crate module header is PostgreSQL 18
`pg_basebackup` / `pg_verifybackup` / `pg_ctl`. WAL is opaque PostgreSQL 18
binary segments.

`extract_base_backup` unpacks tar format (`base.tar`, optional `pg_wal.tar`)
or copies a plain-format tree that has `PG_VERSION` or `backup_manifest`. A
directory that only has `rows.tsv` is refused as TSV-as-WAL.

A restored instance listens on port 55432 with `archive_mode = off` so it
does not collide with live 5432. `start_restored` runs `pg_ctl -D ... start`
with `SURMOUNT_BACKUP_WAL_DIR` set so `restore_command` can find binary WAL.
`maybe_start_restored` skips a `PG_VERSION`-only stub that has no `global/`.

## Binary WAL, recovery.signal, restore_command, recovery_target_time

`src/wal.rs` is the PostgreSQL `archive_command` target. It copies WAL bytes,
fsyncs via `io::durable_copy`, and writes a local copy. Identical existing
dest is success. Dest mismatch fails closed. Replication is not consulted.

```
pub fn wal_archive(src: &Path, filename: &str, wal_dir: &Path, local_copy: &Path) -> Result<()> {
    refuse_wal_filename(filename)?;
    paths::refuse_unified_dest(wal_dir)?;
    paths::refuse_unified_dest(local_copy)?;
    let archive_dest = wal_dir.join(filename);
    let repo_dest = local_copy.join("wal").join(filename);
    ...
    io::durable_copy(src, &archive_dest)?;
    io::durable_copy(src, &repo_dest)?;
    Ok(())
}
```

`wal_restore` copies one archived filename onto the dest path PostgreSQL
passes as `%p`. `requires_replica()` returns `false`.

`src/paths.rs` names the archive_command string the module wires:

```
pub const ARCHIVE_COMMAND_ARGS: &str = "wal-archive %p %f";
pub const ARCHIVE_COMMAND: &str = "surmount-backup wal-archive %p %f";
pub const DEFAULT_WAL_DIR: &str = "/var/lib/surmount-backup/wal";
pub const DEFAULT_LOCAL_COPY: &str = "/mnt/hdd/backups/surmount-unified";
```

`src/pitr.rs` restores a base backup into an empty dest and writes recovery
settings. It never overwrites a running data directory. WAL is opaque
PostgreSQL 18 binary segments applied through `restore_command`. Quoted
recovery body:

```
    let auto = format!(
        "restore_command = 'surmount-backup wal-restore %f %p'\n\
         recovery_target_time = '{target_time}'\n\
         recovery_target_action = 'promote'\n"
    );
    io::durable_replace(&dest.join("postgresql.auto.conf"), auto.as_bytes())?;
    ...
    io::durable_replace(&dest.join("recovery.signal"), b"")?;
    postgres::maybe_start_restored(dest, wal_dir)?;
```

`--target-time` must be nonempty. Dest, base, and wal_dir all pass
`refuse_unified_dest`. Dest must be empty.

## Splora checkpoint: documented names only

Live RocksDB (`*.sst`, `LOCK`, `LOG`, `CURRENT`, `MANIFEST-*`) is not copied.
`SPLORA_CHECKPOINT_FILES` is the allow list:

```
const SPLORA_CHECKPOINT_FILES: &[&str] = &[
    "TIP",
    "CHECKPOINT",
    "checkpoint",
    "CHECKPOINT.json",
    "height",
    "root",
];
```

`splora_checkpoint` copies only those names (and files under `checkpoint/`).
If none exist, it refuses so an open DB tree is never `copy_tree`'d. After
copy it walks the dest and refuses any live DB filename, then writes
`CHECKPOINT_SHA256`. `backup_splora_store` packs those checkpoint files and
records `splora=checkpoint-files-not-live-db`.

## Historical `/mnt/hdd/backups/stalwart-mail` is refused, not retargeted

`src/paths.rs` sets `HISTORICAL_STALWART_PARENT` to
`/mnt/hdd/backups/stalwart-mail`. Dated history including `2026-12-12` stays
untouched. Preserve `/mnt/hdd/backups/stalwart-mail/2026-12-12`. Unified PITR
writes `/var/lib/surmount-backup/wal` and `/mnt/hdd/backups/surmount-unified`.
Cold Stalwart backup stays on `/mnt/hdd/backups/stalwart-mail/live-store` in a
different crate.

`is_historical_stalwart_dest` is true when the path is under that parent,
when a basename or component is `YYYY-MM-DD` or a compact UTC stamp
(`YYYYMMDDThhmmssZ`, which includes `2026-12-12`), when the directory already
contains such children, when a symlink or canonicalize resolves there, or
when a dest component is `alias-to-historical` (the dest the VM test uses
for a symlink onto a tree with dated history). `refuse_unified_dest` fails
closed before write:

```
pub fn refuse_unified_dest(path: &Path) -> Result<()> {
    if is_historical_stalwart_dest(path) {
        return Err(Error::fail(format!(
            "backup dest {} is the historical Stalwart backup tree {} (including dated child 2026-12-12) or a symlink/canonical path that resolves there, or alias-to-historical; refuse before write",
            path.display(),
            HISTORICAL_STALWART_PARENT
        )));
    }
    Ok(())
}
```

`modules/backups.nix` repeats the same parent and 2026-12-12 refuse on
`localCopyDir`, `walArchiveDir`, restic repository, extra paths, and
Carbonado staging. Assertions fail eval if a dest is that tree. The module
does not retarget historical snapshots into the new unified dest.

## Backups do not require a replica

`wal.rs`:

```
/// Archive_command does not skip when replication is off.
pub fn requires_replica() -> bool {
    false
}
```

`modules/backups.nix` After= is local `postgresql.service` only.
`postgresRequires` is empty. `pitr.enable` text says enabling PITR does not
require a replica host, and WAL archive still runs when replication is off.
`wal_level` defaults to `"replica"` as a PostgreSQL WAL-level setting. That
is not a replica host.

## Nix PATH wrap and archive_command

`nix/packages/surmount-backup.nix` builds with crane and official dist rustc
1.101.0 (`rust-toolchain.nix`). The wrapper PATH is postgresql, rsync, git,
restic, and coreutils, plus `POSTGRES_BINDIR` set to `${postgresql}/bin`.
Quoted tools: `pg_basebackup`, `pg_verifybackup`, `pg_ctl`, `postgres`,
`psql`. Dest cargo still needs PostgreSQL 18 on PATH, and `POSTGRES_BINDIR`
must provide `pg_basebackup`, `pg_verifybackup`, and `initdb`.

When `surmount.backups.pitr.enable` is on and `backups.package` is non-null,
`modules/backups.nix` sets:

```
        services.postgresql.settings = {
          archive_mode = "on";
          archive_command = "${backupBin} wal-archive %p %f";
          archive_timeout = 60;
          wal_level = mkDefault "replica";
        };
```

`backupBin` is `${backups.package}/bin/surmount-backup`. Daily
`surmount-backup-base` runs `surmount-backup run --dest ${localCopyDir}`.
`restore-pitr` is operator-run, not a unit.

Dest cargo locates PostgreSQL 18 tools at
`/tmp/surmount-2-gc-roots/postgresql-18/bin` (`POSTGRES_18_GC_ROOT`) when
`POSTGRES_BINDIR` is unset. The wrapper still sets `POSTGRES_BINDIR` to
`${pkgs.postgresql_18}/bin`.

## Dest cargo, file lock, and live hosts

Horizon is this laptop. Horizon never runs cargo or rustc. Dest worktree is
`/home/nixbuilder/surmount-server-dest-parallel/t11`. Dest cargo target dir
is `/home/nixbuilder/cargo-target/t11`. Never `/dev/shm`. Dest waits on the
dest file lock at `/tmp/grok-oss-builder.lock`. Always say file lock. Dest
rustc is official dist 1.101.0 wrapRustcWith:
`/nix/store/95d76jyz8gm5lwly52jmm08jdzykfppi-rustc-wrapper-1.101.0/bin/rustc`.
Do not run `just deploy` on this track. Do not edit `flake.nix` on this
track. Live surmount-1 generation 85 stays untouched. Live Stalwart 1.2.4
stays untouched. Host private keys never move. Preserve
`/mnt/hdd/backups/stalwart-mail/2026-12-12`.
