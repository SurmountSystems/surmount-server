//! Named Heartwood T2 contract: every acknowledged transaction exists on
//! surmount-2 after promotion.

mod common;

use surmount_pg_ha::promote;
use surmount_pg_ha::state::ClusterState;

#[test]
fn pg_sync_commit_survives_primary_loss() {
    let cluster = common::TestCluster::bootstrap().expect("PostgreSQL 18 dest cluster");
    cluster
        .write_kv_on_primary(1, "ack", "survives")
        .expect("acknowledged insert with remote_apply");
    let on_standby = cluster
        .read_kv(&cluster.standby, "ack")
        .expect("standby must already have the remote_apply row");
    assert_eq!(
        on_standby, "survives",
        "synchronous_commit=remote_apply must apply before commit returns"
    );

    cluster
        .primary
        .stop_fast(&cluster.bin)
        .expect("stop surmount-1 postgres");

    let mut state = ClusterState::load(&cluster.standby_state).expect("standby state");
    promote::promote_standby(
        &cluster.bin,
        &cluster.standby,
        &cluster.standby_state,
        &mut state,
    )
    .expect("controller must promote surmount-2");

    assert!(
        cluster
            .standby
            .is_writable(&cluster.bin)
            .expect("promoted writable check"),
        "surmount-2 must leave recovery after promotion"
    );
    let after = cluster
        .read_kv(&cluster.standby, "ack")
        .expect("row after promotion");
    assert_eq!(after, "survives");
}
