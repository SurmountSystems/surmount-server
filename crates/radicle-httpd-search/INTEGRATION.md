# T4 radicle-httpd search registration (this repo)

This crate is T4 PostgreSQL FTS for radicle-httpd. L2-REG enrolls it.
T4 does not edit workspace `Cargo.toml`, `Cargo.lock`, `flake.nix`,
`modules/default.nix`, or `tests/dest-eval-contracts.nix`.

T4 this-repo files (this land):

1. `nix/packages/radicle-httpd.nix`
2. `modules/radicle-httpd.nix`
3. `crates/radicle-httpd-search/**` (this crate)
4. `tests/radicle-httpd-search.nix`
5. `crates/radicle-httpd-search/INTEGRATION.md` (this file)

`SurmountSystems/radicle-explorer` is not on this machine. Skip
explorer edits until that checkout exists. Spec 5.1 revision is
`4b1b4b043a7089aac1fe08bc88142228fb48b7e9`.

Search is PostgreSQL generated `tsvector` plus GIN. Public queries
filter `visibility = 'public'`. Do not add a second search daemon.

## Module consumes the httpd package

`surmount.radicleHttpd.package` defaults to `pkgs.surmount-radicle-httpd`
(stand-in until L2-REG enrolls `nix/packages/radicle-httpd.nix`). The
unit ExecStart is `${package}/bin/radicle-httpd --listen unix:${socket}`.
Git on PATH is `surmount.radicleHttpd.git` (`pkgs.surmount-git` after T5
/ L2-REG). `searchBackend` is the enum `postgresql-fts` only.

Default off. Independent of `surmount.enable`.

User `surmount-radicle-httpd`. Socket
`/run/surmount-radicle-httpd/http.sock` mode `0660`. Read-only
`/var/lib/surmount-heartwood/storage`. Do not grant `keys/` or `node/`.
Database URL is a host EnvironmentFile, never a store path.

## Named tests (do not rename)

- `heartwood_search_hides_private_rows` (spec 5.6 SEARCH)
- `heartwood_search_no_meilisearch`
- `heartwood_search_pg_fts`
- `heartwood_httpd_socket_and_user`

Eval-only file: `tests/radicle-httpd-search.nix`. Dest cargo named test
`heartwood_search_hides_private_rows` is this crate against real
PostgreSQL 18.

## Dest paths and file lock

Dest worktree: `/home/nixbuilder/surmount-server-dest-parallel/t4/`
Dest cargo target: `CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t4`
Never `/dev/shm`. Horizon never runs cargo. Dest cargo uses the dest
file lock `/tmp/grok-oss-builder.lock`. Always say file lock. Do not
start a second dest cargo on this tree without that file lock. Agents
must not run `just deploy`. Live hosts stay untouched. Host private
keys never move.

Isolated dest cargo until enrollment:

```
ssh -o BatchMode=yes -o IdentitiesOnly=yes -i /home/hunter/.ssh/surmount-nixbuilder nixbuilder@surmount-2
cd /home/nixbuilder/surmount-server-dest-parallel/t4/crates/radicle-httpd-search
CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t4 cargo test
```

Rust 1.101.0. `CARGO_BUILD_JOBS` is 40 (half of dest `nproc` 80).
`nice -n 19`. Idle ionice. Real PostgreSQL 18 `initdb` and `postgres`
on PATH.

After L2-REG enrollment, dest cargo is `cargo test -p radicle-httpd-search`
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
    ((import /home/nixbuilder/surmount-server-dest-parallel/t4/tests/radicle-httpd-search.nix)
      { inherit pkgs lib; }).ok
'
```

## L2-REG leftover (exact imports)

T4 must not edit these files. T13 adds:

1. In `modules/default.nix` `imports`: `./radicle-httpd.nix`
2. In `nix/surmount-2-nixos-modules.nix`: `../modules/radicle-httpd.nix`
3. In `flake.nix` / overlay: `pkgs.surmount-radicle-httpd` from
   `nix/packages/radicle-httpd.nix` (explorer rev
   `4b1b4b043a7089aac1fe08bc88142228fb48b7e9`, wrapRustcWith 1.101.0,
   searchBackend `postgresql-fts`)
4. In `tests/dest-eval-contracts.nix`: import
   `tests/radicle-httpd-search.nix` and require named tokens
   `heartwood_search_hides_private_rows`,
   `heartwood_search_pg_fts`
5. In workspace `Cargo.toml`: member `crates/radicle-httpd-search`
