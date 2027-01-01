//! Typed SQLite-to-PostgreSQL migrator and per-host Vaultwarden token keys.
//!
//! DATABASE_URL is a runtime secret. This crate never writes it into a Nix
//! store path. SQLite is not an enabled production store. rsa_key is never
//! copied between hosts.

mod cli;
mod database_url;
mod digest;
mod error;
mod migrate;
mod schema;
mod tokens;
mod types;

pub use cli::run;
pub use database_url::{
    assert_postgres_runtime_url, load_database_url, reject_nix_store_secret_path,
};
pub use digest::{TableDigest, compare_digests};
pub use error::{MigrateError, Result};
pub use migrate::{MigrateReport, MigrateRequest, migrate, migrate_with_fault, verify};
pub use tokens::{
    HostTokenKey, KEYRING_DIR, RSA_KID_FILE, RSA_PRIVATE_FILE, RSA_PUBLIC_FILE, VerifiedToken,
    copy_rsa_key, init_host_token_key, private_key_path, public_key_path, publish_token_public_key,
    reuse_rsa_key, sign_host_token, verify_host_token,
};
