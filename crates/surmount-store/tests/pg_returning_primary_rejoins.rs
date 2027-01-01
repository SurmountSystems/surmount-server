//! Named Heartwood T2 contract: old primary returns as standby without
//! overwriting new data.

mod common;

use surmount_store::types::{Epoch, FenceToken, NodeId, SlotColor};

#[test]
fn pg_returning_primary_rejoins() {
    let cluster = common::TestCluster::pair().expect("PostgreSQL 18 dest pair");
    let pool = cluster
        .connect_pool(&cluster.primary)
        .expect("primary pool");
    pool.write_kv(1, "before", "old")
        .expect("row before failover");

    cluster
        .primary
        .stop_fast(&cluster.bin)
        .expect("stop surmount-1");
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
            lease_id: "promote".to_string(),
        })
        .expect("epoch 2");
    let winner = surmount_store::PgPool::connect(&cfg).expect("new primary pool");
    winner
        .write_kv(2, "after", "new")
        .expect("row on new primary");

    cluster
        .rejoin_old_primary_as_standby()
        .expect("rejoin old primary as standby");

    assert!(
        cluster
            .primary
            .is_in_recovery(&cluster.bin)
            .expect("old primary recovery"),
        "rejoined surmount-1 must be a standby"
    );
    let after = cluster
        .standby()
        .psql(&cluster.bin, "SELECT v FROM ha.dest_kv WHERE k = 'after';")
        .expect("new primary still has new row");
    assert_eq!(after, "new");
    let replayed = cluster
        .primary
        .psql(&cluster.bin, "SELECT v FROM ha.dest_kv WHERE k = 'after';")
        .expect("standby must replay new row, not overwrite");
    assert_eq!(replayed, "new");
}
