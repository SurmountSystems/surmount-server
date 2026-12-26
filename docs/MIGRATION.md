# Mail migration: Synology MailPlus -> Stalwart

**Gated residual (2026-08-12):** this track does **not** start until the
DiskStation is reachable on the LAN (or the operator gives a reachability
path). Engine dual-sign register (Track A) should be sign-ready before a
test-account import. NAS stays read-only until counts look right.

Goal: **lossless recovery of message content** with Maildir as the source of
truth. We do **not** attempt binary compatibility with Synology's SQLite or
MailPlus internal databases.

Old Synology vhosts that come with the NAS cutover are **static HTML only**
(no PHP/Node leftovers). Serve them from apex/www only after UNDER
CONSTRUCTION is no longer the product page. Inventory hosts/paths when you
can see the NAS; do not invent a CMS.

## Priority order

1. **Primary:** nested Maildir trees (MailPlus local accounts)
2. **Secondary:** MBOX exports (if you have them)
3. **Last resort:** PST/OST via conversion tools (Outlook leftovers)
4. **Out of scope:** reverse-engineering MailPlus SQLite schemas

## Where MailPlus keeps Maildir

On a DiskStation (e.g. DS3018xs) the usual layout looks like:

```text
/volume1/MailPlus/Maildir/@local/<uid>/<uid>/Maildir/
  cur/
  new/
  tmp/
  .Sent/
  .Drafts/
  .INBOX.Archive/    # Maildir++ style nested folders
  ...
```

Exact volume name and path prefix vary (`/volume1`, `/volume2`, shared folder
rename). Find a directory that contains `cur/`, `new/`, and `tmp/`  -  that is
the Maildir root to import.

**AFP share (laptop GVFS, verified 2026-08-13):** share name `MailPlus`.
Mailbox trees are `MailPlus/@local/<uid>/<uid>/Maildir/{cur,new,tmp,.Sent,...}`.
The `/volume1/MailPlus/Maildir/` prefix is an on-box example, not the GVFS
share root. Documented URI (mDNS hostname default; IPv4 allowed at runtime):
`afp://hunter@DS1513.local/MailPlus` or
`afp://hunter@DS3018xs.local/MailPlus`. There are two NAS units. Units are
already configured. **DSM rename is optional. mDNS is optional.** Last-week
path is gio by operator IPv4. Pass `--afp-host` or `--uri` with that address
at runtime; do not paste office LAN IPv4 into this tree. Optional
laptop-private hint (never git): `~/.local/share/surmount/diskstation-afp-hosts`
(`DS1513=<afp-host>`). Discover which one answers on the laptop LAN with
`just diskstation-discover` (Avahi plus `getent hosts` on those `.local`
names; no IPv4 printed) is still available, not required. Discover the
live GVFS directory (`*host=<id-or-ip>*volume=MailPlus*` under
`/run/user/$UID/gvfs`). libc `readdir` of
non-empty `cur/` I/O-errors; copy with `gio list` and reconstruct `:2,`
(`just mailplus-copy-uid -- --host DS1513 <uid>`). Do **not** use bash
`[[ -d cur ]]` on AFP: a non-empty `cur/` I/O-errors and bash treats that
as "not a directory", which listed **0** mail. `gio list` is the listing
path even when `cur/` looks missing to libc. Canonicalize GVFS with
`readlink -f` (a symlink wrapper makes `gio list` of `cur/` return empty).
`--host` prefers the laptop-private hint leaf first (bounded `test -e`)
so a hung GVFS root glob does not stall the copy.

`<uid>` is the MailPlus / DSM-style numeric directory, not the email
local-part. Paths have no username and no address. Map uid to mailbox from
MailPlus admin, DSM users, or the living operator pin
(`~/.agents/surmount-server/operator-facts.md` on the operator machine).
Do not guess from mailbox size. Do not paste that roster into this public
tree. Distinct MailPlus accounts are separate User mailboxes until the
operator says otherwise. The same local-part on another domain is not an
alias of an existing mailbox unless the operator says so. IMAP username is
that mailbox's own address. Extra mail domains may exist locally before
public MX points here. Do not import a uid the operator did not name.
SQLite reverse-engineering remains out of scope.

