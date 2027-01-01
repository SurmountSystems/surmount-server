# surmount-heartwood-ops registration (HB-1 T3)

This crate is T3 host ops in this repository. It is not the Heartwood
fork. L2-REG enrolls this package. T3 does not edit workspace
`Cargo.toml`, `Cargo.lock`, or `flake.nix`.

## T3 this-repo crate versus the Heartwood fork

| Tree | Path | Owns |
| --- | --- | --- |
| This repository | `crates/surmount-heartwood-ops` | `init-key`, `check-key-file`, `import-sqlite`, `rebuild-metadata`, `restore`, deployment policy (`allowPrivateRepos` default false), ALPN name `SURMOUNT-RAD/2`, reject version-1 and plaintext downgrade |
| Heartwood fork | `SurmountSystems/heartwood` (horizon checkout `/home/hunter/Projects/surmount/forks/heartwood`, dest checkout `/home/nixbuilder/forks/heartwood`) | rustls mutual TLS 1.3 handshake, client authentication, protocol crate tests |

This crate does not implement rustls. Mutual TLS 1.3 with ALPN
`SURMOUNT-RAD/2` lives in the fork. Handshake version is that ALPN
(`SECURE_PROTOCOL_VERSION = 2`). Gossip frame `PROTOCOL_VERSION` in
the Heartwood fork stays 1 (`rad\x01`). Those integers are not the
same field. Policy tests here check that plaintext, handshake version
1, and any other ALPN are rejected, and that private inventory is
withheld unless `allowPrivateRepos` is true and the peer is
authenticated and allowlisted.

Per-host Radicle keys are never copied. Each seed generates its own
key at `/var/lib/surmount-heartwood/keys/radicle` (mode 0600) through
`surmount-heartwood-ops init-key`. Tests use tempfile. Live host keys
are never read or written.

## allowPrivateRepos default false

`TransportPolicy::default().allow_private_repos` is false. JSON `{}`
deserializes to false (`serde rename = "allowPrivateRepos"`). Named
test `allow_private_repos_default_false` is that contract. T13 may set
the Nix option true only when the Heartwood package carries the
passing transport-test marker. This crate still refuses private
seeding unless the secure protocol is built in.

Named tests (do not rename):

- `private_repo_requires_authenticated_allowlist`
- `allow_private_repos_default_false`
- `init_key_writes_0600_and_does_not_copy_a_second_host_key`
- `check_key_file_accepts_init_key_and_rejects_missing`
- `handshake_alpn_is_v2_gossip_frame_stays_1`

## Mutual TLS 1.3 and ALPN SURMOUNT-RAD/2

Required ALPN is `SURMOUNT-RAD/2`. Handshake version 2 is the only
accepted handshake version. Handshake version 1 is rejected. Plaintext
is rejected. There is no downgrade path. rustls and the handshake live
in the fork. Gossip frames stay `PROTOCOL_VERSION = 1`. This crate
stores the ALPN string and fail-closed policy only.

## T4 leftover: constructor `radicle::surmount_store::open_from_profile`

T4 storage is not done. The agreed constructor is
`radicle::surmount_store::open_from_profile()`. T4 lands that
constructor. This crate does not call it. PostgreSQL metadata, Keep,
and Carbonado Git archive are T4. `import-sqlite` is a one-shot
offline SQLite reader and does not write PostgreSQL.
`rebuild-metadata` lists bare repos under `storage/<rid>` and does
not write a COB index. `restore` creates a bare Git repository and
runs `git fsck --full` (stubbed if git is missing). Durable object
fetch is T4.

Do not claim T4 storage is done because this crate exists.

## Dest cargo (T3)

Dest is surmount-2. Dest working tree:

`/home/nixbuilder/surmount-server-dest-parallel/t3`

Crate on dest:

`/home/nixbuilder/surmount-server-dest-parallel/t3/crates/surmount-heartwood-ops`

Cargo target (never `/dev/shm`):

`CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t3`

Dest file lock:

`/tmp/grok-oss-builder.lock`

Always say file lock. Do not use the Unix lock one-word name in
operator-facing prose. Hold that dest file lock around dest cargo.
Horizon never runs cargo or rustc. Agents must not run `just deploy`.
Live hosts stay untouched. Per-host Radicle keys are never copied.

Isolated dest cargo until enrollment:

```
ssh -o BatchMode=yes -o IdentitiesOnly=yes -i /home/hunter/.ssh/surmount-nixbuilder nixbuilder@surmount-2
cd /home/nixbuilder/surmount-server-dest-parallel/t3/crates/surmount-heartwood-ops
CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t3 cargo test
```

Rust 1.101.0. Official-dist cargo and rustc-wrapper on dest (quoted
in `/home/hunter/.agents/reports/l3-t3-ops.md`). `CARGO_BUILD_JOBS`
is 40 (half of dest `nproc` 80). `nice -n 19`. Idle ionice.

After L2-REG enrollment, dest cargo is `cargo test -p surmount-heartwood-ops`
from the dest tree root with the same `CARGO_TARGET_DIR` and the same
dest file lock.

## Workspace member leftover

Root `Cargo.toml` `[workspace].members` does not list
`crates/surmount-heartwood-ops`. This crate keeps an empty
`[workspace]` table so dest `cargo test` in the crate directory does
not attach to the parent workspace. That isolated table is correct
until L2-REG enrolls the crate.

L2-REG must:

1. Add `"crates/surmount-heartwood-ops"` to root `Cargo.toml`
   `[workspace].members`.
2. Remove the empty `[workspace]` table from this crate manifest.
3. Optionally inherit workspace `version`, `edition`, `rust-version`,
   `license`, and `[lints] workspace = true` after membership.
4. Update the workspace lock on dest rustc 1.101.0. Horizon must not
   run cargo.
5. Do not add this crate to `[workspace].exclude`.

Until those edits land, `cargo test -p surmount-heartwood-ops` from
the repo root is not the product command.

## Public CLI

Binary `surmount-heartwood-ops`. Library `surmount_heartwood_ops`.

```
surmount-heartwood-ops init-key [--path PATH] [--force]
surmount-heartwood-ops check-key-file [--path PATH]
surmount-heartwood-ops import-sqlite --source DIR
surmount-heartwood-ops rebuild-metadata [--storage DIR]
surmount-heartwood-ops restore --rid RID --manifest ID [--dest DIR]
```

`--from-host` is accepted only so the CLI can refuse it.
`OpsError::NeverCopyPerHostKeys` is that refusal. Default init-key
path is `/var/lib/surmount-heartwood/keys/radicle`. Tests pass a
tempfile.

Zero Python. No handwritten C. No rustls in this crate.
