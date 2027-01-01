# Unified backups and point-in-time recovery

This document is the T11 operator map for Heartwood and Git Bolt datastore
work. It does not deploy, it does not run restore on a live host, and it
does not retarget the historical Stalwart backup tree.

**Module:** [`modules/backups.nix`](../modules/backups.nix).
**Package:** `pkgs.surmount-backup` from
[`nix/packages/surmount-backup.nix`](../nix/packages/surmount-backup.nix).
**Crate:** `crates/surmount-backup` (this document does not edit that tree).
**Eval tests:** [`tests/backups-vm.nix`](../tests/backups-vm.nix).

Default off. Restic stays disabled until `surmount.backups.repository` and
`surmount.backups.passwordFile` are set. PITR is a separate opt-in:
`surmount.backups.pitr.enable`. Agents do not run `just deploy`. Live hosts
stay on their current generation until the operator signs a switch.

PostgreSQL continuous archiving:
[PostgreSQL 18 continuous archiving and PITR](https://www.postgresql.org/docs/18/continuous-archiving.html)
(accessed: 2026-12-26).

---

## 1. Two backup families (do not mix destinations)

**PostgreSQL PITR (this module, `surmount-backup`).** Continuous WAL
archive plus daily base backups. Destination defaults:

- WAL: `/var/lib/surmount-backup/wal`
- Unified copy: `/mnt/hdd/backups/surmount-unified`

Those paths are additive. They are not the historical Stalwart tree.

**Cold Stalwart store (`surmount-stalwart-cold-backup`).** A different
crate. It writes `/mnt/hdd/backups/stalwart-mail/live-store` while the
engine is stopped. Dated snapshots under
`/mnt/hdd/backups/stalwart-mail/` (including `2026-12-12`) stay on disk
as history. This module never uses that parent as a restic repository,
a WAL directory, a prune target, or a PITR destination. The Nix module
fails closed if an option points at that parent or a subdirectory.

Do not copy, prune, or restore into `/mnt/hdd/backups/stalwart-mail`.
Do not treat a green dest-eval as permission to rewrite that tree.

---

## 2. Backups are independent of replication

Replication copies the live cluster, including accidental deletion and
corruption, onto the other host. Backups keep independent history.

- PITR does not `After=` or `Requires=` a replica unit.
- WAL archive stays on when replication is off.
- `surmount.backups.pitr.enable` does not wait on a replica.
- Replication credentials, storage, and retention stay separate from
  backup credentials, storage, and retention.
- Live Carbonado garbage collection must not delete backup objects.

If you delete a row on the primary and that delete replicates, the WAL
archive and the restic snapshots still hold the earlier state. Restore
is how you get that state back. Failover is not restore.

---

## 3. archive_command argv

When `surmount.backups.pitr.enable` is true and
`surmount.backups.package` is set, the module writes PostgreSQL
settings:

```
archive_mode = on
archive_command = <store-path>/bin/surmount-backup wal-archive %p %f
archive_timeout = 60
wal_level = replica   (mkDefault; a higher HA setting wins)
```

The argv after the binary is exactly `wal-archive %p %f`. That matches
the crate constant `surmount-backup wal-archive %p %f`. `%p` is the
WAL file pathname. `%f` is the WAL file name only.

`surmount-backup wal-archive` copies WAL into
`/var/lib/surmount-backup/wal/`, fsyncs, copies into the unified local
tree, and returns success only after durable storage. An identical
existing file is success. A different file at the same name fails
closed.

The postgres unit environment passes `SURMOUNT_BACKUP_WAL_DIR` and
`SURMOUNT_BACKUP_LOCAL_COPY`. It does not set a replica flag. Archive
does not skip because a standby is missing.

---

## 4. Options (spec 8.3)

Existing restic options stay in [`modules/options.nix`](../modules/options.nix):
`enable`, `repository`, `passwordFile`, `paths`.

This module adds:

| Option | Default | Role |
|---|---|---|
| `surmount.backups.package` | `pkgs.surmount-backup` when the overlay exists, else null | `bin/surmount-backup` |
| `surmount.backups.localCopyDir` | `/mnt/hdd/backups/surmount-unified` | Independent PITR destination |
| `surmount.backups.verifySchedule` | `Sun *-*-* 04:00:00` | Weekly `surmount-backup verify` |
| `surmount.backups.carbonado.enable` | false | Include Carbonado staging in restic paths |
| `surmount.backups.pitr.enable` | false | WAL archive plus daily base backup |
| `surmount.backups.pitr.baseBackupSchedule` | `*-*-* 01:30:00` | Daily oneshot |
| `surmount.backups.pitr.walArchiveDir` | `/var/lib/surmount-backup/wal` | Local WAL archive |
| `surmount.backups.pitr.maxArchiveLagSeconds` | 300 | Alert if archive lag exceeds 5 minutes |
| `surmount.backups.pitr.resticRepo` | empty | Optional restic URL; empty uses `repository` |

Retention:

- PITR base backups: 14 daily, 8 weekly, 6 monthly, with WAL covering
  that range (`SURMOUNT_BACKUP_KEEP_DAILY=14` and the weekly/monthly
  pair).
- Restic snapshots stay 7 daily, 4 weekly, 6 monthly unless a later
  land consolidates that policy in writing.

Restic extra args exclude live PostgreSQL (`/var/lib/postgresql`) and
live Stalwart RocksDB (`${mailDataDir}/db`). Those stores are covered
by PITR and the cold Stalwart crate, not by a live file scan.

Disaster-recovery targets: RPO at most 5 minutes (alert when WAL
archive lag exceeds `maxArchiveLagSeconds`). RTO 2 hours, measured in
restore drills, not by hoping failover is enough.

---

## 5. Units

When PITR is wired:

- `surmount-backup-base.service` runs `surmount-backup run --dest`
  at the unified local copy. Timer `surmount-backup-base.timer`
  fires on `pitr.baseBackupSchedule`.
- `surmount-backup-verify.service` runs `surmount-backup verify --dest`
  on the same tree. Timer `surmount-backup-verify.timer` fires on
  `verifySchedule`.
- Both units `After=postgresql.service` only. They do not require a
  replica.
- Both units run as `postgres`, nice 19, idle I/O, so mail stays at
  nice -20.

`surmount-backup run` takes `pg_basebackup --format=tar --wal-method=stream
--checkpoint=fast --manifest-checksums=SHA256`, then `pg_verifybackup`,
plus the spec 8.2 coverage set (Heartwood bundles, Git Bolt, Splora
checkpoints, Vaultwarden, Carbonado backup copies, host-private-key
ciphertext). Weekly logical `pg_dump` is crate work, not a second Nix
timer.

---

## 6. Restore outline (operator-run)

This module never starts a restore and never overwrites the running
PostgreSQL data directory. Restore is a one-time drill on an empty
directory.

1. Choose a target time in RFC3339. That is the last moment you want
   replayed. Rows deleted after that time must come back.
2. Choose an empty destination directory. It must not be
   `/var/lib/postgresql`, must not be the live Stalwart data directory,
   and must not be `/mnt/hdd/backups/stalwart-mail` or anything under it.
3. Point `--base` at a verified base-backup directory under the unified
   tree, not at the historical Stalwart parent.
4. Run:

   ```
   surmount-backup restore-pitr --target-time <RFC3339> --dest <empty-dir> --base <base-dir>
   ```

   Optional: `--wal-dir /var/lib/surmount-backup/wal` if the environment
   does not already set `SURMOUNT_BACKUP_WAL_DIR`.
5. The command writes recovery settings into the new directory, including
   `restore_command = 'surmount-backup wal-restore %f %p'` and
   `recovery_target_time`. It refuses if `--dest` is the running data
   directory or is not empty.
6. Start PostgreSQL against that new directory in a disposable VM. Do
   not point the live mail engine at it.
7. Confirm application checks (mail rows, Heartwood `git fsck --full`,
   Splora checkpoint hash, Vaultwarden login, Carbonado object get).
8. Tear the drill down. Leave the historical Stalwart tree untouched.

`surmount-backup verify --dest <dir>` is the non-destructive check:
restic subset read, Carbonado sample, no plaintext canary in stored
objects, tamper fails closed.

---

## 7. Coverage (spec 8.2)

| Data | Method |
|---|---|
| PostgreSQL | PITR (WAL plus base backup) and weekly logical dump (crate) |
| Heartwood | `git bundle --all` per repository; restore must pass `git fsck --full` |
| Git Bolt | Same as Heartwood for each named repository |
| Splora | Checkpoint files, not a live RocksDB file copy |
| Vaultwarden | Database dump plus attachment objects |
| Carbonado | Encrypted backup copies; live GC must not delete them |
| Stalwart (pre-cutover RocksDB) | Cold backup crate; historical tree stays |
| Host private keys | Ciphertext only; never plaintext key files in the backup set |
| ACME PEMs and SOPS age | Ciphertext or sealed copies; never live private material as plaintext |
| Arti identities | Sealed copies; restore onto a replacement host is a later drill |

A backup that only copies mail and Surmount state directories is not
enough. `surmount-backup run` names every enabled store. Restic remains
the encrypted snapshot layer for the paths the module lists.

---

## 8. Fail-closed rules

- Any backup or prune destination equal to
  `/mnt/hdd/backups/stalwart-mail`, a subdirectory of that parent, or a
  path that is that tree, is refused.
- `restore-pitr` refuses to overwrite the running data directory.
- `wal-archive` treats a mismatched existing dest file as failure.
- Altered backup bytes fail `verify`.
- Horizon does not run cargo for this land. Dest cargo, if REG builds
  the crate, uses `CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t11`
  and never `/dev/shm`.
- Zero Python in the backup product.

---

## 9. Dest proof (parse and dest-eval; no live switch)

Copy the tree to dest, then dest-eval with an exclusive file lock.
Horizon does not run cargo.

SSH:

```
ssh -o BatchMode=yes -o IdentitiesOnly=yes -i /home/hunter/.ssh/surmount-nixbuilder nixbuilder@surmount-2
```

Rsync destination:

```
/home/nixbuilder/surmount-server-dest-parallel/t11/
```

File lock:

```
/home/nixbuilder/surmount-server-dest-parallel/t11/.dest-eval.lock
```

Dest-eval (instantiate named tokens, no rustc, no qemu):

```
cd /home/nixbuilder/surmount-server-dest-parallel/t11
flock /home/nixbuilder/surmount-server-dest-parallel/t11/.dest-eval.lock \
  nice -n 19 nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --impure --expr '
    let
      flake = builtins.getFlake "git+file:///home/nixbuilder/surmount-server-dest-parallel/t11";
    in (import /home/nixbuilder/surmount-server-dest-parallel/t11/tests/backups-vm.nix { inherit flake; }).ok
  '
```

Named tokens include `backup_archive_command_wal_archive`,
`backup_pitr_recovers_before_deletion`,
`backup_covers_every_enabled_store`,
`backup_splora_checkpoint_consistent`,
`backup_heartwood_restore_fsck`,
`backup_encrypted_and_tamper_detected`,
`backup_preserves_historical_stalwart`, and
`backup_independent_of_replication`.

A green dest-eval is not a deploy. Live surmount-1 and live Stalwart
stay on the current generation until the operator GPG-signs a commit
and runs the real switch.
