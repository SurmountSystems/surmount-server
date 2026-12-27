//! Named Heartwood T2 contract: stopping the controller stops or fences
//! PostgreSQL before the standby promote window.

mod common;

#[test]
fn pg_controller_hang_fences_postgres() {
    let mut cluster = common::TestCluster::bootstrap().expect("PostgreSQL 18 dest cluster");
    cluster
        .spawn_controller_and_watchdog()
        .expect("controller plus watchdog");
    assert!(
        cluster.primary.is_running(&cluster.bin),
        "primary postgres must be up before the hang"
    );

    cluster
        .kill_controller()
        .expect("SIGKILL controller");
    cluster.sleep_fence_window();

    assert!(
        !cluster
            .primary
            .is_writable(&cluster.bin)
            .expect("writable after hang"),
        "watchdog must fence postgres before promote_after"
    );
    assert!(
        !cluster.primary.is_running(&cluster.bin)
            || cluster
                .primary
                .is_in_recovery(&cluster.bin)
                .unwrap_or(true),
        "postgres must be stopped or no longer a writable primary"
    );
}
