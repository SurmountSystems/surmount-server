# T2 host-keys registration (this crate)

This crate is T2 local host-key provisioning. L2-REG enrolls it. T2
does not edit workspace `Cargo.toml`, `Cargo.lock`, `flake.nix`,
`modules/default.nix`, or `tests/dest-eval-contracts.nix`.

T2 this-repo files (this land):

1. `crates/surmount-host-keys/**` (this crate)
2. `nix/packages/surmount-host-keys.nix`
3. `crates/surmount-host-keys/INTEGRATION.md` (this file)

Already on disk from T2 Nix (this land does not re-edit them unless a
named dest miss requires a crate change):

1. `modules/host-keys.nix`
2. `docs/PG-HA.md` section 7
3. `tests/pg-ha-vm.nix` eval token `host_keys_idempotent_and_local`

Do not edit `crates/surmount-host-identity`. Do not copy per-host keys.
Dest tests use throwaway temp directories only. Host private keys never
move.

## Module consumes the package

`surmount.hostKeys.package` defaults to an unwired stand-in until
L2-REG enrolls `pkgs.surmount-host-keys` from
`nix/packages/surmount-host-keys.nix`. The oneshot ExecStart is
`${package}/bin/surmount-host-keys ensure --config /etc/surmount/host-keys.json`.

CLI (spec 4.5 and module aliases):

1. `ensure --config` creates missing keys and never overwrites
2. `public --name` / `show-public --name` prints public hex only
3. `rotate --name` / `rotate-online --name` keeps previous public

Default off. Independent of `surmount.enable`.

## Named tests (do not rename)

- `host_keys_idempotent_and_local` (spec 4.6)

Eval-only file: `tests/pg-ha-vm.nix` (Nix token of the same name). Dest
cargo named tests are this crate against throwaway dest temp keys.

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
cd /home/nixbuilder/surmount-server-dest-parallel/t2/crates/surmount-host-keys
CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t2 cargo test -p surmount-host-keys
```

Rust 1.101.0. If PATH rustc is 1.100.1, use a Nix store rustc 1.101.0.
`CARGO_BUILD_JOBS` is 40 (half of dest `nproc` 80). `nice -n 19`. Idle
ionice.

After L2-REG enrollment, dest cargo is `cargo test -p surmount-host-keys`
from the dest tree root with the same `CARGO_TARGET_DIR` and the same
dest file lock.

## L2-REG leftover (exact imports)

T2 must not edit these files. T13 / L2-REG adds:

1. In workspace `Cargo.toml`: member `crates/surmount-host-keys`
2. In `flake.nix` / overlay: `pkgs.surmount-host-keys` from
   `nix/packages/surmount-host-keys.nix` (wrapRustcWith 1.101.0)
3. In `modules/host-keys.nix`: default package `pkgs.surmount-host-keys`
   (already documented as L2-REG)
4. In `tests/dest-eval-contracts.nix`: keep the existing
   `host_keys_idempotent_and_local` token from `tests/pg-ha-vm.nix`
