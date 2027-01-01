//! Typed Stalwart PostgreSQL, Keep, and blob-store option rendering.
//!
//! Secrets stay in host files and systemd credentials. Rendered JSON never
//! inlines a password, private key, or Keep cluster secret.

use serde_json::{Value, json};

use crate::error::{Result, ToolError};

/// Default primary PostgreSQL port in Heartwood spec 7.2.
pub const DEFAULT_PG_PORT: u16 = 15432;
/// Default replica PostgreSQL port in Heartwood spec 7.2.
pub const DEFAULT_REPLICA_PORT: u16 = 15433;
/// Replica lag ceiling in seconds.
pub const DEFAULT_MAX_LAG_SECONDS: u32 = 5;
/// Connection pool size from Heartwood spec 7.2.
pub const DEFAULT_POOL_MAX_CONNECTIONS: u32 = 32;
/// systemd unit that receives the PostgreSQL password credential.
pub const STALWART_MAIL_UNIT: &str = "stalwart-mail.service";
/// Host-local password file. Contents never enter rendered JSON.
pub const DEFAULT_PASSWORD_FILE: &str = "/var/lib/surmount/secrets/stalwart/postgresql-password";
/// Keep node private key path. Bytes never enter rendered JSON.
pub const DEFAULT_KEEP_KEY_FILE: &str = "/var/lib/surmount/secrets/stalwart/keep-node.key";
/// Keep peer raw public keys.
pub const DEFAULT_KEEP_SERVERS_FILE: &str = "/etc/surmount/stalwart/keep-servers.pem";

/// Read replica of the Stalwart PostgreSQL primary.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReadReplicaOptions {
    pub host: String,
    pub port: u16,
    pub max_lag_seconds: u32,
}

/// Typed PostgreSQL store options. Password bytes are never a field.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PostgresStoreOptions {
    pub host: String,
    pub port: u16,
    pub database: String,
    pub auth_username: String,
    pub password_file: String,
    pub pool_max_connections: u32,
    pub read_replicas: Vec<ReadReplicaOptions>,
}

/// Keep in-memory store options. No shared cluster secret.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KeepStoreOptions {
    pub enable: bool,
    pub hosts: Vec<String>,
    pub key_file: String,
    pub server_public_keys_file: String,
}

/// Blob backend. Carbonado holds bodies; PostgreSQL holds metadata.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlobStoreKind {
    PostgreSql,
    Carbonado,
}

impl PostgresStoreOptions {
    /// Heartwood spec 7.2 defaults for a Surmount mail node.
    pub fn spec_defaults() -> Self {
        Self {
            host: "127.0.0.1".into(),
            port: DEFAULT_PG_PORT,
            database: "stalwart".into(),
            auth_username: "stalwart".into(),
            password_file: DEFAULT_PASSWORD_FILE.into(),
            pool_max_connections: DEFAULT_POOL_MAX_CONNECTIONS,
            read_replicas: vec![ReadReplicaOptions {
                host: "127.0.0.1".into(),
                port: DEFAULT_REPLICA_PORT,
                max_lag_seconds: DEFAULT_MAX_LAG_SECONDS,
            }],
        }
    }

    /// Per-host role so no database password is shared.
    pub fn for_host(host: &str) -> Result<Self> {
        let mut opts = Self::spec_defaults();
        opts.auth_username = postgres_role_for_host(host)?;
        Ok(opts)
    }
}

impl KeepStoreOptions {
    /// Heartwood spec 7.2 Keep defaults. clusterDiscovery stays false.
    pub fn spec_defaults() -> Self {
        Self {
            enable: true,
            hosts: vec!["127.0.0.1:7000".into()],
            key_file: DEFAULT_KEEP_KEY_FILE.into(),
            server_public_keys_file: DEFAULT_KEEP_SERVERS_FILE.into(),
        }
    }

    /// One Keep instance on each host.
    pub fn two_hosts() -> Self {
        let mut opts = Self::spec_defaults();
        opts.hosts = vec!["127.0.0.1:7000".into(), "127.0.0.1:7001".into()];
        opts
    }
}

