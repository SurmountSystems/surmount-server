//! Per-host Arti onion identity lifecycle and signed directory publication.
//!
//! Private keys never leave the machine that generated them. Missing,
//! corrupt, mismatched, or wrong-permission identities exit 78 (`EX_CONFIG`).
//! `run` verifies then execs Arti in the same process so a missing key fails
//! the systemd unit.
//!
//! Frozen 1b-1 APIs (`identity.rs`, `migrate.rs`):
//! - `ensure_identity(&ServiceKeyConfig) -> Result<PublicIdentity, KeyError>`
//! - `verify_identity(&ServiceKeyConfig) -> Result<PublicIdentity, KeyError>`
//! - `migrate_local(&ServiceKeyConfig) -> Result<PublicIdentity, KeyError>`
//!
//! Frozen 1b-2 APIs (`directory.rs`, `client_auth.rs`):
//! - `publish_node(&DirectoryConfig, &PublicIdentitySet) -> Result<SignedEnvelope, KeyError>`
//! - `merge_directory(&DirectoryConfig, &[SignedEnvelope], &QuorumCertificate) -> Result<OnionDirectoryBundle, KeyError>`
//! - `client_init(&ClientAuthConfig) -> Result<ClientPublicKey, KeyError>`
//! - `client_verify(&ClientAuthConfig) -> Result<ClientPublicKey, KeyError>`
//!
//! Identity and directory logic live in `identity.rs`, `migrate.rs`,
//! `directory.rs`, and `client_auth.rs`.

pub mod client_auth;
pub mod directory;
pub mod identity;
pub mod keystore;
pub mod migrate;
pub mod supervise;
pub mod types;

pub use types::{
    ClientAuthConfig, ClientPublicKey, DirectoryConfig, EX_CONFIG, Epoch, IdentityMode,
    IdentitySpec, KeyError, NodeDirectory, NodeId, OnionDirectoryBundle, OnionEndpoint,
    OnionListener, OnionRecord, PinnedDirectoryKey, PublicIdentity, PublicIdentitySet,
    QuorumCertificate, RoutingDirectory, SIGNED_ENVELOPE_DOMAIN, SIGNED_ENVELOPE_SCHEMA,
    ServiceAccess, ServiceKeyConfig, SignedEnvelope, looks_like_private_key_material,
    service_is_restricted_by_name,
};
