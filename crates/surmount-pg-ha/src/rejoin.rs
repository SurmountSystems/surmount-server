//! Returning primary rejoins as standby via pg_rewind, else pg_basebackup.

use std::path::Path;
use std::time::Duration;

use crate::error::Result;
use crate::node::Role;
use crate::postgres_bin::PostgresBin;
use crate::postgres_ctl::PgNode;
use crate::replication;
use crate::state::ClusterState;

pub fn rejoin_as_standby(
    bin: &PostgresBin,
    old_primary: &PgNode,
    new_primary: &PgNode,
    state_path: &Path,
    state: &mut ClusterState,
) -> Result<()> {
    let slot = old_primary.name.replication_app_name();
    replication::ensure_physical_slot(bin, new_primary, slot)?;
    if old_primary.is_running(bin) {
        old_primary.stop_fast(bin)?;
    }
    match replication::rewind_as_standby(bin, old_primary, new_primary) {
        Ok(()) => {}
        Err(_) => {
            replication::basebackup_standby_reuse_slot(bin, new_primary, old_primary)?;
        }
    }
    old_primary.start(bin)?;
    if !old_primary.is_in_recovery(bin)? {
        return Err(crate::error::Error::postgres(
            "rejoin",
            "old primary started writable; expected recovery",
        ));
    }
    replication::wait_replay_caught_up(bin, new_primary, old_primary, Duration::from_secs(30))?;
    replication::set_synchronous_standby(bin, new_primary, slot)?;
    let epoch = replication::read_cluster_epoch(bin, new_primary)?;
    state.epoch = epoch;
    state.role = Role::Standby;
    state.primary = new_primary.name;
    state.fenced = false;
    state.accept_async = false;
    state.remain_primary_without_ack = false;
    state.store(state_path)?;
    Ok(())
}
