# T6 Heartwood 7.2 registrations for T13

Workspace members already listed:

- `crates/surmount-stalwart-ops`
- `crates/surmount-mail-import`

New packaged operator bin: `surmount-stalwart-ops` (`pg-migrate sanitize`, `blob-copy`).

Named tests: `tests/heartwood_72.rs`

- `stalwart_pg_options_render`
- `stalwart_export_import_lossless`
- `stalwart_migration_strips_private_keys`
- `stalwart_dkim_selects_local_host`
- `stalwart_read_replica_no_enterprise`
- `stalwart_keep_failover`
- `stalwart_carbonado_blob_roundtrip`
- `stalwart_blob_key_missing_fails_closed`
- `stalwart_blob_key_empty_fails_closed`

This crate does not set `surmount.stalwartStoreMigrate.postgresCutover`. Cutover stays owned outside this write set. Tools refuse `/var/lib/stalwart-mail/db` and do not run a live migrate.

Carbonado `subspace_t` bodies are encrypted with in-crate HMAC-SHA256 CTR (`blob_aead.rs`). Key: env `SURMOUNT_STALWART_BLOB_KEY` (unset or empty fails closed). Tests set that env or pass `TEST_BLOB_KEY` explicitly. `encryptionAtRest` on bootstrap Admin Account is Enabled. `render_blob_store(Carbonado)` includes encryption algorithm `hmac-sha256-ctr`.

Dest cargo (T6):

- dest file lock: `/tmp/grok-oss-builder.lock`
- `CARGO_TARGET_DIR=/home/nixbuilder/cargo-target/t6` (never `/dev/shm`)
- dest copy: `/home/nixbuilder/surmount-server-dest-parallel/t6`
- wrap rustc 1.101.0
