//! Named Arti L2-2D contract: no acknowledgement before a second durable copy.

mod common;

#[test]
fn ha_db_ack_requires_synchronous_replica() {
    let cluster = common::TestCluster::pair().expect("PostgreSQL 18 dest pair");
    let pool = cluster
        .connect_pool(&cluster.primary)
        .expect("primary pool");
    pool.write_kv(1, "ack", "replica")
        .expect("ack with replica");
    let on_standby = cluster
        .standby()
        .psql(&cluster.bin, "SELECT v FROM ha.dest_kv WHERE k = 'ack';")
        .expect("standby row");
    assert_eq!(on_standby, "replica");

    cluster
        .standby()
        .stop_fast(&cluster.bin)
        .expect("stop replica");
    pool.set_statement_timeout_ms(2_000)
        .expect("timeout without replica");
    let err = pool
        .write_kv(1, "no-ack", "must-wait")
        .expect_err("commit must not return without a synchronous replica");
    let msg = err.to_string();
    assert!(
        msg.contains("timeout")
            || msg.contains("canceling statement")
            || msg.contains("synchronous_commit"),
        "expected replica wait failure, got {err}"
    );
}
