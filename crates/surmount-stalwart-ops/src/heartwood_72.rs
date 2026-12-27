//! Heartwood spec 7.2 names owned by `surmount-stalwart-ops`.
//!
//! Fixture dumps only. Never opens `/var/lib/stalwart-mail/db`.

/// Named 7.2 crate contracts this crate must keep.
pub const HEARTWOOD_72_OPS_CONTRACTS: &[&str] = &[
    "stalwart_pg_options_render",
    "stalwart_export_import_lossless",
    "stalwart_migration_strips_private_keys",
    "stalwart_dkim_selects_local_host",
    "stalwart_read_replica_no_enterprise",
    "stalwart_keep_failover",
    "stalwart_carbonado_blob_roundtrip",
    "stalwart_blob_key_missing_fails_closed",
    "stalwart_pg_migrate_sanitize",
    "stalwart_unsanitized_dump_stays_on_source_host",
    "stalwart_never_opens_live_db",
];

/// Subcommand the operator runs before any import of a dump.
pub const PG_MIGRATE_SANITIZE: &str = "pg-migrate sanitize";

/// Source host that may hold an unsanitized dump.
pub const UNSANITIZED_DUMP_HOST: &str = "surmount-1";

/// True when `argv` is the Heartwood 7.2 sanitize invocation.
pub fn is_pg_migrate_sanitize(argv: &[&str]) -> bool {
    matches!(argv, ["pg-migrate", "sanitize", ..])
}

/// Peer copy is allowed only after sanitize replaced or removed every private key.
pub fn unsanitized_dump_may_leave_source(sanitized: bool, remaining_private_keys: u32) -> bool {
    sanitized && remaining_private_keys == 0
}
