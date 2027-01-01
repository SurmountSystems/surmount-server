//! Named Heartwood T2 contract: old primary returns as standby without
//! overwriting new data.

mod common;

use surmount_pg_ha::promote;
use surmount_pg_ha::rejoin;
use surmount_pg_ha::state::ClusterState;

#[test]
fn pg_returning_primary_rejoins() {
    let cluster = common::TestCluster::bootstrap().expect("PostgreSQL 18 dest cluster");
    cluster
        .write_kv_on_primary(1, "before", "old")
        .expect("row before failover");
    cluster
        .primary
        .stop_fast(&cluster.bin)
        .expect("stop surmount-1");

    let mut sstate = ClusterState::load(&cluster.standby_state).expect("standby state");
    promote::promote_standby(
        &cluster.bin,
        &cluster.standby,
        &cluster.standby_state,
        &mut sstate,
    )
    .expect("promote surmount-2");

    let new_epoch = surmount_pg_ha::epoch::current(&cluster.bin, &cluster.standby)
        .expect("epoch after promote");
    surmount_pg_ha::replication::write_with_epoch(
        &cluster.bin,
        &cluster.standby,
        new_epoch,
        "after",
        "new",
    )
    .expect("row on new primary");

    let mut pstate = ClusterState::load(&cluster.primary_state).expect("old primary state");
    rejoin::rejoin_as_standby(
        &cluster.bin,
        &cluster.primary,
        &cluster.standby,
        &cluster.primary_state,
        &mut pstate,
    )
    .expect("rejoin old primary as standby");

    assert!(
        cluster
            .primary
            .is_in_recovery(&cluster.bin)
            .expect("old primary recovery"),
        "rejoined surmount-1 must be a standby"
    );
    let after = cluster
        .read_kv(&cluster.standby, "after")
        .expect("new primary still has new row");
    assert_eq!(after, "new");
    let replayed = cluster
        .read_kv(&cluster.primary, "after")
        .expect("standby must replay new row, not overwrite");
    assert_eq!(replayed, "new");
}
