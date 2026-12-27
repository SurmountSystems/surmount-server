# surmount-onion-keys registration (L2-1B / 1b-3)

This crate is not yet a workspace member. L2-REG is the only writer of
`Cargo.toml` (workspace root), `Cargo.lock`, and `flake.nix`. Apply the
lines below. Do not wait for a green dest cargo of sibling modules; the
package path is real.

## Workspace root Cargo.toml

Add to `[workspace] members`:

```
"crates/surmount-onion-keys",
```

Do not add this crate to `exclude`. After enrollment, L2-REG may convert
this crate manifest to workspace inheritance (`version.workspace = true`,
`edition.workspace = true`, `rust-version.workspace = true`,
`license.workspace = true`). This crate already has `[lints] workspace
= true` and no empty `[workspace]` table. Until enrollment, dest proof
is `cargo test -p surmount-onion-keys` from the dest workspace root.
Isolated `cd crates/surmount-onion-keys && cargo test` stays red because
this crate is not a member and `surmount-ha-contracts` uses
`version.workspace`.

## flake.nix packages

Next to `surmount-rekey`. Until enrollment, the package file builds the
crate directory as an isolated crane src (same shape as
`nix/packages/surmount-ha-dns.nix`). After enrollment, L2-REG may switch
it to `cargoExtraArgs = "-p surmount-onion-keys"` against the repo root:

```
surmount-onion-keys = pkgs.callPackage ./nix/packages/surmount-onion-keys.nix {
  inherit craneLib pkgsRust;
};
```

## flake.nix apps

```
surmount-onion-keys = {
  type = "app";
  program = "${self.packages.${system}.surmount-onion-keys}/bin/surmount-onion-keys";
};
```

## flake.nix checks.ci / wave1 crate tests

Add to the wave1 crate list (same shape as `surmount-rekey`):

```
{
  crate = "surmount-onion-keys";
  extraNative = [ ];
}
```

`wave1CrateLanded` already treats `src/lib.rs` or `src/main.rs` as landed.

## dest-eval-contracts

If dest-eval-contracts lists package files, add
`nix/packages/surmount-onion-keys.nix`.

## Frozen APIs this crate exposes

This crate implements identity/keystore and directory publication; spec
section 3 types come from surmount-ha-contracts. That crate is on disk.
Spec section 3 copies (`SignedEnvelope`, `OnionDirectoryBundle`,
`QuorumCertificate`, `NodeId`, `Epoch`, envelope constants) are
re-exported from it. Onion-only types stay in `src/types.rs`. Do not
copy private keys into these types.

1b-1 (`identity.rs`, `keystore.rs`, `migrate.rs`) must implement:

- `ensure_identity(&ServiceKeyConfig) -> Result<PublicIdentity, KeyError>`
- `verify_identity(&ServiceKeyConfig) -> Result<PublicIdentity, KeyError>`
- `migrate_local(&ServiceKeyConfig) -> Result<PublicIdentity, KeyError>`

1b-2 (`directory.rs`, `client_auth.rs`) must implement:

- `publish_node(&DirectoryConfig, &PublicIdentitySet) -> Result<SignedEnvelope, KeyError>`
- `merge_directory(&DirectoryConfig, &[SignedEnvelope], &QuorumCertificate) -> Result<OnionDirectoryBundle, KeyError>`
- `client_init(&ClientAuthConfig) -> Result<ClientPublicKey, KeyError>`
- `client_verify(&ClientAuthConfig) -> Result<ClientPublicKey, KeyError>`

`PublicIdentity.restricted` and `OnionRecord.restricted` mark services
that public publication must omit. `KeyError` fail-closed variants
(`ConfigMissing`, `IdentityMissing`, `IdentityCorrupt`,
`IdentityMismatch`, `WrongPermission`, `RestrictedDiscoveryEmpty`) map to
process exit 78 (`EX_CONFIG`).

## Dest cargo proof

On surmount-2 as nixbuilder. Dest PATH rustc is 1.100.1 and cannot parse
`trim-paths`. Use official-dist cargo 1.101.0 plus wrapRustcWith rustc
1.101.0. `CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/1b` (never
`/dev/shm`). `CARGO_BUILD_JOBS` is half dest `nproc`, at most 80. `nice
-n 19`. Exclusive file lock on
`/home/nixbuilder/surmount-server-dest-parallel/1b/.dest-eval.lock`.

```
CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/1b CARGO_BUILD_JOBS=<half dest nproc, at most 80> cargo test -p surmount-onion-keys
```

If dest workspace members omit this crate, run:

```
cd crates/surmount-onion-keys && CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/1b cargo test
```

Named tests from spec 9.3 (1b-1 and 1b-2 own the bodies):

- `onion_init_creates_local_ed25519_identity_once`
- `onion_missing_expected_identity_fails_closed`
- `onion_local_migration_preserves_address`
- `onion_public_directory_excludes_restricted_services`
- `onion_directory_signature_and_epoch_verified`
- `onion_client_keys_remain_on_originating_host`

1b-3 crate tests (do not rename these to the spec names above):

- `signed_envelope_roundtrip`
- `signed_envelope_rejects_unknown_field`
- `node_id_serde_wire_names`
- `public_identity_set_public_identities_omit_restricted`
- `key_error_identity_miss_is_ex_config`
- `service_key_config_existing_requires_expected_onion`
- `supervise_status_json_omits_private_markers`
- `cli_help_lists_init_verify_publish_migrate`
- `cli_missing_config_exits_78`
- `cli_existing_without_expected_onion_exits_78`