Laptop mount (GNOME Secret Service, never put the password on argv).
Host ids are **DS1513** (5-bay) and **DS3018xs** (6-bay). One Secret Service
item per NAS. Passwords may differ. Do not assume which unit holds MailPlus.

```bash
just diskstation-discover
just secrets-prompt -- synology-afp --host DS1513 --secret-service --no-staging
just secrets-prompt -- synology-afp --host DS1513 --afp-host <IPv4-or-hostname> --secret-service --no-staging
just secrets-prompt -- synology-afp --host DS3018xs --secret-service --no-staging
just diskstation-afp-mount -- --host DS1513
just diskstation-afp-mount -- --host DS1513 --afp-host <IPv4-or-hostname>
just diskstation-afp-mount -- --host DS3018xs --uri afp://hunter@<IPv4-or-hostname>/MailPlus
just mailplus-copy-uid -- --host DS1513 <uid>
```

Use `--host` for the Secret Service label (DS1513 or DS3018xs), not as a
required mDNS name. One-time paste into `secrets-prompt` also stores GNOME
NetworkPassword (`protocol=afp`, `user=hunter`, `server` = host id and
`<id>.local`). `--afp-host` / `--uri` / hint may be IPv4 for the mount URI
only; IPv4 is never stored as NetworkPassword `server`. After a successful
mount, missing NetworkPassword is filled from the same lookup (never printed,
never on argv). After every store, paste buffers are wiped (empty stdin).
DSM rename is still optional.
Import only from the unit that has Jeff's Maildir after
you name the numeric uid from MailPlus or DSM admin. `secrets-install-host`
refuses `synology-afp` (laptop-only). Unmount that host:
`just diskstation-afp-mount -- --host DS1513 unmount`.

DSM Control Panel rename to **DS1513** / **DS3018xs** is optional (mDNS
convenience only). Do not write last-week office LAN IPv4 into git.

### Copying off the NAS

Prefer a consistent snapshot:

```bash
# On NAS or via rsync over SSH  -  example only
rsync -aH --numeric-ids \
  /volume1/MailPlus/Maildir/@local/ \
  backup-host:/data/mailplus-export/@local/
```

Stage on the new server (not auto-imported):

```bash
# On mail-vps (sample host name; use your real SSH host)
mkdir -p /var/lib/surmount/import/maildir
rsync -a backup-host:/data/mailplus-export/@local/ \
  /var/lib/surmount/import/maildir/
```

## Create the Stalwart account first

Import attaches messages to an existing account. Create the principal via:

- Stalwart admin UI (SSH tunnel to `http://127.0.0.1:8080`), or
- `stalwart-cli` directory/account commands for your Stalwart version

Use the final production address, e.g. `you@surmount.systems`.

## Attach npub for services portal login

IMAP import does not grant portal login. After the mailbox exists, an
Administrator signs into `https://services.<apex>/mail` and uses
**Grant console login**: mailbox address, paste bech32 `npub1...`, role
User (default) or Administrator, Save. Session-bound CSRF is required.
That writes `/var/lib/surmount/console/accounts.json` so the person can
log in with AuthMode nostr. After they sign in at
`https://services.<apex>/login` (NIP-07), they set **their own** IMAP
password on `/mail`. The boss can still set a password as support.
Directory listing may stay unavailable.
Do not paste real npubs into this tree. User npubs stay in the map, not
the host allowlist. Q-AUTH-1 is unchanged.

## Import with Vandelay (Stalwart 0.16)

