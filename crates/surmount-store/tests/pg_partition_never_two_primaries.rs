//! Named Heartwood T2 contract: cutting the link leaves at most one writable
//! primary.

mod common;

use surmount_store::types::{Epoch, FenceToken, NodeId, SlotColor};

#[test]
fn pg_partition_never_two_primaries() {
    let cluster = common::TestCluster::pair().expect("PostgreSQL 18 dest pair");
    cluster
        .primary
        .stop_immediate(&cluster.bin)
        .expect("cut primary (partition)");
    cluster.standby().promote(&cluster.bin).expect("promote");
    cluster
        .clear_sync_standby(cluster.standby())
        .expect("clear sync names");

    let mut cfg = cluster.standby().store_config();
    cfg.node = NodeId::Surmount2;
    let store = surmount_store::connect(&cfg).expect("HaStore");
    store
        .install_fence(&FenceToken {
            epoch: Epoch(2),
            writer: NodeId::Surmount2,
            slot: SlotColor::Green,
            lease_id: "partition".to_string(),
        })
        .expect("fence");

    let n = cluster.writable_count().expect("count writable primaries");
    assert!(
        n <= 1,
        "partition left {n} writable primaries; Heartwood T2 forbids two"
    );
    assert!(
        !cluster
            .primary
            .is_writable(&cluster.bin)
            .expect("old primary writable check"),
        "surmount-1 must not stay writable after the cut"
    );
    assert!(
        cluster
            .standby()
            .is_writable(&cluster.bin)
            .expect("standby writable check"),
        "surmount-2 must promote"
    );
    assert_eq!(n, 1, "exactly one writable primary after partition");
}
