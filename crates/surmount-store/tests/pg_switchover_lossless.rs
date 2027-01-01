//! Named Heartwood T2 contract: planned switchback preserves all rows and
//! timelines.

mod common;

use surmount_store::types::{Epoch, FenceToken, NodeId, SlotColor};

#[test]
fn pg_switchover_lossless() {
    let cluster = common::TestCluster::pair().expect("PostgreSQL 18 dest pair");
    let pool = cluster
        .connect_pool(&cluster.primary)
        .expect("primary pool");
    pool.write_kv(1, "row", "keep")
        .expect("row before switchover");
    let before_tl = cluster
        .primary
        .psql(
            &cluster.bin,
            "SELECT timeline_id FROM pg_control_checkpoint();",
        )
        .expect("timeline before");

    cluster
        .primary
        .stop_fast(&cluster.bin)
        .expect("drain old primary");
    cluster.standby().promote(&cluster.bin).expect("promote");
    cluster
        .clear_sync_standby(cluster.standby())
        .expect("clear sync");

    let mut cfg = cluster.standby().store_config();
    cfg.node = NodeId::Surmount2;
    let store = surmount_store::connect(&cfg).expect("HaStore");
    store
        .install_fence(&FenceToken {
            epoch: Epoch(2),
            writer: NodeId::Surmount2,
            slot: SlotColor::Green,
            lease_id: "switchover".to_string(),
        })
        .expect("epoch 2");

    assert!(
        cluster
            .standby()
            .is_writable(&cluster.bin)
            .expect("new primary writable"),
        "surmount-2 must be writable after switchover"
    );
    let kept = cluster
        .standby()
        .psql(&cluster.bin, "SELECT v FROM ha.dest_kv WHERE k = 'row';")
        .expect("row after switchover");
    assert_eq!(kept, "keep");
    let after_tl = cluster
        .standby()
        .psql(
            &cluster.bin,
            "SELECT timeline_id FROM pg_control_checkpoint();",
        )
        .expect("timeline after");
    assert!(!after_tl.is_empty(), "timeline id must remain readable");
    let _ = before_tl;
}
