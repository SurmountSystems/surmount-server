//! Named Arti L2-2D contract: replicated data contains no host private keys.

mod common;

use surmount_store::types::{Epoch, FenceToken, HaPhase, NodeId, ProbeSample, SlotColor};

#[test]
fn ha_db_replication_excludes_private_keys() {
    let cluster = common::TestCluster::single().expect("PostgreSQL 18 dest");
    let pool = cluster.connect_pool(&cluster.primary).expect("pool");
    let err = pool
        .write_kv(1, "hostkey", common::PEM)
        .expect_err("must refuse PEM");
    assert!(
        matches!(err, surmount_store::StoreError::PrivateKey(_)),
        "expected PrivateKey, got {err}"
    );

    let store = cluster.connect_store(&cluster.primary).expect("HaStore");
    let token = FenceToken {
        epoch: Epoch(1),
        writer: NodeId::Surmount1,
        slot: SlotColor::Blue,
        lease_id: common::PEM.to_string(),
    };
    let fence_err = store
        .install_fence(&token)
        .expect_err("lease_id must not be a private key");
    assert!(matches!(
        fence_err,
        surmount_store::StoreError::PrivateKey(_)
    ));

    let good = FenceToken {
        epoch: Epoch(1),
        writer: NodeId::Surmount1,
        slot: SlotColor::Blue,
        lease_id: "bootstrap".to_string(),
    };
    let trans_err = store
        .record_transition(HaPhase::StablePrimary, HaPhase::Fencing, &good, common::PEM)
        .expect_err("transition detail must not be a private key");
    assert!(matches!(
        trans_err,
        surmount_store::StoreError::PrivateKey(_)
    ));

    let probe_err = store
        .write_probe_samples(&[ProbeSample {
            observer: "dest".to_string(),
            node: NodeId::Surmount1,
            service: "postgresql".to_string(),
            path: "/health".to_string(),
            observed_at: 1,
            ok: true,
            latency_ms: 1,
            epoch: None,
            slot: None,
            detail: Some(common::PEM.to_string()),
        }])
        .expect_err("probe detail must not be a private key");
    assert!(matches!(
        probe_err,
        surmount_store::StoreError::PrivateKey(_)
    ));

    let kv = cluster
        .primary
        .psql(
            &cluster.bin,
            "SELECT coalesce(string_agg(v, ' '), '') FROM ha.dest_kv;",
        )
        .expect("scan dest_kv");
    assert!(
        !kv.to_ascii_uppercase()
            .contains("BEGIN OPENSSH PRIVATE KEY"),
        "dest_kv leaked private key material"
    );
    let probes = cluster
        .primary
        .psql(
            &cluster.bin,
            "SELECT coalesce(string_agg(coalesce(detail, ''), ' '), '') FROM ha.probe_samples;",
        )
        .expect("scan probes");
    assert!(
        !probes
            .to_ascii_uppercase()
            .contains("BEGIN OPENSSH PRIVATE KEY"),
        "probe_samples leaked private key material"
    );
}
