//! Relay config: the JSON file modules/bus-relay.nix writes to the store.
//! It holds routes (webhook URLs) and tuning only. The signing key is never
//! in it; `key_credential` names the systemd credential.

use std::path::PathBuf;

use serde::Deserialize;

use crate::signature::SigningKey;

/// One route. Exactly one of `session_id` or `session_title` is set.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Route {
    pub session_id: Option<String>,
    pub session_title: Option<String>,
    pub url: String,
}

/// Spec 7.4 tables named by the Nix unit JSON.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PostgresTables {
    pub seen: String,
    pub events: String,
    pub dead: String,
    pub dynamic_routes: String,
}

/// PostgreSQL peer-auth connection from `modules/bus-relay.nix` generatedConfig.
/// `user` and `port` are test-only; the Nix JSON omits them (peer auth, 5432).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PostgresConfig {
    pub socket: String,
    pub database: String,
    pub schema: String,
    pub tables: PostgresTables,
    #[serde(default)]
    pub user: Option<String>,
    #[serde(default)]
    pub port: Option<u16>,
}

impl PostgresConfig {
    pub fn conninfo(&self) -> String {
        let mut info = format!("host={} dbname={}", self.socket, self.database);
        if let Some(port) = self.port {
            info.push_str(&format!(" port={port}"));
        }
        if let Some(user) = &self.user {
            info.push_str(&format!(" user={user}"));
        }
        info
    }

    fn validate(&self) -> Result<(), String> {
        if !self.socket.starts_with('/') || self.socket.contains('\0') {
            return Err("postgres.socket must be an absolute Unix socket directory".to_string());
        }
        if self.database.is_empty() {
            return Err("postgres.database must be set".to_string());
        }
        if self.schema != "bus" {
            return Err("postgres.schema must be bus".to_string());
        }
        if self.tables.seen != "bus.seen"
            || self.tables.events != "bus.events"
            || self.tables.dead != "bus.dead"
            || self.tables.dynamic_routes != "bus.dynamic_routes"
        {
            return Err(
                "postgres.tables must be bus.seen, bus.events, bus.dead, bus.dynamic_routes"
                    .to_string(),
            );
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelayConfig {
    pub routes: Vec<Route>,
    /// Chief of Staff route for events no session route matches.
    pub fallback_url: Option<String>,
    pub state_dir: PathBuf,
    pub key_credential: String,
    /// systemd LoadCredential name for per-host Ed25519 (`ed25519-key`).
    #[serde(default)]
    pub ed25519_credential: Option<String>,
    /// `postgresql` is the live store. Missing means filesystem tests only.
    #[serde(default)]
    pub datastore: Option<String>,
    #[serde(default)]
    pub postgres: Option<PostgresConfig>,
    /// Give up (dead) once an event is this old with no 2xx.
    pub max_retry_ms: u64,
    pub retry_base_ms: u64,
    pub retry_cap_ms: u64,
    pub max_parallel_deliveries: usize,
    pub request_timeout_ms: u64,
    /// Dynamic add URLs must start with one of these prefixes.
    #[serde(default)]
    pub dynamic_url_prefixes: Vec<String>,
}

/// The route an event resolved to. `label` is what logs show (never the URL).
#[derive(Debug, Clone)]
pub struct ResolvedRoute {
    pub label: String,
    pub url: String,
    pub signing_key: Option<SigningKey>,
}

/// https:// only, except plain http to loopback for the hermetic tests.
pub fn check_url(url: &str) -> Result<(), String> {
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("url contains whitespace or control characters".to_string());
    }
    if url.len() > "https://".len() && url.starts_with("https://") {
        return Ok(());
    }
    let loopback = ["http://127.0.0.1:", "http://[::1]:", "http://localhost:"];
    if loopback.iter().any(|prefix| url.starts_with(prefix)) {
        return Ok(());
    }
    Err("url must start with https:// (plain http is allowed only to loopback)".to_string())
}

impl RelayConfig {
    pub fn from_json(text: &str) -> Result<Self, String> {
        let config: RelayConfig =
            serde_json::from_str(text).map_err(|e| format!("relay config: {e}"))?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<(), String> {
        for (index, route) in self.routes.iter().enumerate() {
            match (&route.session_id, &route.session_title) {
                (Some(key), None) | (None, Some(key)) if !key.is_empty() => {}
                _ => {
                    return Err(format!(
                        "route {index}: set exactly one non-empty session_id or session_title"
                    ));
                }
            }
            check_url(&route.url).map_err(|e| format!("route {index}: {e}"))?;
        }
        if let Some(url) = &self.fallback_url {
            check_url(url).map_err(|e| format!("fallback_url: {e}"))?;
        }
        if self.key_credential.is_empty()
            || self.key_credential.contains('/')
            || self.key_credential == "."
            || self.key_credential == ".."
        {
            return Err("key_credential must be one path component".to_string());
        }
        if let Some(name) = &self.ed25519_credential {
            if name.is_empty() || name.contains('/') || name == "." || name == ".." {
                return Err("ed25519_credential must be one path component".to_string());
            }
        }
        match self.datastore.as_deref() {
            None => {}
            Some("postgresql") => {
                let Some(pg) = &self.postgres else {
                    return Err(
                        "postgres connection fields are required when datastore is postgresql"
                            .to_string(),
                    );
                };
                pg.validate()?;
            }
            Some(other) => {
                return Err(format!(
                    "datastore must be postgresql (got {other}); filesystem is tests and import only"
                ));
            }
        }
        if !self.state_dir.is_absolute() {
            return Err("state_dir must be absolute".to_string());
        }
        if self.max_parallel_deliveries == 0 {
            return Err("max_parallel_deliveries must be at least 1".to_string());
        }
        if self.retry_base_ms == 0 || self.retry_cap_ms < self.retry_base_ms {
            return Err("retry_base_ms must be positive and not above retry_cap_ms".to_string());
        }
        if self.request_timeout_ms == 0 || self.max_retry_ms == 0 {
            return Err("request_timeout_ms and max_retry_ms must be positive".to_string());
        }
        Ok(())
    }

    /// session_id match first, then session_title, then the fallback.
    pub fn resolve(&self, session_id: &str, session_title: &str) -> Option<ResolvedRoute> {
        let by_id = self
            .routes
            .iter()
            .enumerate()
            .find(|(_, route)| route.session_id.as_deref() == Some(session_id));
        if let Some((index, route)) = by_id {
            return Some(ResolvedRoute {
                label: format!("session_id#{index}"),
                url: route.url.clone(),
                signing_key: None,
            });
        }
        let by_title = self
            .routes
            .iter()
            .enumerate()
            .find(|(_, route)| route.session_title.as_deref() == Some(session_title));
        if let Some((index, route)) = by_title {
            return Some(ResolvedRoute {
                label: format!("session_title#{index}"),
                url: route.url.clone(),
                signing_key: None,
            });
        }
        self.fallback_url.as_ref().map(|url| ResolvedRoute {
            label: "fallback".to_string(),
            url: url.clone(),
            signing_key: None,
        })
    }
}
