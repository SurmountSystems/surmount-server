# 2b HA bootstrap and production-disk (L2-REG)

This file is the 2b registration source for L2-REG. It does not enroll
itself. L2-REG copies the owned crate files into the living flake and
CLI wiring. Horizon never ran cargo or rustc for this land.

## Owned files (this land)

These four files already existed. This land kept them and did not rewrite
them from scratch.

1. `crates/surmount-deploy-host/src/ha_bootstrap.rs`
2. `crates/surmount-deploy-host/src/production_disk.rs`
3. `crates/surmount-deploy-host/tests/ha_bootstrap.rs`
4. `crates/surmount-deploy-host/tests/production_disk.rs`

Edits in this land:

1. `journal_to_json` now collects into `serde_json::Map<String, serde_json::Value>` so the crate lib compiles on rustc 1.101.0. The DNS merge collect is `Vec<DnsRecord>`. The concurrent DNS-01 test collect is `Vec<&str>`.
2. The production-disk integration test imports `ProductionDiskIo` so `FakeProductionDiskIo::exists` is in scope.

`crates/surmount-deploy-host/INTEGRATION-2b.md` is this file.

## Dest cargo (quoted)

Dest is surmount-2. Dest copy is
`/home/nixbuilder/surmount-server-dest-parallel/2b`. Cargo target is
`CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/2b` (never `/dev/shm`).
The dest file lock is `/tmp/grok-oss-builder.lock`. Command:

```
flock /tmp/grok-oss-builder.lock nice -n 19 cargo test -p surmount-deploy-host --test ha_bootstrap --test production_disk
```

Toolchain on dest (not dest PATH 1.100.1):

```
rustc 1.101.0 (4fe83d837 2026-12-22)
cargo 1.101.0 (6b5fa4792 2026-12-16)
```

Quoted dest results:

```
test result: ok. 19 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: ok. 11 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
EXIT:0
```

The named `--test` targets excluded DRY-A floor tests
(`surmount_2_rustc_floor`, `surmount_2_rustc_floor_build_graph`). This
land did not rerun 2b-1 dest tests or 2b-2 dest eval.

The crate lib printed 132 unused warnings because `ha_bootstrap` and
`production_disk` are private modules. Those warnings did not fail dest
cargo. The ha_bootstrap integration test printed 8 unused warnings. The
production_disk integration test printed 1 unused warning
(`allocated_bytes` on `ProductionDiskIo`).

## DRY-A forbidden files (not edited)

This land did not edit these paths:

1. `crates/surmount-deploy-host/src/lib.rs`
2. `crates/surmount-deploy-host/src/blue_green.rs`
3. `crates/surmount-deploy-host/src/deploy_pipeline.rs`
4. `crates/surmount-deploy-host/src/args.rs`
5. `crates/surmount-deploy-host/src/run.rs`
6. `crates/surmount-deploy-host/src/deploy_surmount_2.rs`
7. `crates/surmount-deploy-host/tests/surmount_2_rustc_floor_build_graph.rs`
8. `modules/**`
9. `tests/ha-resources.nix`

## Leftovers for L2-REG

1. `run.rs` still does not dispatch `ha-bootstrap` or `production-disk` in this land, because this land must not edit `run.rs`. The 132 lib unused warnings stay until that wiring lands.
2. `modules/default.nix` still does not import `modules/ha-resources.nix`. That leftover belongs to 2b-2 / L2-REG, not this land.
3. Dest cargo uses scaled fake I/O. It does not create or format a live 300 GiB image. Live provision stays operator-owned `just deploy`.
4. The dest-green collect turbofish and `ProductionDiskIo` import sit in the working tree on already-indexed files. This land `git add --` only this new untracked path. L2-REG should stage the dest-green `.rs` edits if the index must match dest cargo.
5. Agents must not run `just deploy`. Live hosts stay untouched.
