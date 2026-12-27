//! PostgreSQL attach for `uptime.probe_samples`.
//!
//! Dest tests never open a live session. The in-process store in `store.rs`
//! stays the system of record when the socket is missing or `ping` fails.

use std::path::PathBuf;
use std::time::Duration;

use crate::store::{PostgresConfig, SampleStore, StoreError};

/// Remember the attach config. Availability is decided by `ping` or the socket.
pub fn attach_from_config(store: &mut SampleStore, cfg: PostgresConfig) {
    store.attach_postgres(cfg);
}

/// True when the PostgreSQL Unix socket path exists on this host.
pub fn socket_ready(cfg: &PostgresConfig) -> bool {
    let socket = cfg.socket.join(".s.PGSQL.5432");
    socket.exists() || cfg.socket.exists()
}

/// Mark the in-process store unavailable when the socket is absent.
pub fn mark_unavailable_if_socket_missing(store: &mut SampleStore) {
    let Some(cfg) = store.postgres_config().cloned() else {
        store.set_database_available(false);
        return;
    };
    if !socket_ready(&cfg) {
        store.set_database_available(false);
    }
}

/// Optional live ping. Dest tests do not call this.
pub async fn ping(cfg: &PostgresConfig) -> Result<(), StoreError> {
    crate::store::sql_ident(&cfg.schema)?;
    crate::store::sql_ident(&cfg.table)?;
    let host = cfg.socket.to_string_lossy();
    let conn = format!(
        "host={} dbname={} connect_timeout=1 application_name=surmount-uptime-monitor",
        host, cfg.database
    );
    match tokio::time::timeout(
        Duration::from_secs(2),
        tokio_postgres::connect(&conn, tokio_postgres::NoTls),
    )
    .await
    {
        Ok(Ok((_client, _connection))) => Ok(()),
        Ok(Err(e)) => Err(StoreError::Postgres(e.to_string())),
        Err(_) => Err(StoreError::Postgres("ping timed out".to_string())),
    }
}

/// Socket path used by `socket_ready` (tests and the daemon).
pub fn postgres_socket_path(cfg: &PostgresConfig) -> PathBuf {
    cfg.socket.join(".s.PGSQL.5432")
}
