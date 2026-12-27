//! Named Arti L2-2D contract: the database rejects writes from a fenced node.

mod common;

use surmount_store::types::{
    Epoch, FenceToken, HaPhase, NodeId, ProbeSample, SlotColor, StoreConfig,
};

#[test]
fn ha_db_fencing_prevents_two_writers() {
    let cluster = common::TestCluster::single().expect("PostgreSQL 18 dest");
    let primary = cluster
        .connect_pool(&cluster.primary)
        .expect("primary pool");
    primary
        .write_kv(1, "owner", "surmount-1")
        .expect("writer 1");

    let store = cluster.connect_store(&cluster.primary).expect("HaStore");
    let token = FenceToken {
        epoch: Epoch(2),
        writer: NodeId::Surmount2,
        slot: SlotColor::Green,
        lease_id: "fence-two".to_string(),
    };
    store.install_fence(&token).expect("surmount-2 takes fence");
    let fence = store.current_fence().expect("current fence");
    assert_eq!(fence.writer, NodeId::Surmount2);
    assert_eq!(fence.epoch, Epoch(2));

    let fenced = primary
        .write_kv(2, "owner", "still-1")
        .expect_err("surmount-1 must not write after fence");
    assert!(
        fenced.is_fenced() || fenced.to_string().contains("fenced:"),
        "expected fenced, got {fenced}"
    );

    let mut cfg = cluster.primary.store_config();
    cfg.node = NodeId::Surmount2;
    let winner = surmount_store::PgPool::connect(&cfg).expect("surmount-2 pool");
    winner
        .write_kv(2, "owner", "surmount-2")
        .expect("new writer");
    assert_eq!(
        winner.read_kv("owner").expect("read").as_deref(),
        Some("surmount-2")
    );

    store
        .record_transition(
            HaPhase::Fencing,
            HaPhase::StablePrimary,
            &token,
            "dest fence",
        )
        .expect("transition");
    store
        .write_probe_samples(&[ProbeSample {
            observer: "dest".to_string(),
            node: NodeId::Surmount2,
            service: "postgresql".to_string(),
            path: "/health".to_string(),
            observed_at: 1,
            ok: true,
            latency_ms: 1,
            epoch: Some(Epoch(2)),
            slot: Some(SlotColor::Green),
            detail: None,
        }])
        .expect("probe");
    let snap = store.status_snapshot().expect("snapshot");
    assert_eq!(snap.active_node, NodeId::Surmount2);
    let pos = store.sync_position().expect("lsn");
    assert!(!pos.lsn.is_empty());
    let _ = StoreConfig::unix(NodeId::Surmount1, "/tmp", 5432);
}
