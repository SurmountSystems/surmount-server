# surmount-ha-dns registration (L2-2C / 2c-3)

This crate is not yet a workspace member. L2-REG is the only writer of
workspace `Cargo.toml`, `Cargo.lock`, and `flake.nix`. Apply the lines
below. Do not wait for a green dest cargo of sibling modules; the package
path is real.

## Crate path

`crates/surmount-ha-dns`

Binary name: `surmount-ha-dns`. Library name: `surmount_ha_dns`.

Control socket: `/run/surmount-ha-dns/control.sock`. Ingress calls DNS
through that local control interface. This crate does not depend on
ingress.

Private keys never leave the host. There is no `copy_private_key_to_peer`.
This crate publishes public TXT only. No live Namecheap. No tokens.

Named dest tests (do not rename):

- `certs_independent_dns01_per_host`
- `certs_private_keys_never_leave_host`
- `dkim_selectors_independent`
- `dns_update_is_idempotent`

Dest-eval file: `tests/ha-certificates-dns.nix`. Package file:
`nix/packages/surmount-ha-dns.nix`.

## Suggested workspace members line

Add to `[workspace] members`:

```
"crates/surmount-ha-dns",
```

Do not add this crate to `exclude`. After enrollment, L2-REG may convert
this crate manifest to workspace inheritance (`version.workspace = true`,
`edition.workspace = true`, `rust-version.workspace = true`,
`license.workspace = true`, `[lints] workspace = true`) and remove the
empty `[workspace]` table in this crate. Until enrollment, dest cargo is:

```
cargo test --manifest-path crates/surmount-ha-dns/Cargo.toml
```

When `crates/surmount-ha-contracts` exists, replace the local DNS types
in `src/types.rs` with a path dependency and re-exports. Field names
already match spec section 9.3. When `crates/surmount-dns-zone` exists,
the Hickory adapter in that crate implements `DnsSwitcher`; this daemon
keeps the in-memory switcher until that enrollment.

## Suggested flake package line

Until enrollment, the package file builds the crate directory as an
isolated crane src. After enrollment, L2-REG may switch it to
`cargoExtraArgs = "-p surmount-ha-dns"` against the repo root:

```
surmount-ha-dns = pkgs.callPackage ./nix/packages/surmount-ha-dns.nix {
  inherit craneLib pkgsRust;
};
```

Flake app:

```
surmount-ha-dns = {
  type = "app";
  program = "${self.packages.${system}.surmount-ha-dns}/bin/surmount-ha-dns";
};
```

Wave1 crate list (same shape as `surmount-rekey`):

```
{
  crate = "surmount-ha-dns";
  extraNative = [ ];
}
```

Flake check name from spec section 11:

```
ha-certificates-dns
```

Wire `tests/ha-certificates-dns.nix` into dest-eval-contracts. If
dest-eval-contracts lists package files, add
`nix/packages/surmount-ha-dns.nix`.

## NixOS module

2c-1 owns `modules/ha-certificates.nix`. Overlay
`pkgs.surmount-ha-dns` before `surmount.haCertificates.dns.enable = true`.
Do not put tokens, PEMs, or private keys in git or `/nix/store`.

## Secret path convention

Host-local only. Quoted strings, never Nix path literals of secret files.

This crate never reads private key bytes. It only names public TXT and
per-host path conventions that match 2c-1:

- TLS private: `/var/lib/surmount/secrets/ha/tls/<node>/`
- DKIM private: `/var/lib/surmount/secrets/ha/dkim/<node>/<selector>.pem`

`<node>` is `surmount-1` or `surmount-2`. Selectors are
`surmount-1-ed25519-1`, `surmount-1-rsa-1`, `surmount-2-ed25519-1`, and
`surmount-2-rsa-1`. Witness may serve the zone and has no TLS or DKIM
host keys.

CLI:

```
surmount-ha-dns [--control-sock PATH]
```

Default control socket is `/run/surmount-ha-dns/control.sock`.

## What L2-REG must wire

1. Workspace members line above.
2. Flake package, app, wave1 crate row, and check `ha-certificates-dns`.
3. dest-eval-contracts load of `tests/ha-certificates-dns.nix`.
4. Overlay the crane package onto `pkgs.surmount-ha-dns`.
5. Do not copy private keys between machines. Public DKIM TXT and ACME
   `_acme-challenge` TXT values are the only DNS payloads this crate
   publishes.

## Dest cargo proof

On surmount-2 as nixbuilder. Dest PATH rustc is 1.100.1 and cannot parse
`trim-paths`. Use official-dist cargo 1.101.0 plus wrapRustcWith rustc
1.101.0. `CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/2c` (never
`/dev/shm`). `CARGO_BUILD_JOBS` is half dest `nproc`, at most 80. `nice
-n 19`. Wait for the file lock on `/tmp/grok-oss-builder.lock` before
dest cargo.

```
CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/2c CARGO_BUILD_JOBS=<half dest nproc, at most 80> \
  cargo test --manifest-path crates/surmount-ha-dns/Cargo.toml \
  certs_independent_dns01_per_host certs_private_keys_never_leave_host \
  dkim_selectors_independent dns_update_is_idempotent
```
