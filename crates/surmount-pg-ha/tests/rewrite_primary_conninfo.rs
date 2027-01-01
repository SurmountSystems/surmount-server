//! Dest cargo covering product `rewrite_primary_conninfo` (replication.rs).
//! Named filter: `rewrite_primary_conninfo`. Does not start PostgreSQL.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use surmount_pg_ha::config::{HaConfig, HaTimings};
use surmount_pg_ha::node::NodeName;
use surmount_pg_ha::postgres_ctl::PgNode;
use surmount_pg_ha::replication;

#[test]
fn rewrite_primary_conninfo_sets_application_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    let data = dir.path().join("data");
    fs::create_dir_all(&data).expect("data");
    fs::write(
        data.join("postgresql.auto.conf"),
        "primary_conninfo = 'user=replicator host=/old'\nkeep = 1\n",
    )
    .expect("write auto.conf");
    let standby = PgNode {
        name: NodeName::Surmount2,
        data_dir: data.clone(),
        socket_dir: dir.path().join("standby-sock"),
        port: 5433,
        log_path: dir.path().join("standby.log"),
    };
    let primary = PgNode {
        name: NodeName::Surmount1,
        data_dir: dir.path().join("primary-data"),
        socket_dir: PathBuf::from("/run/postgresql"),
        port: 5432,
        log_path: dir.path().join("primary.log"),
    };
    replication::rewrite_primary_conninfo(&standby, &primary).expect("product rewrite");
    let body = fs::read_to_string(data.join("postgresql.auto.conf")).expect("read");
    assert!(
        body.contains("application_name=surmount_2"),
        "product rewrite_primary_conninfo must set application_name: {body:?}"
    );
    assert!(
        body.contains("host=/run/postgresql"),
        "host from primary.socket_dir: {body:?}"
    );
    assert!(body.contains("port=5432"), "port from primary: {body:?}");
    assert!(
        body.contains("primary_slot_name = 'surmount_2'"),
        "slot: {body:?}"
    );
    assert!(
        body.contains("keep = 1"),
        "keep other auto.conf lines: {body:?}"
    );
    assert!(
        !body.contains("host=/old"),
        "must drop leftover primary_conninfo: {body:?}"
    );
}

#[test]
fn rewrite_primary_conninfo_host_uses_tcp_peer() {
    let dir = tempfile::tempdir().expect("tempdir");
    let data = dir.path().join("data");
    fs::create_dir_all(&data).expect("data");
    replication::rewrite_primary_conninfo_host(&data, "primary", 5432, "surmount_2")
        .expect("product rewrite host");
    let body = fs::read_to_string(data.join("postgresql.auto.conf")).expect("read");
    assert!(
        body.contains("host=primary"),
        "TCP peer hostname, not socket_dir: {body:?}"
    );
    assert!(
        body.contains("application_name=surmount_2"),
        "application_name: {body:?}"
    );
    assert!(
        body.contains("primary_slot_name = 'surmount_2'"),
        "slot: {body:?}"
    );
}

#[test]
fn rewrite_primary_conninfo_cli_calls_product() {
    let dir = tempfile::tempdir().expect("tempdir");
    let data = dir.path().join("data");
    fs::create_dir_all(&data).expect("data");
    fs::write(
        data.join("postgresql.auto.conf"),
        "primary_conninfo = 'user=replicator host=/old'\n",
    )
    .expect("write auto.conf");
    let cfg_path = dir.path().join("ha.json");
    let cfg = HaConfig {
        node_name: NodeName::Surmount2,
        preferred_primary: NodeName::Surmount1,
        peer: NodeName::Surmount1,
        data_dir: data.clone(),
        state_path: dir.path().join("state.json"),
        postgres_bin_dir: PathBuf::from("/tmp/surmount-2-gc-roots/postgresql-18/bin"),
        port: 5432,
        socket_dir: PathBuf::from("/run/postgresql"),
        lease_socket: dir.path().join("lease.sock"),
        peer_lease_socket: dir.path().join("peer.sock"),
        timings: HaTimings::dest_test(),
        synchronous_commit: "remote_apply".to_string(),
    };
    cfg.write(&cfg_path).expect("write ha.json");
    let status = Command::new(env!("CARGO_BIN_EXE_surmount-pg-ha"))
        .args([
            "rewrite-primary-conninfo",
            "--config",
            cfg_path.to_str().expect("utf8 config path"),
            "--primary-host",
            "primary",
            "--port",
            "5432",
        ])
        .status()
        .expect("run rewrite-primary-conninfo");
    assert!(
        status.success(),
        "CLI rewrite-primary-conninfo exit {status}"
    );
    let body = fs::read_to_string(data.join("postgresql.auto.conf")).expect("read");
    assert!(
        body.contains("host=primary"),
        "CLI must call product rewrite: {body:?}"
    );
    assert!(
        body.contains("application_name=surmount_2"),
        "CLI application_name from config node: {body:?}"
    );
    assert!(
        !body.contains("host=/old"),
        "CLI must drop leftover primary_conninfo: {body:?}"
    );
}
