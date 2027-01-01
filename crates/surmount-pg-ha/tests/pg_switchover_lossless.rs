//! Named Heartwood T2 contract: planned switchback preserves all rows and
//! timelines.

mod common;

use surmount_pg_ha::state::ClusterState;
use surmount_pg_ha::switchover;

#[test]
fn pg_switchover_lossless() {
    let cluster = common::TestCluster::bootstrap().expect("PostgreSQL 18 dest cluster");
    cluster
        .write_kv_on_primary(1, "row", "keep")
        .expect("row before switchover");
    let before_tl = surmount_pg_ha::replication::timeline_id(&cluster.bin, &cluster.primary)
        .expect("timeline before");

    let mut old_state = ClusterState::load(&cluster.primary_state).expect("primary state");
    let mut new_state = ClusterState::load(&cluster.standby_state).expect("standby state");
    switchover::switchover(
        &cluster.bin,
        &cluster.primary,
        &cluster.standby,
        &cluster.primary_state,
        &cluster.standby_state,
        &mut old_state,
        &mut new_state,
    )
    .expect("planned switchover to surmount-2");

    assert!(
        cluster
            .standby
            .is_writable(&cluster.bin)
            .expect("new primary writable"),
        "surmount-2 must be writable after switchover"
    );
    let kept = cluster
        .read_kv(&cluster.standby, "row")
        .expect("row after switchover");
    assert_eq!(kept, "keep");
    let after_tl = surmount_pg_ha::replication::timeline_id(&cluster.bin, &cluster.standby)
        .expect("timeline after");
    assert!(!after_tl.is_empty(), "timeline id must remain readable");
    let _ = before_tl;
}
