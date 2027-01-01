//! HA controller configuration. Production defaults match Heartwood T2.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::node::NodeName;

/// Lease and promotion timings. Production values are the Heartwood T2 pin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HaTimings {
    /// Primary renews the lease this often (production: 3s).
    pub lease_renew_ms: u64,
    /// Primary self-fences after this long without a successful lease send (production: 12s).
    pub self_fence_after_ms: u64,
    /// Lease time-to-live (production: 15s).
    pub lease_ttl_ms: u64,
    /// Standby promotes after this long without a valid lease (production: 30s).
    pub promote_after_ms: u64,
}

impl HaTimings {
    pub const fn production() -> Self {
        Self {
            lease_renew_ms: 3_000,
            self_fence_after_ms: 12_000,
            lease_ttl_ms: 15_000,
            promote_after_ms: 30_000,
        }
    }

    /// Dest contract tests scale the same ordering: fence before promote.
    /// promote_after is long enough for `pg_ctl promote` after a partition.
    pub const fn dest_test() -> Self {
        Self {
            lease_renew_ms: 100,
            self_fence_after_ms: 600,
            lease_ttl_ms: 900,
            promote_after_ms: 4_000,
        }
    }

    pub fn lease_renew(self) -> Duration {
        Duration::from_millis(self.lease_renew_ms)
    }

    pub fn self_fence_after(self) -> Duration {
        Duration::from_millis(self.self_fence_after_ms)
    }

    pub fn lease_ttl(self) -> Duration {
        Duration::from_millis(self.lease_ttl_ms)
    }

    pub fn promote_after(self) -> Duration {
        Duration::from_millis(self.promote_after_ms)
    }
}

impl Default for HaTimings {
    fn default() -> Self {
        Self::production()
    }
}

/// On-disk JSON for `surmount-pg-ha` (one file per node).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HaConfig {
    pub node_name: NodeName,
    pub preferred_primary: NodeName,
    pub peer: NodeName,
    pub data_dir: PathBuf,
    pub state_path: PathBuf,
    pub postgres_bin_dir: PathBuf,
    pub port: u16,
    pub socket_dir: PathBuf,
    pub lease_socket: PathBuf,
    pub peer_lease_socket: PathBuf,
    #[serde(default)]
    pub timings: HaTimings,
    /// `synchronous_commit` GUC. Dest tests and product pin `remote_apply`.
    #[serde(default = "remote_apply")]
    pub synchronous_commit: String,
}

fn remote_apply() -> String {
    "remote_apply".to_string()
}

impl HaConfig {
    pub fn load(path: &Path) -> Result<Self> {
        let raw = fs::read_to_string(path)
            .map_err(|err| Error::Path(path.to_path_buf(), format!("read HA config: {err}")))?;
        let cfg: Self = serde_json::from_str(&raw)?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn write(&self, path: &Path) -> Result<()> {
        self.validate()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn validate(&self) -> Result<()> {
        if self.node_name == self.peer {
            return Err(Error::Config("node_name and peer must differ".to_string()));
        }
        if self.peer != self.node_name.peer() {
            return Err(Error::Config(format!(
                "peer must be {}, got {}",
                self.node_name.peer(),
                self.peer
            )));
        }
        if self.synchronous_commit != "remote_apply" {
            return Err(Error::Config(format!(
                "synchronous_commit must be remote_apply, got {}",
                self.synchronous_commit
            )));
        }
        if self.timings.self_fence_after_ms >= self.timings.promote_after_ms {
            return Err(Error::Config(
                "self_fence_after_ms must be strictly less than promote_after_ms".to_string(),
            ));
        }
        if self.timings.lease_ttl_ms <= self.timings.self_fence_after_ms {
            return Err(Error::Config(
                "lease_ttl_ms must be greater than self_fence_after_ms".to_string(),
            ));
        }
        Ok(())
    }
}
