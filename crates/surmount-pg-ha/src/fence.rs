//! Self-fence: stop PostgreSQL immediately and persist `fenced = true`.

use std::path::Path;

use crate::error::Result;
use crate::node::Role;
use crate::postgres_bin::PostgresBin;
use crate::postgres_ctl::PgNode;
use crate::state::ClusterState;

/// Outcome of one fenced-state controller tick. Bounded `StillFenced` exits the loop.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FenceLoop {
    /// Valid peer lease received; this node is standby again.
    Rejoined,
    /// Still fenced; the controller counts toward the exit bound.
    StillFenced,
}

/// Stop postgres on this node and persist a fenced state before promote_after.
pub fn self_fence(
    bin: &PostgresBin,
    node: &PgNode,
    state_path: &Path,
    state: &mut ClusterState,
) -> Result<()> {
    node.stop_immediate(bin)?;
    state.fenced = true;
    state.role = Role::Fenced;
    state.store(state_path)?;
    Ok(())
}

/// True when state says the node is fenced.
pub fn is_fenced(state: &ClusterState) -> bool {
    state.fenced || state.role == Role::Fenced
}

/// Operator `resume-degraded --accept-async`: unfence and accept local commits.
pub fn resume_degraded(
    bin: &PostgresBin,
    node: &PgNode,
    state_path: &Path,
    state: &mut ClusterState,
) -> Result<()> {
    if node.is_running(bin) && !node.is_in_recovery(bin)? {
        node.psql(bin, "ALTER SYSTEM SET synchronous_commit = 'local';")?;
        node.psql(bin, "SELECT pg_reload_conf();")?;
    }
    state.fenced = false;
    state.role = Role::Primary;
    state.primary = node.name;
    state.accept_async = true;
    state.remain_primary_without_ack = false;
    state.store(state_path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fence_loop_variants_exist() {
        assert_ne!(FenceLoop::Rejoined, FenceLoop::StillFenced);
    }
}
