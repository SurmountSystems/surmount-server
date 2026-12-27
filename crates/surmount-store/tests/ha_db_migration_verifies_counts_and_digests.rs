//! Named Arti L2-2D contract: checksum mismatch aborts and leaves source intact.

mod common;

use std::fs;
use std::path::PathBuf;

use surmount_store::StoreError;
use surmount_store::migrate::{apply_migrations, verify_counts_and_digests};

#[test]
fn ha_db_migration_verifies_counts_and_digests() {
    let cluster = common::TestCluster::single().expect("PostgreSQL 18 dest");
    let pool = cluster.connect_pool(&cluster.primary).expect("pool");
    pool.write_kv(1, "keep", "source")
        .expect("row before mismatch");

    verify_counts_and_digests(&pool, &[surmount_store::crate_migrations_dir()])
        .expect("applied digests match files");

    let tmp = tempfile::Builder::new()
        .prefix("store-mig")
        .tempdir_in("/tmp")
        .expect("tmp");
    let ha = tmp.path().join("ha");
    fs::create_dir_all(&ha).expect("ha dir");
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("migrations/ha/0001_init.sql");
    let mut sql = fs::read_to_string(&src).expect("read 0001");
    sql.push_str("\n-- dest digest tamper\n");
    fs::write(ha.join("0001_init.sql"), sql).expect("write tamper");

    let err = apply_migrations(&pool, &[tmp.path().to_path_buf()])
        .expect_err("tampered checksum must abort");
    assert!(
        err.is_checksum_mismatch() || matches!(err, StoreError::Migration { .. }),
        "expected checksum mismatch, got {err}"
    );

    assert_eq!(
        pool.read_kv("keep").expect("source intact").as_deref(),
        Some("source")
    );
    verify_counts_and_digests(&pool, &[surmount_store::crate_migrations_dir()])
        .expect("original files still match recorded checksums");
}
