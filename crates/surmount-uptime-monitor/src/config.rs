//! JSON config for `surmount-uptime-monitor --config`.
//!
//! Matches `modules/uptime-monitor.nix` `generatedConfig`. Interval is 10–15
//! seconds. Direct timeout is 3 seconds. Onion timeout is 8 seconds.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::probes::{DIRECT_TIMEOUT, ONION_TIMEOUT, ProbeSet};
use crate::schedule::{DEFAULT_INTERVAL_SECS, IntervalSecs, MAX_INTERVAL_SECS, MIN_INTERVAL_SECS};
use crate::store::{Epoch, NodeId, PostgresConfig, SlotColor};

/// Default ingest path (restricted probes service).
pub const INGEST_PATH: &str = "/v1/probes";

/// Load or validate errors for `--config`.
#[derive(Debug)]
pub enum ConfigError {
    MissingFlag,
    Help,
    Io(std::io::Error),
    Json(String),
    Interval(u64),
    Timeout { field: &'static str, secs: u64 },
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingFlag => write!(f, "usage: surmount-uptime-monitor --config PATH"),
            Self::Help => write!(f, "usage: surmount-uptime-monitor --config PATH"),
            Self::Io(e) => write!(f, "config io: {e}"),
            Self::Json(e) => write!(f, "config json: {e}"),
            Self::Interval(secs) => write!(
                f,
                "interval_secs {secs} is outside {MIN_INTERVAL_SECS}–{MAX_INTERVAL_SECS}"
            ),
            Self::Timeout { field, secs } => {
                write!(f, "{field} {secs} does not match the HA timeout")
            }
        }
    }
}

impl std::error::Error for ConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for ConfigError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// Process-wide monitor configuration.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct MonitorConfig {
    pub interval_secs: u64,
    pub direct_timeout_secs: u64,
    pub onion_timeout_secs: u64,
    pub skip_overlapping: bool,
    pub role: String,
    pub node: Option<String>,
    pub spool_path: String,
    pub max_spool_samples: u64,
    pub sample_retention_days: u64,
    pub hourly_retention_months: u64,
    pub epoch: u64,
    pub slot: String,
    pub postgres: PostgresSection,
    pub ingest: IngestSection,
    pub alerts: AlertsSection,
    pub probes: ProbesSection,
}

impl Default for MonitorConfig {
    fn default() -> Self {
        Self {
            interval_secs: DEFAULT_INTERVAL_SECS,
            direct_timeout_secs: DIRECT_TIMEOUT.as_secs(),
            onion_timeout_secs: ONION_TIMEOUT.as_secs(),
            skip_overlapping: true,
            role: "production".to_string(),
            node: Some("surmount-1".to_string()),
            spool_path: "/var/lib/surmount-uptime-monitor/spool.jsonl".to_string(),
            max_spool_samples: 100_000,
            sample_retention_days: 30,
            hourly_retention_months: 13,
            epoch: 0,
            slot: "blue".to_string(),
            postgres: PostgresSection::default(),
            ingest: IngestSection::default(),
            alerts: AlertsSection::default(),
            probes: ProbesSection::default(),
        }
    }
}

/// PostgreSQL attach section. Dest tests never open a live session.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct PostgresSection {
    pub socket: String,
    pub database: String,
    pub schema: String,
    pub table: String,
}

impl Default for PostgresSection {
    fn default() -> Self {
        Self {
            socket: "/run/postgresql".to_string(),
            database: "surmount".to_string(),
            schema: "uptime".to_string(),
            table: "probe_samples".to_string(),
        }
    }
}

/// Restricted ingest listener (`POST /v1/probes`).
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct IngestSection {
    pub path: String,
    pub mtls: bool,
    pub listen: String,
    pub cert_path: String,
    pub key_path: String,
    pub client_ca_path: String,
}

impl Default for IngestSection {
    fn default() -> Self {
        Self {
            path: INGEST_PATH.to_string(),
            mtls: true,
            listen: "127.0.0.1:8743".to_string(),
            cert_path: String::new(),
            key_path: String::new(),
            client_ca_path: String::new(),
        }
    }
}

/// Dual-channel alert settings (email + signed webhook).
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct AlertsSection {
    pub failure_threshold: u32,
    pub recovery_threshold: u32,
    pub repeat_interval_secs: u64,
    pub channels: Vec<String>,
    pub concurrent: bool,
    pub email_destinations: Vec<String>,
    pub webhook_url: String,
    pub webhook_key_credential: String,
}

impl Default for AlertsSection {
    fn default() -> Self {
        Self {
            failure_threshold: 3,
            recovery_threshold: 3,
            repeat_interval_secs: 900,
            channels: vec!["email".to_string(), "webhook".to_string()],
            concurrent: true,
            email_destinations: Vec::new(),
            webhook_url: String::new(),
            webhook_key_credential: String::new(),
        }
    }
}

