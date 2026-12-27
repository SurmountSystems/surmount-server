//! Named Heartwood T2 contract: cutting the inter-node link leaves at most
//! one writable primary. The original primary must self-fence; the standby
//! must promote. A frozen pair (one writable primary, no controller) is not
//! this contract.

mod common;

use surmount_pg_ha::state::ClusterState;

#[test]
fn pg_partition_never_two_primaries() {
    let mut cluster = common::TestCluster::bootstrap().expect("PostgreSQL 18 dest cluster");
    cluster
        .spawn_controller_and_watchdog()
        .expect("start controller");
    cluster.cut_lease_sockets().expect("cut lease sockets");
    cluster.sleep_promote_window();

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
        "surmount-1 must self-fence when the lease path is cut"
    );
    assert!(
        cluster
            .standby
            .is_writable(&cluster.bin)
            .expect("standby writable check"),
        "surmount-2 must promote after promote_after without a valid lease"
    );
    let sstate = ClusterState::load(&cluster.standby_state).expect("standby state after promote");
    assert!(
        !sstate.accept_async,
        "unsigned partition promote must not enable async"
    );
    assert!(
        sstate.remain_primary_without_ack,
        "promoted surmount-2 must remain primary until a standby acks"
    );
    assert_eq!(n, 1, "exactly one writable primary after partition");
}
