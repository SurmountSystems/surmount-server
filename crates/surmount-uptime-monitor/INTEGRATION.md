# T7 HA status wiring leftover (this crate)

This crate is Track 3 uptime probes, sample store, and alerts.
This land does not edit `crates/management-ui/src/main.rs`.
T7 must call `start_ha_status` from `main.rs`.

Public API (L2-3 3c implements this in `crates/management-ui/src/status.rs`):

```
pub fn start_ha_status(config: &crate::config::AppConfig) -> tokio::task::JoinHandle<()>;
```

T7 leftover, exact call site:

1. In `crates/management-ui/src/main.rs`, spawn
   `crate::status::start_ha_status(&config)` on the Tokio runtime.
   Do not query the HA database synchronously on each page request.
   This track does not edit `main.rs`.

L3 3-2 this-repo files (this land):

1. `crates/surmount-uptime-monitor/src/store.rs` (already landed; epoch required)
2. `crates/surmount-uptime-monitor/src/alerts.rs` (already landed)
3. `crates/surmount-uptime-monitor/tests/store.rs` (named test `uptime_epoch_in_samples`)
4. `crates/surmount-uptime-monitor/INTEGRATION.md` (this file)
5. `nix/packages/surmount-uptime-monitor.nix`
6. `modules/uptime-monitor.nix`

Not this land: `Cargo.toml`, `src/lib.rs`, `src/probes.rs`,
`crates/management-ui/src/status.rs`, `tests/ha-uptime.nix`,
`crates/surmount-uptime-monitor/src/main.rs`,
`crates/management-ui/src/onion_discovery.rs`, `flake.nix`,
`modules/default.nix`.

`surmount.uptime.enable` defaults to false. This file does not
enable live hosts. Independent of `surmount.enable`.

## Named tests (do not rename)

- `uptime_epoch_in_samples` (HA epoch and active slot on every stored sample)
- `uptime_store_replays_spool_idempotently`
- `uptime_alerts_deduplicate_across_two_channels`

Dest cargo named test for this land is `uptime_epoch_in_samples`.

## Dest paths and file lock

Dest worktree: `/home/nixbuilder/surmount-server-dest-parallel/3/`
Dest cargo target: `CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/3`
Never `/dev/shm`. Horizon never runs cargo. Dest cargo uses the dest
file lock `/tmp/grok-oss-builder.lock`. Always say file lock. Do not
start a second dest cargo on this tree without that file lock. Agents
must not run `just deploy`. Live hosts stay untouched. Host private
keys never move.

Named dest cargo (after the dest file lock):

```
ssh -o BatchMode=yes -o IdentitiesOnly=yes -i /home/hunter/.ssh/surmount-nixbuilder nixbuilder@surmount-2
cd /home/nixbuilder/surmount-server-dest-parallel/3
CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/3
# dest file lock /tmp/grok-oss-builder.lock then dest cargo
flock /tmp/grok-oss-builder.lock nice -n 19 ionice -c 3 \
  cargo test -p surmount-uptime-monitor --test store -- uptime_epoch_in_samples
```

Rust 1.101.0. `CARGO_BUILD_JOBS` is 40 (half of dest `nproc` 80).
`nice -n 19`. Idle ionice. Two positional cargo TESTNAME args without
`--` are invalid on this cargo.

## L2-0 leftover (exact imports)

This land does not edit these files. L2-0 adds:

1. In `modules/default.nix` `imports`: `./uptime-monitor.nix`
2. In `nix/surmount-2-nixos-modules.nix`: `../modules/uptime-monitor.nix`
3. In `flake.nix` / overlay: `pkgs.surmount-uptime-monitor` from
   `nix/packages/surmount-uptime-monitor.nix` (workspace member,
   `cargoExtraArgs = "-p surmount-uptime-monitor"`, wrapRustcWith 1.101.0)
4. Host enable stays off until the operator turns `surmount.uptime.enable`
   on from private host-local. This land does not enable live hosts.

L2-3 3d owns `tests/ha-uptime.nix` and `src/main.rs`. L2-3 3c owns
`crates/management-ui/src/status.rs`.
