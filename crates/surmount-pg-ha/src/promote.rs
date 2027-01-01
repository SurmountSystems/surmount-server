//! Promote a streaming replica to primary. Never auto-enables async.

use std::path::Path;

use crate::error::Result;
use crate::node::Role;
use crate::postgres_bin::PostgresBin;
use crate::postgres_ctl::PgNode;
use crate::replication;
use crate::state::ClusterState;

/// Apply in-memory promote fields. `accept_async` stays false unless a
/// separate signed operator action enables it. The new primary stays
/// writable without a replica until a standby acks this term.
pub fn apply_promoted_state(state: &mut ClusterState, node: crate::node::NodeName, epoch: u64) {
    state.epoch = epoch;
    state.role = Role::Primary;
    state.primary = node;
    state.fenced = false;
    state.remain_primary_without_ack = true;
}

/// Promote this standby: pg_ctl promote, wait until not in recovery, bump epoch.
pub fn promote_standby(
    bin: &PostgresBin,
    node: &PgNode,
    state_path: &Path,
    state: &mut ClusterState,
) -> Result<()> {
    node.promote(bin)?;
    replication::clear_synchronous_standby(bin, node)?;
    let epoch = replication::bump_cluster_epoch(bin, node)?;
    apply_promoted_state(state, node.name, epoch);
    state.store(state_path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::node::NodeName;

    #[test]
    fn unsigned_promote_keeps_accept_async_false() {
        let mut state = ClusterState::boot_fenced(NodeName::Surmount1);
        apply_promoted_state(&mut state, NodeName::Surmount2, 2);
        assert!(
            !state.accept_async,
            "unsigned promote must not enable async"
        );
        assert!(
            state.remain_primary_without_ack,
            "failover promote must stay primary until a standby acks"
        );
        assert!(
            !state.lease_loss_self_fence_allowed(),
            "failover promote must not self-fence on a cut lease path"
        );
        assert_eq!(state.role, Role::Primary);
        assert_eq!(state.primary, NodeName::Surmount2);
        assert!(!state.fenced);
    }
}
