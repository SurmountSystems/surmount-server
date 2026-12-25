//! Grok OSS session bus on surmount-1.
//!
//! `surmount-bus-ingest` runs as the ssh user (nixbuilder) for
//! `ssh surmount-1 surmount-bus-ingest`. It validates one JSON event per
//! stdin line and hands each valid line to `surmount-bus-relay` over the
//! ingest Unix socket. The relay queues every event durably, dedupes on
//! `dedupe_key` for seven days, routes it by `session_id` then
//! `session_title`, and POSTs the raw event to the elephant webhook with an
//! `X-Grok-Oss-Signature` HMAC-SHA256 header. Only the relay reads the
//! signing key, and only from its systemd credential.

pub mod config;
pub mod event;
pub mod ingest;
pub mod keyfile;
pub mod relay;
pub mod signature;
pub mod store;
pub mod testing;
pub mod time;

/// Ingest socket. The socket unit makes it root:surmount-bus-ingest 0660.
pub const DEFAULT_INGEST_SOCKET: &str = "/run/surmount-bus-relay/ingest.sock";
