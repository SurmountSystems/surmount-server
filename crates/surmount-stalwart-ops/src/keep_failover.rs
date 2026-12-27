//! Two-host Stalwart Keep fixture. Keep is ephemeral; only the Keep instance
//! on the current database-primary epoch grants locks. After failover, discard
//! old Keep state. This crate does not talk to a live Keep cluster.

use crate::error::{Result, ToolError};

/// Fixture Keep membership and lock-grant epoch.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KeepCluster {
    pub epoch: u64,
    pub lock_grant_host: String,
    pub members: Vec<String>,
}

/// Queued mail tied to the epoch that accepted it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QueuedMail {
    pub id: String,
    pub created_epoch: u64,
}

impl KeepCluster {
    /// Heartwood spec 7.2: one Keep instance on each host.
    pub fn two_hosts() -> Self {
        Self {
            epoch: 1,
            lock_grant_host: "surmount-1".into(),
            members: vec!["surmount-1".into(), "surmount-2".into()],
        }
    }

    /// Promote `new_primary`, bump the epoch, and drop old lock state.
    pub fn failover_to(&mut self, new_primary: &str) -> Result<()> {
        if !self.members.iter().any(|m| m == new_primary) {
            return Err(ToolError::fail(format!(
                "Keep failover target {new_primary} is not a member"
            )));
        }
        if new_primary == self.lock_grant_host {
            return Err(ToolError::fail("Keep failover requires a different host"));
        }
        self.epoch = self.epoch.saturating_add(1);
        self.lock_grant_host = new_primary.to_string();
        Ok(())
    }

    /// Only the current epoch's lock-grant host may grant locks.
    pub fn grants_locks(&self, host: &str) -> bool {
        host == self.lock_grant_host
    }

    /// After failover, only the new epoch delivers queued mail.
    pub fn can_deliver(&self, host: &str, mail: &QueuedMail) -> bool {
        self.grants_locks(host) && mail.created_epoch <= self.epoch
    }
}