/// Independent PostgreSQL role per host. Same grants, no shared password.
pub fn postgres_role_for_host(host: &str) -> Result<String> {
    match host {
        "surmount-1" => Ok("stalwart_surmount_1".into()),
        "surmount-2" => Ok("stalwart_surmount_2".into()),
        _ => Err(ToolError::fail(format!(
            "unknown Stalwart PostgreSQL host {host}"
        ))),
    }
}

/// Runtime systemd credential path. Not a Nix store path and not a secret.
pub fn systemd_credential_path(unit: &str, name: &str) -> String {
    format!("/run/credentials/{unit}/{name}")
}

/// Render the documented PostgreSql DataStore. Password file contents are
/// never copied into the JSON.
pub fn render_postgresql_datastore(opts: &PostgresStoreOptions) -> Value {
    let file_path = systemd_credential_path(STALWART_MAIL_UNIT, "postgresql-password");
    json!({
        "@type": "PostgreSql",
        "host": opts.host,
        "port": opts.port,
        "database": opts.database,
        "authUsername": opts.auth_username,
        "authSecret": {
            "@type": "File",
            "filePath": file_path
        },
        "poolMaxConnections": opts.pool_max_connections
    })
}

/// Render Keep as InMemoryStore. No cluster secret. clusterDiscovery false.
pub fn render_keep_in_memory_store(opts: &KeepStoreOptions) -> Value {
    json!({
        "@type": "Keep",
        "hosts": opts.hosts,
        "keyFile": opts.key_file,
        "serverPublicKeysFile": opts.server_public_keys_file,
        "clusterDiscovery": false
    })
}

/// Coordinator is Default, applied after in-memory settings.
pub fn render_coordinator_default() -> Value {
    json!({ "@type": "Default" })
}

/// BlobStore variant. Carbonado namespace is `stalwart` with encryption
/// fields so the JSON is not namespace-only. Algorithm is HMAC-SHA256 CTR
/// (lock-safe in-crate); ChaCha20-Poly1305 is the documented alternative name.
pub fn render_blob_store(kind: BlobStoreKind) -> Value {
    match kind {
        BlobStoreKind::PostgreSql => json!({ "@type": "PostgreSql" }),
        BlobStoreKind::Carbonado => json!({
            "@type": "Carbonado",
            "namespace": "stalwart",
            "encryption": {
                "@type": "Enabled",
                "algorithm": crate::blob_aead::BLOB_AEAD_ALGORITHM
            }
        }),
    }
}

/// Read replica list. Enterprise license is not required for this render.
pub fn render_read_replicas(opts: &PostgresStoreOptions) -> Value {
    Value::Array(
        opts.read_replicas
            .iter()
            .map(|r| {
                json!({
                    "host": r.host,
                    "port": r.port,
                    "maxLagSeconds": r.max_lag_seconds
                })
            })
            .collect(),
    )
}

/// Combined typed plan. Safe to write into a Nix-built config: no secrets.
pub fn render_typed_plan(
    pg: &PostgresStoreOptions,
    keep: &KeepStoreOptions,
    blob: BlobStoreKind,
) -> Value {
    json!({
        "dataStore": render_postgresql_datastore(pg),
        "readReplicas": render_read_replicas(pg),
        "blobStore": render_blob_store(blob),
        "inMemoryStore": render_keep_in_memory_store(keep),
        "coordinator": render_coordinator_default()
    })
}

/// True when `needle` appears as a JSON string value in `rendered`.
pub fn rendered_contains_secret(rendered: &Value, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    walk_secret(rendered, needle)
}

fn walk_secret(v: &Value, needle: &str) -> bool {
    match v {
        Value::String(s) => s.contains(needle),
        Value::Array(a) => a.iter().any(|x| walk_secret(x, needle)),
        Value::Object(m) => m.values().any(|x| walk_secret(x, needle)),
        _ => false,
    }
}
