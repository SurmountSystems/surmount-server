//! Frozen HaStore types (Arti L2-2D / spec section 3). Local copies so this
//! crate dest-cargo stays isolated from workspace inheritance.

use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::{Result, StoreError};

/// Wire node id: `surmount-1`, `surmount-2`, `surmount-witness`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum NodeId {
    #[serde(rename = "surmount-1")]
    Surmount1,
    #[serde(rename = "surmount-2")]
    Surmount2,
    #[serde(rename = "surmount-witness")]
    Witness,
}

impl NodeId {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Surmount1 => "surmount-1",
            Self::Surmount2 => "surmount-2",
            Self::Witness => "surmount-witness",
        }
    }

    pub const fn replication_app_name(self) -> &'static str {
        match self {
            Self::Surmount1 => "surmount_1",
            Self::Surmount2 => "surmount_2",
            Self::Witness => "surmount_witness",
        }
    }
}

impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for NodeId {
    type Err = StoreError;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "surmount-1" => Ok(Self::Surmount1),
            "surmount-2" => Ok(Self::Surmount2),
            "surmount-witness" => Ok(Self::Witness),
            other => Err(StoreError::Config(format!("unknown node {other}"))),
        }
    }
}

/// Wire slot color: `blue` / `green`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotColor {
    Blue,
    Green,
}

impl SlotColor {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Blue => "blue",
            Self::Green => "green",
        }
    }
}

impl fmt::Display for SlotColor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for SlotColor {
    type Err = StoreError;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "blue" => Ok(Self::Blue),
            "green" => Ok(Self::Green),
            other => Err(StoreError::Config(format!("unknown slot {other}"))),
        }
    }
}

/// Fencing epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Epoch(pub u64);

impl fmt::Display for Epoch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Current writer fence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FenceToken {
    pub epoch: Epoch,
    pub writer: NodeId,
    pub slot: SlotColor,
    pub lease_id: String,
}

/// HA phase. Wire: snake_case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HaPhase {
    StablePrimary,
    Preflight,
    VerifyingSync,
    Fencing,
    Switching,
    Draining,
    StableSecondary,
    ReverseSync,
    Failback,
    Fenced,
    Blocked,
}

impl HaPhase {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StablePrimary => "stable_primary",
            Self::Preflight => "preflight",
            Self::VerifyingSync => "verifying_sync",
            Self::Fencing => "fencing",
            Self::Switching => "switching",
            Self::Draining => "draining",
            Self::StableSecondary => "stable_secondary",
            Self::ReverseSync => "reverse_sync",
            Self::Failback => "failback",
            Self::Fenced => "fenced",
            Self::Blocked => "blocked",
        }
    }
}

impl fmt::Display for HaPhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for HaPhase {
    type Err = StoreError;

    fn from_str(s: &str) -> Result<Self> {
        match s {
            "stable_primary" => Ok(Self::StablePrimary),
            "preflight" => Ok(Self::Preflight),
            "verifying_sync" => Ok(Self::VerifyingSync),
            "fencing" => Ok(Self::Fencing),
            "switching" => Ok(Self::Switching),
            "draining" => Ok(Self::Draining),
            "stable_secondary" => Ok(Self::StableSecondary),
            "reverse_sync" => Ok(Self::ReverseSync),
            "failback" => Ok(Self::Failback),
            "fenced" => Ok(Self::Fenced),
            "blocked" => Ok(Self::Blocked),
            other => Err(StoreError::Config(format!("unknown phase {other}"))),
        }
    }
}

/// WAL / object sync cursor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SyncPosition {
    pub timeline: u32,
    pub lsn: String,
    pub git_manifest_blake3: String,
    pub epoch: Epoch,
}

/// Probe sample stored for uptime / status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProbeSample {
    pub observer: String,
    pub node: NodeId,
    pub service: String,
    pub path: String,
    pub observed_at: i64,
    pub ok: bool,
    pub latency_ms: u32,
    pub epoch: Option<Epoch>,
    pub slot: Option<SlotColor>,
    pub detail: Option<String>,
}

/// Per-service HA status row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceHaStatus {
    pub service: String,
    pub node: NodeId,
    pub role: String,
    pub slot: SlotColor,
    pub epoch: Epoch,
    pub phase: HaPhase,
    pub replication_lag_bytes: Option<u64>,
    pub replication_lag_ms: Option<u64>,
    pub uptime_seconds: u64,
    pub availability_24h_ppm: Option<u32>,
    pub healthy: bool,
    pub stale: bool,
}

/// Cluster HA snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HaStatusSnapshot {
    pub generated_at: i64,
    pub active_node: NodeId,
    pub epoch: Epoch,
    pub phase: HaPhase,
    pub services: Vec<ServiceHaStatus>,
}

/// Connect settings. Frozen Arti fields plus dest `port` for unix sockets.
/// Spec listing: `crates/surmount-ha-contracts/src/store.rs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreConfig {
    pub node: NodeId,
    pub socket_or_host: String,
    /// PostgreSQL port. tokio-postgres needs this even when `socket_or_host`
    /// is a unix directory.
    pub port: u16,
    pub database: String,
    pub user: String,
    pub tls_cert_path: Option<PathBuf>,
    pub tls_key_path: Option<PathBuf>,
}

impl StoreConfig {
    pub fn unix(node: NodeId, socket_dir: impl Into<String>, port: u16) -> Self {
        let user = std::env::var("USER").unwrap_or_else(|_| "nixbuilder".to_string());
        Self {
            node,
            socket_or_host: socket_dir.into(),
            port,
            database: "postgres".to_string(),
            user,
            tls_cert_path: None,
            tls_key_path: None,
        }
    }
}

/// Synchronous HaStore. Async callers wrap in `spawn_blocking`.
pub trait HaStore: Send + Sync {
    fn current_fence(&self) -> Result<FenceToken>;
    fn install_fence(&self, token: &FenceToken) -> Result<()>;
    fn sync_position(&self) -> Result<SyncPosition>;
    fn record_transition(
        &self,
        from: HaPhase,
        to: HaPhase,
        token: &FenceToken,
        detail: &str,
    ) -> Result<()>;
    fn write_probe_samples(&self, samples: &[ProbeSample]) -> Result<()>;
    fn status_snapshot(&self) -> Result<HaStatusSnapshot>;
}