Live `stalwart-cli` **1.0.14** is schema-driven JMAP admin only (`get`,
`query`, `create`, `update`, `delete`, `describe`, `apply`, `snapshot`).
It has **no** `import` subcommand. Do not run `stalwart-cli import messages`.
The engine binary `stalwart -i` imports a **Stalwart store dump**, not
Maildir.

Official Maildir++ path is **Vandelay** (pin `nix/packages/vandelay.nix`,
currently 1.0.14): local tree -> SQLite archive -> JMAP export.

See [Vandelay](https://github.com/stalwartlabs/vandelay) (accessed:
2026-08-13) and [Vandelay: the JMAP importer-exporter](https://stalw.art/blog/jmap-account-migration/)
(accessed: 2026-08-13). CLI overview (no import command):
[stalwart-cli](https://stalw.art/docs/management/cli/) (accessed: 2026-08-13).

This repo installs `vandelay` plus a wrapper:

```bash
# On the mail host, after the account exists and Maildir is staged.
# Token: STALWART_TOKEN or Domain B /var/lib/surmount/secrets/ui/stalwart-api-token
# JMAP: loopback http://127.0.0.1:8080  (/.well-known/jmap -> /jmap/session)
MAILDIR=/var/lib/surmount/import/maildir/1029/1029
surmount-mail-import-maildir hunter@surmount.systems \
  "$MAILDIR/Maildir"
# Other uids (after create User, not Admin):
#   1039 -> jeff@surmount.systems  --account-id d
#   1038 -> kyle@surmount.systems  --account-id e
#   1030 -> ian@surmount.systems   --account-id f
#   1033 -> baxter@baxterartworks.com --account-id g
#           (aliases bax@cryptoquick.com, baxter@surmount.systems)
# Hunter aliases (same Account id c; do not create mailboxes):
#   1040 / 1037 / 1024 / 1031 -> hunter@surmount.systems --account-id c
#   archives hunter_alias_<uid>.sqlite
```

Live JMAP session `apiUrl` is `https://mail.surmount.systems/jmap/`.
That hostname is **not** on the current certificate. Vandelay export
must use the same loopback session rewrite hunter 1029 used (serve a
rewritten session whose `apiUrl` is `http://127.0.0.1:8080/jmap/`, then
`STALWART_URL=http://127.0.0.1:18080`). Do not hit public HTTPS for
import. Pass `--account-id` (this engine's `query Account --where
emailAddress=` is unsupported).

Equivalent manual form (same token env as the wrapper):

```bash
export STALWART_URL="http://127.0.0.1:8080"
export VANDELAY_TOKEN="$STALWART_TOKEN"
MAILDIR=/var/lib/surmount/import/maildir/1029/1029

vandelay import maildir \
  "$MAILDIR/Maildir" \
  /var/lib/surmount/import/vandelay/hunter_surmount.systems.sqlite \
  --exclude 'All Mail'

# Live proof 2026-08-13: admin token Email/query works with Account id c
# (hunter). Session personal account is admin; pass --account-id, not the
# email as accountId.
vandelay export \
  --url "$STALWART_URL" \
  --auth-bearer \
  --account-id c \
  --objects mailbox,email \
  /var/lib/surmount/import/vandelay/hunter_surmount.systems.sqlite
```

Notes:

- **Maildir++** (`.`-prefixed folders) is what Vandelay `import maildir` reads.
- Default wrapper exclude is `All Mail` (MailPlus `.All Mail` Gmail catch-all).
- Re-runs are **convergent** in Vandelay (safe to resume). Still take a
  Stalwart data backup before the first large export. Exporting a small
  archive into hunter rematches the existing mailbox (Email/query pages
  of 500). Live 2026-08-20 alias exports took about 15-20 minutes of
  rematch each. Uid **1024** dest 325 matched mail already in hunter
  (JMAP `created=0 skipped=325`); uids **1040** / **1037** / **1031**
  created 3+1+1. Inbox `totalEmails` 88912 -> 88917.
- Import is **operator-started**. Nothing in activationScripts mutates mail.
- The wrapper is on PATH after deploy. Hermetic test:
  crate tests for `surmount-mail-import-maildir`.

## Verification checklist

- [ ] Message counts roughly match MailPlus (allow small deltas for junk)
- [ ] Spot-check threads with attachments and HTML
- [ ] Sent / Drafts / custom folders present
- [ ] IMAP login from Evolution (mail hostname 993 / 465, full address,
      Let's Encrypt, Normal password)
- [ ] Send a test message out and receive a reply (after DNS/SPF/DKIM)

## Secondary formats

### MBOX

If you only have `.mbox` files:

Convert `.mbox` to Maildir on a workstation (or use Vandelay
`import takeout` on a directory of `.mbox` files), then export to JMAP
the same way as Maildir. Do not call `stalwart-cli import`.

### PST

Convert with `readpst` / `libpst` to mbox or Maildir on a workstation, then
import the result. Do not install GUI-only converters on the mail VPS.

## What we deliberately skip

- Binary restore of Synology PostgreSQL/SQLite MailPlus DBs into Stalwart
- Perfect preservation of MailPlus-only metadata (labels that never landed
  in Maildir flags/keywords)
- Automatic cutover MX flip before import verification

## Cutover sequence (recommended)

1. Lower DNS TTLs (24-48h ahead).
2. Build the sample host (`#mail-vps`); get TLS, auth, and a test account working.
3. rsync Maildir; import into Stalwart; verify.
4. Final rsync + incremental import (or brief dual-receive window).
5. Flip MX / SPF / DKIM / DMARC (see `docs/DNS.md`).
6. Keep NAS read-only for a retention window, then decommission.

## Rollback

- Keep NAS online read-only until you trust the new host.
- restic backups of `/var/lib/stalwart-mail` once production mail lands
  (`surmount.backups`).
- MX can point back to the old host if it still accepts mail (plan this
  before decommission).
## Stalwart 0.16 to 1.x store migration (operator 2026-12-12)

The live store (`/var/lib/stalwart-mail/db`, RocksDB) was written by 0.16 and
Stalwart 1.x refuses it. `stalwart-migrate` copies it into a new, empty v1
RocksDB. The backend stays RocksDB. Pins: server 1.2.4, `stalwart-migrate`
1.1.0 (`nix/packages/stalwart-mail.nix`, `nix/packages/stalwart-migrate.nix`).
`modules/stalwart-store-migrate.nix` is the switch: with
`surmount.stalwartStoreMigrate.cutover` false (default) nothing about the live
0.16.27 service changes.

### Rehearsal 2026-12-12 (on a copy of the cold backup 20261212T204837Z)

| Step | Result |
|------|--------|
| `prepare --non-interactive` (Nov 22 `answers.toml`) | 3922 objects, 3911 to write, 12 dropped, 60 warnings, 0 errors, no open questions, 4 s |
| `run` (full copy, live-safe incremental mode) | 10 accounts, 646,660 emails, 459,328 blobs (19.8 GB), 646,752 objects, 2 errors, 397 s wall |
| `verify` (1% sample plus changed) | 10 accounts, 2 mismatches, both the 2 errors below |
| `run --final --yes --allow-errors --verify-full` | status ok, 89 s (30 s of that is the check that the source is quiet), 0 unexplained mismatches |
| Booted 1.2.4 on a copy of the migrated store (network namespace, no outside network) | opens the store, runs "Configuration migrated from version 0 to 1", same listeners as live (25, 465, 993, 995, 4190, 127.0.0.1:8080), Journal and Log tracers present |

The 2 errors are `x:SpamTrainingSample` ids `326436163946693120` and
`328665458161344000`: the blob is already missing in the 0.16 store, so the
sample cannot be copied. They are spam classifier training samples, not mail.
`stalwart-migrate` 1.1.0 still reports them as errors (the 1.0.9 change covers
only expired samples), so the final run needs `--allow-errors` and
`surmount.stalwartStoreMigrate.acceptSkippedObjects` records that the report
was read.

21 settings objects are unreadable in the 0.16 store and are not migrated:
`Log`, `MtaDeliverySchedule`, `MtaExtensions`, 4 `MtaHook`, 2
`MtaOutboundStrategy`, `MtaStageAuth`, 2 `MtaStageConnect`, 7 `OidcProvider`,
`ReportSettings`, `WebHook`. They sit in the 0.16 store but the 0.16.27 engine
already ignores them. The `WebHook` id in the "Registry read error" log line is
the Log tracer stored under a WebHook id (its payload is the `/var/log/stalwart`
path and `stalwart.log` prefix), not a real webhook: 1.x has no WebHook object
after migration and a working Log tracer.

### What lives in Nix and what lives in the registry

| Item | Where | Fix |
|------|-------|-----|
| Which engine runs, which store path | Nix (`modules/stalwart-store-migrate.nix`) | `cutover` |
| `/var/lib/stalwart-mail` mode | Nix (`StateDirectoryMode = "0750"`) | deploy |
| `/var/log/stalwart` for the Log tracer | Nix (`LogsDirectory`, `logRetention` age cleanup) | deploy |
| Log and Journal tracers | registry (migrated, present in 1.x) | none |
| Outbound `report` delivery schedule (DMARC and TLS reports: "Strategy not found") | registry; missing after migration | `nix/stalwart/report-delivery-schedule.ndjson` via `stalwart-cli apply` after cutover |
| OIDC providers, MTA hooks, stage and extension objects | registry; not migrated | recreate only if something used them (nothing in this repo does) |

### Cutover runbook (each step needs the operator's go)

Steps 1 through 4 are done. Stalwart 1.2.4 is live on surmount-1
(`system-84-link`). Cut over 2026-12-12 19:08:34 MST. Steps 5 and 6 are
Stage 4 post-cutover procedure. They are not claimed done. Live apply is a
parallel contract.

1. Done. Fresh cold backup of `/var/lib/stalwart-mail` (stop, `cp -a`, start,
   `SHA256SUMS`), as on 2026-12-12.
2. Done. On surmount-1, `stalwart-migrate prepare` then `run` into
   `/var/lib/stalwart-mail/db-v1` with `--owner <stalwart-mail uid:gid>`. Live
   mail keeps running; `--max-ops-per-sec` limits the read load. Repeat `run`
   as often as wanted. It is incremental.
3. Done. `systemctl stop stalwart-mail`, then `stalwart-migrate run --final
   --yes --allow-errors` and `verify`. Only the unexplained-mismatch count must
   be 0.
4. Done. Set `cutover = true`, `acceptSkippedObjects = true`,
   `updateRolePermissions = true` in the host profile, `just deploy-dry-run`,
   `just deploy`. The switch starts 1.2.4 on `db-v1`. Check `journalctl -u
   stalwart-mail`, the listeners, and that the search index rebuild progresses.
   1.2.4 is live on surmount-1 (`system-84-link`). Cut over 2026-12-12
   19:08:34 MST.
5. Stage 4 post-cutover procedure (not claimed done; live apply is a parallel
   contract). Apply `/etc/surmount/stalwart/report-delivery-schedule.ndjson`
   and `/etc/surmount/stalwart/allowed-ip-google-mail.ndjson` with
   `stalwart-cli apply` after `--dry-run`. Then `stalwart-cli create
   Action/ReloadSettings`. Clear quoted Gmail `209.85.*` `BlockedIp` auto-bans.
   Pin Application `resourceUrl` to `file:///etc/surmount/stalwart/webui.zip`.
   Then `stalwart-cli create Action/UpdateApps`. Do not run an extra
   `systemctl restart` of `stalwart-mail`.
6. Stage 4 post-cutover procedure (not claimed done; live apply is a parallel
   contract). Remove `updateRolePermissions` from
   `hosts/mail-vps/configuration.nix`. The Operator GPG-signs on HB-1. The
   Agent runs `just deploy-dry-run`. The Operator runs `just deploy` (that
   deploy is the single `stalwart-mail` restart). After that restart, check
   `journalctl -u stalwart-mail --since <post-deploy-restart-ts>` and
   `/var/log/stalwart/stalwart.log.<UTC-date>` for zero `smtp.id-not-found` /
   report strategy warnings, zero `209.85.*` `security.ip-blocked`, and zero
   GitHub `webui.zip` fetches.
7. Keep `/var/lib/stalwart-mail/db` (0.16) and the 2026-12-12 cold backup
   until the operator confirms 1.x. Rollback before users depend on 1.x:
   previous NixOS generation (it still runs 0.16.27 on the untouched `db`).
   After that, `stalwart-migrate rollback` copies a v1 store into a new 0.16
   store.

Users sign in again for OAuth clients, and CalDAV, CardDAV and WebDAV clients
fetch their data once more.

## Stalwart 1.3.0+ / 1.3.2 first start (role permissions)

The live mail server still runs Stalwart 1.2.4. The repository pin for
`stalwart-mail-v1` is 1.3.2. Upgrading that live server is a separate
operator decision. `surmount.stalwartStoreMigrate.cutover` stays true.
Do not delete, replace, or reimport the live Stalwart data directory.

A first start of 1.3.0 or newer (including the 1.3.2 pin) may need
`STALWART_UPDATE_ROLE_PERMISSIONS=true` so default roles pick up
permissions added after those roles were created. Upstream 1.3.0 adds
permissions for booking pages, meeting polls, and video providers.
Restart once with that environment variable, then remove it. See
[Stalwart v1.3.0](https://github.com/stalwartlabs/stalwart/releases/tag/v1.3.0)
(accessed: 2026-12-26) and
[Default roles on upgraded servers](https://stalw.art/docs/auth/authorization/permissions/)
(accessed: 2026-12-26).

This tree already maps that variable through Nix option
`surmount.stalwartStoreMigrate.updateRolePermissions` in
`modules/stalwart-store-migrate.nix`. When the option is true, and only
with cutover, the `stalwart-mail` unit environment sets
`STALWART_UPDATE_ROLE_PERMISSIONS=true`. The option default is false.
`hosts/mail-vps/configuration.nix` does not set it true. This change
does not turn it on.

After that one successful first start of 1.3.2, set the option back to
false, or omit it so the default applies. Do not leave it on. The engine
cannot tell a permission that is missing because the role predates it
from one an administrator removed on purpose.

The 0.16 to 1.x cutover runbook above used the same option for the 1.2.4
first start. A later jump to 1.3.2 is a second one-time start, not a
reason to keep the option true.

## Stalwart cold backup dest (extra disk)

The default dest for `surmount-stalwart-cold-backup` is the scoped
subdirectory `/mnt/hdd/backups/stalwart-mail/live-store`. The parent
`/mnt/hdd/backups/stalwart-mail` is refused by preflight. Historical
2026-12-12 backup entries stay: the rehearsal on a copy of the cold
backup `20261212T204837Z`, cutover runbook step 1 (stop, `cp -a`, start,
`SHA256SUMS`), and step 7 (keep that 2026-12-12 cold backup). Preflight
runs before `systemctl stop`. This docs change does not run the tool
against live mail.

Live surmount-1 is NixOS generation 85. Live Stalwart is 1.2.4. The tool
is Rust. There is no Python path. The tool does not switch or delete
NixOS generations. It does not delete the live
`/var/lib/stalwart-mail/db` tree as a migrate.

The extra-disk copy is `rsync -a --delete` onto that scoped dest, then
`SHA256SUMS`. Scoping the dest keeps `--delete` off the parent, so the
2026-12-12 trees under `/mnt/hdd/backups/stalwart-mail` are not wiped.
