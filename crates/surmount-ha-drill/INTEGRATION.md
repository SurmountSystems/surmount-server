# surmount-ha-drill registration (L2-4 / L2-REG)

This crate is not yet a workspace member. L2-REG is the only writer of
workspace `Cargo.toml`, `Cargo.lock`, and `flake.nix`. Apply the lines
below. Do not wait for sibling modules. The package path is real.

## Crate path

`crates/surmount-ha-drill`

Binary name: `surmount-ha-drill`. Library name: `surmount_ha_drill`.

Rust QEMU driver. Zero Python. No `testScript`. No NixOS python driver.
No `testers.nixosTest`. Disposable drill VMs only. Not live surmount-1.
Not live surmount-2.

Named dest tests (do not rename):

- `drill_primary_crash`
- `drill_fence_before_promote`
- `drill_zero_lost_acknowledged_writes`
- `drill_zero_dual_writers`
- `drill_blue_green_drain`
- `drill_keys_never_copied_between_vms`
- `drill_splora_rpc_unreachable_on_onion`

Dest-eval file: `tests/ha-failover/default.nix` (already landed; do not
edit it from this crate). Package file:
`nix/packages/surmount-ha-drill.nix`.

In-process is the default. Set `SURMOUNT_HA_DRILL_QEMU=1` only when the
check supplies kernel, initrd, qcow2 disks, kvm, and qemu-kvm. Missing
VMs must fail closed. Do not fake a green QEMU trace from the in-process
cluster.

## Suggested workspace members line

Add to `[workspace] members`:

```
"crates/surmount-ha-drill",
```

Do not add this crate to `exclude`. After enrollment, L2-REG may convert
this crate manifest to workspace inheritance (`version.workspace = true`,
`edition.workspace = true`, `rust-version.workspace = true`,
`license.workspace = true`, `[lints] workspace = true`) and remove the
empty `[workspace]` table in this crate. Until enrollment, dest cargo is:

```
cargo test --manifest-path crates/surmount-ha-drill/Cargo.toml \
  --test named_drills
```

When `crates/surmount-ha-contracts` exists, replace the local types in
`src/types.rs` with a path dependency. Field names already match the
frozen contracts.

## Suggested flake package line

Until enrollment, the package file builds the crate directory as an
isolated crane src (same shape as `nix/packages/surmount-ha-dns.nix`).
After enrollment, L2-REG may switch it to
`cargoExtraArgs = "-p surmount-ha-drill"` against the repo root:

```
surmount-ha-drill = pkgs.callPackage ./nix/packages/surmount-ha-drill.nix {
  inherit craneLib pkgsRust;
};
```

Flake app:

```
ha-failover-drill = {
  type = "app";
  program = "${self.packages.${system}.surmount-ha-drill}/bin/surmount-ha-drill";
};
```

Wave1 crate list (same shape as `surmount-rekey`):

```
{
  crate = "surmount-ha-drill";
  extraNative = [ ];
}
```

If dest-eval-contracts lists package files, add
`nix/packages/surmount-ha-drill.nix`.

## Flake check `ha-failover-drill`

Spec section 11 name: `checks.x86_64-linux.ha-failover-drill`.

Do **not** wire this check through `testers.nixosTest`,
`make-test-python`, `pythonTestDriver`, `nixos/lib/testing`, or a
`testScript`. Those are Python drivers. This check must run the Rust
binary from `pkgs.surmount-ha-drill`.

Dest-eval instantiate of `tests/ha-failover/default.nix` already proves
four nodes, QMP/monitor/serial/disks/network, no Python needles, named
drills, not live hosts, keys never copied, Splora RPC not on onion.
Import that file for dest-eval. Do not add a Python `vmTest`.

Suggested check shape (Rust driver, no Python):

```
ha-failover-drill = pkgs.runCommand "ha-failover-drill" {
  nativeBuildInputs = [ self.packages.${system}.surmount-ha-drill ];
} ''
  surmount-ha-drill run-all
  mkdir -p "$out"
  echo ok > "$out/in-process"
'';
```

When L2-REG realizes disposable `system.build.vm` artifacts for the four
guests in `tests/ha-failover/nodes.nix`, set:

```
SURMOUNT_HA_DRILL_QEMU=1
SURMOUNT_HA_DRILL_WORKDIR
SURMOUNT_HA_DRILL_SOCKDIR
SURMOUNT_HA_DRILL_KERNEL
SURMOUNT_HA_DRILL_INITRD
SURMOUNT_HA_DRILL_QEMU_BIN   # qemu_kvm
```

and require `/dev/kvm`. Do not share 9p. Do not copy host private keys
into the guests. Guest agent is `surmount-ha-drill guest-agent` on
`/dev/virtio-ports/org.surmount.ha-drill`, test VMs only.

A separate non-hermetic check `ha-failover-live-onion` reports separately.
The hermetic check must not claim to have verified the public Tor network.

## What L2-REG must wire

1. Workspace members line above.
2. Flake package, app `ha-failover-drill`, wave1 crate row, and check
   `ha-failover-drill`.
3. dest-eval-contracts already may load `tests/ha-failover/default.nix`.
   Keep that instantiate. Do not replace it with `testers.nixosTest`.
4. Overlay the crane package onto `pkgs.surmount-ha-drill`.
5. Do not copy private keys between machines or VMs. Do not add Python
   to the check closure.

## Dest cargo proof

On surmount-2 as nixbuilder. Dest PATH rustc is 1.100.1 and cannot parse
`trim-paths`. Use official-dist cargo 1.101.0 plus wrapRustcWith rustc
1.101.0. `CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/4` (never
`/dev/shm`). `CARGO_BUILD_JOBS` is half dest `nproc`, at most 80. `nice
-n 19`. Wait for the file lock on `/tmp/grok-oss-builder.lock` before
dest cargo.

```
CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/4 CARGO_BUILD_JOBS=<half dest nproc, at most 80> \
  cargo test --manifest-path crates/surmount-ha-drill/Cargo.toml \
  --test named_drills
```
