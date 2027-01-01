//! Named Heartwood T2 contract: every acknowledged transaction exists on
//! surmount-2 after promotion.

mod common;

use surmount_store::types::{Epoch, FenceToken, NodeId, SlotColor};

#[test]
fn pg_sync_commit_survives_primary_loss() {
    let cluster = common::TestCluster::pair().expect("PostgreSQL 18 dest pair");
    let pool = cluster
        .connect_pool(&cluster.primary)
        .expect("primary pool");
    pool.write_kv(1, "ack", "survives")
        .expect("acknowledged insert with remote_apply");
    let on_standby = cluster
        .standby()
        .psql(&cluster.bin, "SELECT v FROM ha.dest_kv WHERE k = 'ack';")
        .expect("standby must already have the remote_apply row");
    assert_eq!(on_standby, "survives");

    cluster
        .primary
        .stop_fast(&cluster.bin)
        .expect("stop surmount-1 postgres");
    cluster.standby().promote(&cluster.bin).expect("promote");
    cluster
        .clear_sync_standby(cluster.standby())
        .expect("no replica yet");

    let mut cfg = cluster.standby().store_config();
    cfg.node = NodeId::Surmount2;
    let store = surmount_store::connect(&cfg).expect("promoted HaStore");
    store
        .install_fence(&FenceToken {
            epoch: Epoch(2),
            writer: NodeId::Surmount2,
            slot: SlotColor::Green,
            lease_id: "promote".to_string(),
        })
        .expect("epoch 2");

    assert!(
        cluster
            .standby()
            .is_writable(&cluster.bin)
            .expect("promoted writable check"),
        "surmount-2 must leave recovery after promotion"
    );
    let after = cluster
        .standby()
        .psql(&cluster.bin, "SELECT v FROM ha.dest_kv WHERE k = 'ack';")
        .expect("row after promotion");
    assert_eq!(after, "survives");
}
