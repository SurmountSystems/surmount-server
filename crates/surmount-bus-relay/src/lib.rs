//! Grok OSS session bus on surmount-1.
//!
//! `surmount-bus-ingest` runs as the ssh user (nixbuilder) for
//! `ssh surmount-1 surmount-bus-ingest`. It validates one JSON event per
//! stdin line and hands each valid line to `surmount-bus-relay` over the
//! ingest Unix socket. The relay queues every event durably, dedupes on
//! `dedupe_key` for seven days, routes it by `session_id` then
//! `session_title`, and POSTs the raw event to the elephant webhook with an
//! `X-Grok-Oss-Signature` HMAC-SHA256 header. Only the relay reads the
//! signing key, and only from its systemd credential. Per-host Ed25519 lives
//! at `/var/lib/surmount/secrets/surmount-bus-relay.ed25519` and is never
//! copied between hosts. Product durable state is PostgreSQL 18
//! (`bus.seen`, `bus.events`, `bus.dead`, `bus.dynamic_routes`).

pub mod admin;
pub mod config;
pub mod dynamic;
pub mod ed25519;
pub mod event;
pub mod ingest;
pub mod keyfile;
pub mod pg;
pub mod relay;
pub mod route_cli;
pub mod signature;
pub mod store;
pub mod testing;
pub mod time;

pub use admin::{ingest_group_member_uids, peer_allowed};
pub use dynamic::resolve_merged;

/// Ingest socket. The socket unit makes it root:surmount-bus-ingest 0660.
pub const DEFAULT_INGEST_SOCKET: &str = "/run/surmount-bus-relay/ingest.sock";
/// Admin socket. The socket unit makes it root:surmount-bus-ingest 0660.
pub const DEFAULT_ADMIN_SOCKET: &str = "/run/surmount-bus-relay/admin.sock";
/// Cap on dynamic routes in the durable table.
pub const MAX_DYNAMIC_ROUTES: usize = 256;
/// Cap on one admin JSON line (bytes).
pub const MAX_ADMIN_LINE_BYTES: usize = 16 * 1024;
