//! Named Heartwood T2 contract: a write carrying the previous epoch fails.

mod common;

use surmount_pg_ha::promote;
use surmount_pg_ha::state::ClusterState;

#[test]
fn pg_stale_epoch_write_rejected() {
    let cluster = common::TestCluster::bootstrap().expect("PostgreSQL 18 dest cluster");
    cluster
        .write_kv_on_primary(1, "k1", "v1")
        .expect("epoch 1 write");

    cluster
        .primary
        .stop_fast(&cluster.bin)
        .expect("stop primary");
    let mut state = ClusterState::load(&cluster.standby_state).expect("standby state");
    promote::promote_standby(
        &cluster.bin,
        &cluster.standby,
        &cluster.standby_state,
        &mut state,
    )
    .expect("promote bumps ha.cluster_epoch");

    let err = cluster
        .write_kv_on_primary(1, "k2", "stale")
        .or_else(|_| {
            surmount_pg_ha::replication::write_with_epoch(
                &cluster.bin,
                &cluster.standby,
                1,
                "k2",
                "stale",
            )
        })
        .expect_err("stale epoch write must fail");
    assert!(
        err.is_stale_epoch() || err.to_string().contains("stale epoch"),
        "expected stale epoch, got {err}"
    );
}
