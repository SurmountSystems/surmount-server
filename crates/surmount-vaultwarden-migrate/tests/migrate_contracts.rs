//! Heartwood 2.1 migrate contracts: interruption/rerun, malformed input,
//! rollback, SQLite refused as the enabled store, Nix store URL refused.

mod common;

use std::fs;

use surmount_vaultwarden_migrate::{
    MigrateRequest, assert_postgres_runtime_url, load_database_url, migrate, migrate_with_fault,
    reject_nix_store_secret_path,
};

#[test]
fn vaultwarden_sqlite_url_rejected_as_enabled_store() {
    let err = assert_postgres_runtime_url("sqlite:///var/lib/vaultwarden/db.sqlite3")
        .expect_err("sqlite url");
    assert!(err.to_string().contains("SQLite"), "got {}", err);
}

#[test]
fn vaultwarden_database_url_file_rejects_nix_store() {
    let path = std::path::Path::new("/nix/store/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-vaultwarden.env");
    let err = reject_nix_store_secret_path(path).expect_err("store path");
    assert!(err.to_string().contains("/nix/store"), "got {}", err);
}

#[test]
fn load_database_url_from_host_secret_file() {
    let dir = common::temp_dir("urlfile");
    let path = dir.join("vw.env");
    fs::write(
        &path,
        "DATABASE_URL=postgresql://vaultwarden@/vaultwarden?host=/run/postgresql\n",
    )
    .unwrap();
    let url = load_database_url(Some(&path)).unwrap();
    assert!(url.starts_with("postgresql://"));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn migrate_rejects_malformed_sqlite() {
    let pg = common::PgCluster::start("malformed");
    let garbage = pg.dir.join("not-a-db");
    fs::write(&garbage, b"this is not sqlite").unwrap();
    let req = MigrateRequest {
        sqlite_path: garbage,
        database_url: pg.database_url(),
    };
    let err = migrate(&req).expect_err("malformed sqlite");
    assert!(
        err.to_string().contains("sqlite") || err.to_string().contains("file is not a database"),
        "got {}",
        err
    );
}

#[test]
fn migrate_rollback_on_fault_then_rerun() {
    let pg = common::PgCluster::start("rollback");
    let mut client = pg.connect();
    common::create_postgres_type_schema(&mut client);
    let sqlite = pg.dir.join("db.sqlite3");
    common::write_sqlite_type_fixture(&sqlite);
    let req = MigrateRequest {
        sqlite_path: sqlite,
        database_url: pg.database_url(),
    };

    let err = migrate_with_fault(&req, Some("users")).expect_err("injected fault");
    assert!(
        err.to_string().contains("users") || err.to_string().contains("fault"),
        "got {}",
        err
    );
    let users: i64 = client
        .query_one("SELECT COUNT(*) FROM users", &[])
        .unwrap()
        .get(0);
    let items: i64 = client
        .query_one("SELECT COUNT(*) FROM seq_items", &[])
        .unwrap()
        .get(0);
    assert_eq!(users, 0, "fault must roll back parent rows");
    assert_eq!(items, 0, "fault must roll back child rows");

    migrate(&req).expect("rerun after interruption");
    let users: i64 = client
        .query_one("SELECT COUNT(*) FROM users", &[])
        .unwrap()
        .get(0);
    assert_eq!(users, 1, "rerun after rollback must copy rows");
}
