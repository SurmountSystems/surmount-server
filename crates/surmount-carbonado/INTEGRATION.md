# surmount-carbonado integration pins

This crate is a standalone package under `crates/surmount-carbonado`.
It is not yet a workspace member. L2-REG must add it.

## Workspace member (L2-REG)

1. Add `"crates/surmount-carbonado"` to root `Cargo.toml` `[workspace.members]`.
2. Do not add `[lints] workspace = true` until this crate is a member.
3. Add the git sources below to `deny.toml` `[sources].allow-git` if the
   Cargo.toml git lines remain.
4. Run dest `cargo generate-lockfile` / the workspace lock update from dest
   rustc 1.101.0. Horizon must not run cargo.

Dest cargo today:

```
cargo test --manifest-path crates/surmount-carbonado/Cargo.toml
```

or, from this directory, `cargo test`. After the workspace member lands,
`cargo test -p surmount-carbonado` is the product command.

## Flake input pins

| Input | URL | rev | Version |
| --- | --- | --- | --- |
| carbonado | https://github.com/SurmountSystems/carbonado | 9f3746ca5f37451fbaff52aadff90863d143530b | 0.7.2 |
| carbonado-node | https://github.com/SurmountSystems/carbonado-node | 698fcd7e3582bf008da57c86d678d964593ab519 | 0.1.0 |

This crate's `Cargo.toml` fetches carbonado from
https://github.com/SurmountSystems/carbonado at that same rev. crates.io
max_stable in the 0.7 track was 0.7.1; do not depend on crates.io 0.7.2.
This crate's `Cargo.lock` source for `carbonado` must be
`git+https://github.com/SurmountSystems/carbonado.git` at that rev.
Do not lock `https://github.com/bitmask-stack/carbonado`.

This crate does not cargo-depend on carbonado-node 0.1.0 (that crate pins
carbonado 0.3.3 and nostr). The Nix module consumes the flake input.
`CarbonadoNode` here is the Surmount two-host replication wrapper around
Carbonado 0.7.2.

Features for the Carbonado library: `default-features = false`, enable
`backend-rust`, `parallel`, and `pqc`. Do not enable `cli` or `ots` for
this crate.

Live writes use zstd level 3. Archival backups use level 20. Always pass
an explicit level.

## Host keys

Per-object 32-byte content keys are sealed independently to each host
public key (ML-KEM-768 + X25519, HKDF-SHA-512, ChaCha20-Poly1305). Host
private keys never leave the host. This crate has no API that copies a
host private key onto the replication wire. The daemon never writes host
private keys.
