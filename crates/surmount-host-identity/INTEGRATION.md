# surmount-host-identity registration (L2-2C / 2c-1)

This crate is not yet a workspace member. L2-REG is the only writer of
workspace `Cargo.toml`, `Cargo.lock`, and `flake.nix`. Apply the lines
below. Do not wait for a green dest cargo of sibling modules; the package
path is real.

## Crate path

`crates/surmount-host-identity`

Binary name: `surmount-host-identity`. Library name: `surmount_host_identity`.

## Public API

```
generate_host_identity(&HostIdentityConfig, &mut dyn Dns01TxtPublisher) -> Result<GeneratedIdentity, IdentityError>
persist_identity(&HostIdentityConfig, &GeneratedIdentity) -> Result<(), IdentityError>
peer_public_bundle(&HostPublicIdentity) -> Result<PeerPublicBundle, IdentityError>
share_with_peer_host(&HostPrivateStore) -> Result<Vec<u8>, IdentityError>
```

`share_with_peer_host` always returns `IdentityError::Forbidden`. A successful
return of private key bytes is a contract failure
(`certs_private_keys_never_leave_host`). There is no copy-key-to-peer API.

`Dns01TxtPublisher` is the 2c-2 adapter trait: add and remove TXT by value,
never by name-only. This crate does not call Namecheap and does not embed
API tokens.

Named unit tests (do not rename):

- `certs_private_keys_never_leave_host`
- `certs_independent_dns01_per_host`
- `dkim_selectors_independent`

## Suggested workspace members line

Add to `[workspace] members`:

```
"crates/surmount-host-identity",
```

Do not add this crate to `exclude`. After enrollment, L2-REG may convert
this crate manifest to workspace inheritance (`version.workspace = true`,
`edition.workspace = true`, `rust-version.workspace = true`,
`license.workspace = true`, `[lints] workspace = true`), remove the empty
`[workspace]` table in this crate, and add `base64`, `clap`,
`ed25519-dalek`, `getrandom`, `rand`, `rcgen`, `rsa`, `serde`,
`serde_json`, and `sha2` under `[workspace.dependencies]` if those keys
are not already present. Until enrollment, this crate pins those versions
itself and keeps an empty `[workspace]` table so dest
`cargo test --manifest-path crates/surmount-host-identity/Cargo.toml`
does not attach to the parent workspace.

## Suggested flake package line

Next to `surmount-ha-dns`. Until enrollment, the package file builds the
crate directory as an isolated crane src (same shape as
`nix/packages/surmount-ha-dns.nix`). After enrollment, L2-REG may switch
it to `cargoExtraArgs = "-p surmount-host-identity"` against the repo root:

```
surmount-host-identity = pkgs.callPackage ./nix/packages/surmount-host-identity.nix {
  inherit craneLib pkgsRust;
};
```

Flake app:

```
surmount-host-identity = {
  type = "app";
  program = "${self.packages.${system}.surmount-host-identity}/bin/surmount-host-identity";
};
```

Wave1 crate list (same shape as `surmount-rekey`):

```
{
  crate = "surmount-host-identity";
  extraNative = [ ];
}
```

If dest-eval-contracts lists package files, add
`nix/packages/surmount-host-identity.nix`.

## NixOS module

`modules/ha-certificates.nix` defines `surmount.haCertificates`. L2-REG
must import that file from `modules/default.nix` and from
`nix/surmount-2-nixos-modules.nix`. Overlay `pkgs.surmount-host-identity`
before a host sets `surmount.haCertificates.enable = true`. Overlay
`pkgs.surmount-ha-dns` before `surmount.haCertificates.dns.enable = true`.
Do not put tokens, PEMs, or private keys in git or `/nix/store`.

## Secret path convention

Host-local only. Quoted strings, never Nix path literals of secret files.

Root: `/var/lib/surmount/secrets/ha`

- TLS edge private: `/var/lib/surmount/secrets/ha/tls/<node>/edge-key.pem`
- TLS mail private: `/var/lib/surmount/secrets/ha/tls/<node>/mail-key.pem`
- TLS public certs: `edge-cert.pem` and `mail-cert.pem` in that same directory
- Public snapshot: `/var/lib/surmount/secrets/ha/tls/<node>/public.json`
- ACME account key: `/var/lib/surmount/secrets/ha/acme/<node>/account-key.pem`
- DKIM private: `/var/lib/surmount/secrets/ha/dkim/<node>/<selector>.pem`
- DKIM public TXT: `/var/lib/surmount/secrets/ha/dkim/<node>/<selector>.txt`
- DNSSEC signing keys: `/var/lib/surmount/secrets/ha/dnssec/<node>/`

`<node>` is `surmount-1`, `surmount-2`, or `surmount-witness`. Signing
selectors are `<node>-ed25519-1` and `<node>-rsa-1`. Legacy public
selectors `stalwart` and `stalwart-rsa` stay verify-only. Do not copy
legacy private keys.

CLI:

```
surmount-host-identity generate --node surmount-1 --secrets-root /var/lib/surmount/secrets/ha
surmount-host-identity export-public --node surmount-1 --secrets-root /var/lib/surmount/secrets/ha
```

`export-public` reads `public.json` only. It does not load private keys.

## What L2-REG must wire

1. Workspace members line above.
2. Flake package, app, and wave1 crate row.
3. Import `modules/ha-certificates.nix` on mail-vps and surmount-2.
4. Overlay the crane package onto `pkgs.surmount-host-identity`.
5. Do not copy private keys between machines. Public DKIM TXT and public
   certificates may be published through 2c-2 / 2c-3.

## Dest cargo proof

On surmount-2 as nixbuilder. Dest PATH rustc is 1.100.1 and cannot parse
`trim-paths`. Use official-dist cargo 1.101.0 plus wrapRustcWith rustc
1.101.0. `CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/2c` (never
`/dev/shm`). `CARGO_BUILD_JOBS` is half dest `nproc`, at most 80. `nice
-n 19`. Exclusive file lock on
`/home/nixbuilder/surmount-server-dest-parallel/2c/.dest-eval.lock`.

```
CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/2c CARGO_BUILD_JOBS=<half dest nproc, at most 80> \
  cargo test --manifest-path crates/surmount-host-identity/Cargo.toml \
  certs_private_keys_never_leave_host certs_independent_dns01_per_host dkim_selectors_independent
```
