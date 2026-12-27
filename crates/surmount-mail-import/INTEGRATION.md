# T6 Heartwood 7.2 registrations for T13

Workspace member already listed: `crates/surmount-mail-import`.

Named tests: `tests/heartwood_72.rs`

- `never_stalwart_cli_import`
- `maildir_fixture_lossless`
- `blob_import_postgres_then_carbonado`
- `refuse_live_db`

Maildir++ import uses Vandelay. `stalwart-cli import` stays forbidden. Blobs import into PostgreSQL first, then Carbonado. This crate does not set postgres cutover and does not open `/var/lib/stalwart-mail/db`.

This crate does not copy blob bytes. HMAC-SHA256 CTR encryption of Carbonado `subspace_t` bodies is owned by `surmount-stalwart-ops` (`blob_aead`, env `SURMOUNT_STALWART_BLOB_KEY`). No extra crates.io deps.

Dest cargo (T6):

- dest file lock: `/tmp/grok-oss-builder.lock`
- `CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t6` (never `/dev/shm`)
- dest copy: `/home/nixbuilder/surmount-server-dest-parallel/t6`
- wrap rustc 1.101.0
