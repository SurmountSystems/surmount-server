//! Controller state at `/var/lib/surmount-pg-ha/state.json`.
//! Write: temp file, fsync, rename, directory fsync.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::node::{NodeName, Role};

/// Durable HA state. The database also stores `ha.cluster_epoch`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClusterState {
    pub epoch: u64,
    pub role: Role,
    pub primary: NodeName,
    pub fenced: bool,
    /// Operator `resume-degraded --accept-async`: local commits without a
    /// replica. Unsigned promote never sets this.
    #[serde(default)]
    pub accept_async: bool,
    /// After automatic failover promote, stay the writable primary until a
    /// standby acks this term. Original-primary lease loss still self-fences.
    /// This is not `accept_async`.
    #[serde(default)]
    pub remain_primary_without_ack: bool,
}

impl ClusterState {
    pub fn boot_fenced(preferred_primary: NodeName) -> Self {
        Self {
            epoch: 0,
            role: Role::Fenced,
            primary: preferred_primary,
            fenced: true,
            accept_async: false,
            remain_primary_without_ack: false,
        }
    }

    /// Original primary lease-loss fencing. False after failover promote
    /// until a standby acks, and false when the operator signed accept-async.
    pub fn lease_loss_self_fence_allowed(&self) -> bool {
        !self.accept_async && !self.remain_primary_without_ack
    }

    pub fn load(path: &Path) -> Result<Self> {
        let raw = fs::read_to_string(path)
            .map_err(|err| Error::Path(path.to_path_buf(), format!("read state: {err}")))?;
        Ok(serde_json::from_str(&raw)?)
    }

    pub fn store(&self, path: &Path) -> Result<()> {
        persist_state(path, self)
    }
}

fn persist_state(path: &Path, state: &ClusterState) -> Result<()> {
    let parent = path.parent().ok_or_else(|| {
        Error::Path(
            path.to_path_buf(),
            "state.json has no parent directory".to_string(),
        )
    })?;
    fs::create_dir_all(parent)?;
    let tmp = tmp_path(path);
    let json = serde_json::to_vec_pretty(state)?;
    {
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        file.write_all(&json)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    fsync_dir(parent)?;
    Ok(())
}

fn tmp_path(path: &Path) -> PathBuf {
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".tmp");
    PathBuf::from(tmp)
}

fn fsync_dir(dir: &Path) -> Result<()> {
    let file = File::open(dir)?;
    file.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_remain_primary_without_ack_defaults_false() {
        let json = r#"{"epoch":1,"role":"primary","primary":"surmount-1","fenced":false,"accept_async":false}"#;
        let state: ClusterState = serde_json::from_str(json).expect("legacy state.json");
        assert!(
            !state.remain_primary_without_ack,
            "legacy original-primary JSON must still self-fence on lease loss"
        );
        assert!(state.lease_loss_self_fence_allowed());
    }
}
