//! Planned lossless switchover: drain, wait for replay, promote, rejoin old primary.

use std::path::Path;
use std::time::Duration;

use crate::error::{Error, Result};
use crate::node::Role;
use crate::postgres_bin::PostgresBin;
use crate::postgres_ctl::PgNode;
use crate::promote;
use crate::rejoin;
use crate::replication;
use crate::state::ClusterState;

pub fn switchover(
    bin: &PostgresBin,
    old_primary: &PgNode,
    new_primary: &PgNode,
    old_state_path: &Path,
    new_state_path: &Path,
    old_state: &mut ClusterState,
    new_state: &mut ClusterState,
) -> Result<()> {
    if !old_primary.is_writable(bin)? {
        return Err(Error::Config(
            "switchover requires the named old primary to be writable".to_string(),
        ));
    }
    if !new_primary.is_in_recovery(bin)? {
        return Err(Error::Config(
            "switchover requires the named new primary to be a standby".to_string(),
        ));
    }
    replication::wait_replay_caught_up(bin, old_primary, new_primary, Duration::from_secs(30))?;
    let _ = old_primary.psql(bin, "CHECKPOINT;");
    old_primary.stop_fast(bin)?;
    promote::promote_standby(bin, new_primary, new_state_path, new_state)?;
    rejoin::rejoin_as_standby(bin, old_primary, new_primary, old_state_path, old_state)?;
    old_state.role = Role::Standby;
    old_state.primary = new_primary.name;
    old_state.epoch = new_state.epoch;
    old_state.fenced = false;
    old_state.accept_async = false;
    old_state.remain_primary_without_ack = false;
    old_state.store(old_state_path)?;
    Ok(())
}
