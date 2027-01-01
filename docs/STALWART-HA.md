# Stalwart HA: PostgreSQL plus Keep

This document is the T6 Keep land for Heartwood and Git Bolt datastore work.
It does not migrate the live mail store and it does not deploy to mail-vps.

## What runs where

PostgreSQL 18 HA is the transactional store for Stalwart once
`surmount.stalwartStoreMigrate.postgresCutover` is true. Keep is the
in-memory store and cluster coordinator. Carbonado is the object layer for
large blobs. Keep does not replace PostgreSQL and does not open the live
RocksDB directory.

Live Stalwart on mail-vps remains 1.2.4. The repository cutover-target
package is Stalwart 1.3.2 (`pkgs.stalwart-mail-v1`).
`surmount.stalwartStoreMigrate.cutover` stays true for the 0.16-to-1.x
engine switch. That switch is not a Keep migration and it is not a
PostgreSQL cutover. The live 1.2.4 store is not migrated by this land.
Do not point Keep, Stalwart 1.3.2, or a PostgreSQL backend at that live
directory.

## Keep names (spec 7.2)

Stalwart `InMemoryStore` is `Keep`. Stalwart `Coordinator` is `Default`.
Apply the in-memory Keep object first, then Default, as upstream requires.
`clusterDiscovery` is false. There is no shared cluster secret. Mutual TLS
uses per-host raw public keys. Nodes use forwarded connections.

Typed client options live on `services.stalwart.keep` (declared in
`modules/stalwart-service.nix`; `modules/stalwart-keep.nix` consumes
them and does not re-declare):

- `enable`
- `hosts` (default `127.0.0.1:7000`)
- `keyFile` (`/var/lib/surmount/secrets/stalwart/keep-node.key`)
- `serverPublicKeysFile` (`/etc/surmount/stalwart/keep-servers.pem`)

The Keep daemon is `surmount.stalwartKeep.enable` (default false). Secrets
are host paths. They are never committed and never copied into `/nix/store`.
Keep is ephemeral. It is not the authority for write ownership. Durable
Sieve/KV that Stalwart currently stores in the in-memory store belongs
in PostgreSQL in the fork. Run a Keep instance on each host through the
T2 inter-node link. Do not bind a public Keep address.

On failover, discard old Keep state, force both Stalwart nodes to clear
caches, and rebuild locks under the new database-primary epoch. Keep's
default `--start` is `rejoin`. After discarding state, start with
`--start bootstrap`. This land does not wipe Keep state or flip that
flag. The fork grants locks only from the Keep instance on the current
database-primary epoch.

## Package pin

`nix/packages/stalwart-keep.nix` pins `SurmountSystems/stalwart-keep` as
the fork URL. Until that fork exists, dest-eval uses the upstream URL and
rev `stalwartlabs/keep` `v1.0.2`
(`56d31d9f1ff84450a7cef588e4ae170ff279a7c0`). This track does not git
commit a fork. T13 overlays `pkgs.stalwart-keep` and imports
`modules/stalwart-keep.nix`.

## Dest proof commands

INTEGRATION for L2-REG is not a tree path in the spec. It lives at
`/home/hunter/.agents/reports/t6-INTEGRATION.md`.

Copy the tree to dest, then dest-eval with an exclusive file lock. Horizon
does not run cargo. Dest cargo, if REG later builds the crate, uses file
lock `/tmp/grok-oss-builder.lock`,
`CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t6`, and never `/dev/shm`.

SSH:

```
ssh -o BatchMode=yes -o IdentitiesOnly=yes -i /home/hunter/.ssh/surmount-nixbuilder nixbuilder@surmount-2
```

Rsync destination:

```
/home/nixbuilder/surmount-server-dest-parallel/t6/
```

File lock:

```
/home/nixbuilder/surmount-server-dest-parallel/t6/.dest-eval.lock
```

Dest cargo file lock (REG crate builds only, not this dest-eval):

```
/tmp/grok-oss-builder.lock
```

Dest-eval (parse module and pin, no cargo):

```
cd /home/nixbuilder/surmount-server-dest-parallel/t6
flock /home/nixbuilder/surmount-server-dest-parallel/t6/.dest-eval.lock \
  nice -n 19 nix-instantiate --option builders '' --option max-jobs 0 --option cores 0 --parse modules/stalwart-keep.nix
flock /home/nixbuilder/surmount-server-dest-parallel/t6/.dest-eval.lock \
  nice -n 19 nix-instantiate --option builders '' --option max-jobs 0 --option cores 0 --parse nix/packages/stalwart-keep.nix
flock /home/nixbuilder/surmount-server-dest-parallel/t6/.dest-eval.lock \
  nice -n 19 nix --option builders '' --option max-jobs 0 --option cores 0 eval --raw --impure --expr 'let p = import ./nix/packages/stalwart-keep.nix {}; in p.surmountUrl + " " + p.rev + " " + p.binary'
```

Green pin stdout:

```
https://github.com/SurmountSystems/stalwart-keep v1.0.2 keep
```

Do not deploy. Do not touch live 1.2.4.
