# surmount-ha-contracts registration (L2-0 / 0a)

Crate path: `crates/surmount-ha-contracts`. Library name:
`surmount_ha_contracts`. There is no binary.

This crate is frozen HA types only (spec section 3). Zero Python. Edition
2024. rust-version 1.101.0. License Unlicense. Workspace inheritance is
already on the crate manifest. 0a added the workspace members line:

```
"crates/surmount-ha-contracts",
```

Do not add this crate to `exclude`. Do not add a second crates.io
dependency. serde is a runtime workspace dep. serde_json is a
dev-dependency from `[workspace.dependencies]` for round-trip tests.
There is no flake package, app, or dest-eval file yet. 0b enrolls those.

## Frozen types (exact names)

`NodeId`, `SlotColor`, `Epoch`, `FenceToken`, `HaPhase`, `RouteTable`,
`SignedEnvelope`, `OnionDirectoryBundle`, `ProbeSample`, `TrustStore`.

Nested field types from the same spec listing, not extra invented names:
`RouteEntry` (inside `RouteTable.routes`) and `QuorumCertificate` (inside
`OnionDirectoryBundle.certificate`, added in spec section 3).

`TrustStore` lives in `src/signing.rs` and is re-exported at the crate
root. Sign and verify functions are not in this land: they need
`ed25519-dalek` as a workspace dependency.

Private keys never live in these types. `TrustStore.keys` holds base64
Ed25519 public keys only.

Named unit tests (do not rename):

- `construct_each_frozen_type`
- `shared_contracts_roundtrip`
- `node_id_and_phase_wire_strings`
- `structs_reject_unknown_fields`

Dest cargo after enrollment:

```
cargo test -p surmount-ha-contracts
```

Until dest has this member, dest cargo is:

```
cargo test --manifest-path crates/surmount-ha-contracts/Cargo.toml
```

That isolated form only works if the crate manifest has an empty
`[workspace]` table. This land uses workspace inheritance instead.

## Suggested flake package line (0b)

No crane package file is in this crate. After enrollment, 0b may add a
wave1 crate row (same shape as `surmount-rekey`) so `wave1CrateLanded`
sees `src/lib.rs`:

```
{
  crate = "surmount-ha-contracts";
  extraNative = [ ];
}
```

Suggested package:

```
surmount-ha-contracts = craneLib.buildPackage (commonArgs // {
  pname = "surmount-ha-contracts";
  cargoExtraArgs = "-p surmount-ha-contracts";
  doCheck = false;
});
```

There is no flake app. Spec section 11 names `cargo test -p
surmount-ha-contracts`. There is no dest-eval-contracts file for this
crate. Do not invent `tests/ha-contracts.nix` unless 0b needs a dest-eval
row.

## Dest cargo proof

On surmount-2 as nixbuilder. Dest PATH rustc is 1.100.1 and cannot parse
`trim-paths` on this crate's parent workspace profile. Use official-dist
cargo 1.101.0 plus wrapRustcWith rustc 1.101.0.
`CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/reg` (never `/dev/shm`).
`CARGO_BUILD_JOBS` is half dest `nproc`, at most 80. `nice -n 19`. Wait
for the file lock on `/tmp/grok-oss-builder.lock` before dest cargo.
Work tree: `/home/nixbuilder/surmount-server-dest-parallel/reg`.

## What L2-REG / 0b must wire

1. Keep the workspace members line above (0a already wrote it on horizon).
2. Flake package and wave1 crate row if dest 80-core ci should build this
   crate. Dest 80-core gates wait until other writers land.
3. Do not copy private keys between machines.
4. Sibling crates (`surmount-ha-dns`, `surmount-onion-keys`,
   `surmount-ingress-router`, management-ui discovery) replace local
   section 3 copies with a path dependency on this crate after enrollment.