/// Probe target URLs and policy flags.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct ProbesSection {
    pub never_splora_rpc: bool,
    pub restricted_by_default: bool,
    pub mutual_clearnet: String,
    pub mutual_onion: String,
    pub external_clearnet: String,
    pub external_onion: String,
}

impl Default for ProbesSection {
    fn default() -> Self {
        Self {
            never_splora_rpc: true,
            restricted_by_default: true,
            mutual_clearnet: String::new(),
            mutual_onion: String::new(),
            external_clearnet: String::new(),
            external_onion: String::new(),
        }
    }
}

impl MonitorConfig {
    /// Parse argv. Expects `--config PATH`. `--help` is a distinct error.
    pub fn path_from_args<I, S>(args: I) -> Result<PathBuf, ConfigError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut args = args.into_iter();
        let _argv0 = args.next();
        match args.next().as_ref().map(|s| s.as_ref()) {
            Some("--help") | Some("-h") => Err(ConfigError::Help),
            Some("--config") => match args.next() {
                Some(path) => Ok(PathBuf::from(path.as_ref())),
                None => Err(ConfigError::MissingFlag),
            },
            _ => Err(ConfigError::MissingFlag),
        }
    }

    pub fn load_path(path: &Path) -> Result<Self, ConfigError> {
        let text = fs::read_to_string(path)?;
        Self::load_str(&text)
    }

    pub fn load_str(text: &str) -> Result<Self, ConfigError> {
        let cfg: Self = serde_json::from_str(text).map_err(|e| ConfigError::Json(e.to_string()))?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        IntervalSecs::new(self.interval_secs)
            .map_err(|_| ConfigError::Interval(self.interval_secs))?;
        if self.direct_timeout_secs != DIRECT_TIMEOUT.as_secs() {
            return Err(ConfigError::Timeout {
                field: "direct_timeout_secs",
                secs: self.direct_timeout_secs,
            });
        }
        if self.onion_timeout_secs != ONION_TIMEOUT.as_secs() {
            return Err(ConfigError::Timeout {
                field: "onion_timeout_secs",
                secs: self.onion_timeout_secs,
            });
        }
        Ok(())
    }

    pub fn interval(&self) -> Result<IntervalSecs, ConfigError> {
        IntervalSecs::new(self.interval_secs).map_err(|_| ConfigError::Interval(self.interval_secs))
    }

    pub fn node_id(&self) -> NodeId {
        self.node
            .as_deref()
            .and_then(NodeId::from_str)
            .unwrap_or(NodeId::Surmount1)
    }

    pub fn epoch(&self) -> Epoch {
        Epoch(self.epoch)
    }

    pub fn slot(&self) -> SlotColor {
        SlotColor::from_str(&self.slot).unwrap_or(SlotColor::Blue)
    }

    pub fn postgres_config(&self) -> PostgresConfig {
        PostgresConfig {
            socket: PathBuf::from(&self.postgres.socket),
            database: self.postgres.database.clone(),
            schema: self.postgres.schema.clone(),
            table: self.postgres.table.clone(),
        }
    }

    pub fn probe_set(&self) -> ProbeSet {
        if self.role == "witness" {
            ProbeSet::external(
                nonempty(
                    &self.probes.external_clearnet,
                    "https://peer.example/health",
                ),
                nonempty(
                    &self.probes.external_onion,
                    "http://peeraaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion/health",
                ),
            )
        } else {
            ProbeSet::mutual(
                nonempty(
                    &self.probes.mutual_clearnet,
                    "https://this-host.example/health",
                ),
                nonempty(
                    &self.probes.mutual_onion,
                    "http://thishostaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.onion/health",
                ),
            )
        }
    }
}

fn nonempty<'a>(value: &'a str, fallback: &'a str) -> &'a str {
    if value.is_empty() { fallback } else { value }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_from_args_reads_config_flag() {
        let path = MonitorConfig::path_from_args(["uptime", "--config", "/tmp/u.json"]).unwrap();
        assert_eq!(path, PathBuf::from("/tmp/u.json"));
        assert!(matches!(
            MonitorConfig::path_from_args(["uptime"]),
            Err(ConfigError::MissingFlag)
        ));
    }

    #[test]
    fn load_str_rejects_interval_outside_10_15() {
        let json = r#"{"interval_secs": 9, "direct_timeout_secs": 3, "onion_timeout_secs": 8}"#;
        assert!(matches!(
            MonitorConfig::load_str(json),
            Err(ConfigError::Interval(9))
        ));
        let json = r#"{"interval_secs": 12, "direct_timeout_secs": 3, "onion_timeout_secs": 8}"#;
        let cfg = MonitorConfig::load_str(json).unwrap();
        assert_eq!(cfg.interval_secs, 12);
        assert!(cfg.skip_overlapping);
        assert!(cfg.probes.never_splora_rpc);
        assert!(cfg.ingest.mtls);
        assert_eq!(cfg.ingest.path, INGEST_PATH);
    }
}
