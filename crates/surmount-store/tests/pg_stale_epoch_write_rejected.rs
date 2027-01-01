//! Named Heartwood T2 contract: a write carrying the previous epoch fails.

mod common;

use surmount_store::types::{Epoch, FenceToken, NodeId, SlotColor};

#[test]
fn pg_stale_epoch_write_rejected() {
    let cluster = common::TestCluster::single().expect("PostgreSQL 18 dest");
    let pool = cluster.connect_pool(&cluster.primary).expect("pool");
    pool.write_kv(1, "k1", "v1").expect("epoch 1 write");

    let store = cluster.connect_store(&cluster.primary).expect("HaStore");
    store
        .install_fence(&FenceToken {
            epoch: Epoch(2),
            writer: NodeId::Surmount2,
            slot: SlotColor::Green,
            lease_id: "promote".to_string(),
        })
        .expect("install epoch 2 fence");

    let err = pool
        .write_kv(1, "k2", "stale")
        .expect_err("stale epoch write must fail");
    assert!(
        err.is_stale_epoch() || err.to_string().contains("stale epoch"),
        "expected stale epoch, got {err}"
    );
}
