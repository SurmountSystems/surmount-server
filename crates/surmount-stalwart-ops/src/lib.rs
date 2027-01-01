//! Stalwart operator drivers (DKIM, free :443, mail-plane TLS, tokens, recovery).
//!
//! Never logs STALWART_TOKEN, API tokens, or password values. Hermetic tests
//! use fake CLI only. The lab VM directory setup and SMTP acceptance bins do
//! not print the API token or the message body.

mod add_token;
mod blob_aead;
mod blob_copy;
mod bootstrap;
mod cli;
mod dkim;
mod dkim_host;
mod error;
mod free443;
mod heartwood_72;
mod json;
mod keep_failover;
mod live_store;
mod mail_tls;
mod pg_migrate;
mod pg_options;
mod read_replica;
mod recovery;
mod smtp_accept;
mod token;
mod vm_directory;

pub use add_token::run as run_add_token;
pub use blob_aead::{
    BLOB_AEAD_ALGORITHM, BLOB_KEY_ENV, BlobAeadError, TEST_BLOB_KEY, blob_key_from_env, decrypt,
    encrypt,
};
pub use blob_copy::{
    BlobCopyReport, CARBONADO_NAMESPACE, SUBSPACE_K, SUBSPACE_T, blob_copy,
    restore_blobs_from_carbonado, run_blob_copy, verify_carbonado_blobs,
};
pub use bootstrap::run as run_bootstrap;
pub use dkim::run as run_register_dkim;
pub use dkim_host::{
    DKIM_KEY_DIR, DKIM_SELECTOR_STAMP, DkimAlgorithm, dkim_dns_owner, dkim_key_path, dkim_selector,
    host_owns_selector, published_selectors, signing_plan,
};
pub use error::{Result, ToolError};
pub use free443::run as run_free_443;
pub use heartwood_72::{
    HEARTWOOD_72_OPS_CONTRACTS, PG_MIGRATE_SANITIZE, UNSANITIZED_DUMP_HOST, is_pg_migrate_sanitize,
    unsanitized_dump_may_leave_source,
};
pub use json::{account_query_has_admin, file_cert_id_in_query, find_domain_id};
pub use keep_failover::{KeepCluster, QueuedMail};
pub use live_store::{
    LIVE_DB, LIVE_DB_V1, LIVE_STORE, REPOSITORY_ENGINE, is_live_stalwart_store,
    refuse_engine_on_legacy_db, refuse_live_stalwart_store,
};
pub use mail_tls::run as run_point_mail_tls;
pub use pg_migrate::{
    EXPORT_FAMILIES, LogicalDump, SanitizeReport, dump_contains_private_key_material, hex_fnv64,
    import_logical_dump, import_logical_dump_after_interrupt, load_logical_dump,
    logical_dump_digest, refuse_config_path_override, rollback_import, run_pg_migrate,
    sanitize_export_dump, write_logical_dump,
};
pub use pg_options::{
    BlobStoreKind, DEFAULT_KEEP_KEY_FILE, DEFAULT_KEEP_SERVERS_FILE, DEFAULT_MAX_LAG_SECONDS,
    DEFAULT_PASSWORD_FILE, DEFAULT_PG_PORT, DEFAULT_POOL_MAX_CONNECTIONS, DEFAULT_REPLICA_PORT,
    KeepStoreOptions, PostgresStoreOptions, ReadReplicaOptions, STALWART_MAIL_UNIT,
    postgres_role_for_host, render_blob_store, render_coordinator_default,
    render_keep_in_memory_store, render_postgresql_datastore, render_read_replicas,
    render_typed_plan, rendered_contains_secret, systemd_credential_path,
};
pub use read_replica::{
    MAX_REPLICA_LAG_SECONDS, PgTarget, QueryClass, requires_enterprise_license, route_query,
};
pub use recovery::run as run_recovery_unlock;
pub use smtp_accept::{SmtpAcceptReport, run_vm_lab_smtp_accept, smtp_accept_io};
pub use token::write_api_token_file;
pub use vm_directory::{VmLabDirectory, run_vm_lab_directory, run_vm_lab_directory_guest};
