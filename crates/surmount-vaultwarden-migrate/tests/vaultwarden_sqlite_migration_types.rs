//! Heartwood 7.6 / T10: vaultwarden_sqlite_migration_types
//! Boolean, binary, timestamp, and sequence fixtures survive migration.

mod common;

use chrono::NaiveDateTime;
use surmount_vaultwarden_migrate::{MigrateRequest, migrate};

#[test]
fn vaultwarden_sqlite_migration_types() {
    let pg = common::PgCluster::start("types");
    let mut client = pg.connect();
    common::create_postgres_type_schema(&mut client);

    let sqlite = pg.dir.join("db.sqlite3");
    common::write_sqlite_type_fixture(&sqlite);

    let req = MigrateRequest {
        sqlite_path: sqlite,
        database_url: pg.database_url(),
    };
    migrate(&req).expect("migrate");

    let enabled: bool = client
        .query_one("SELECT enabled FROM users WHERE uuid = $1", &[&"u1"])
        .expect("user row")
        .get(0);
    assert!(
        enabled,
        "boolean fixture must survive as PostgreSQL boolean true"
    );

    let created_at: NaiveDateTime = client
        .query_one("SELECT created_at FROM users WHERE uuid = $1", &[&"u1"])
        .unwrap()
        .get(0);
    let expected =
        NaiveDateTime::parse_from_str("2026-01-02 03:04:05", "%Y-%m-%d %H:%M:%S").unwrap();
    assert_eq!(
        created_at, expected,
        "timestamp fixture must survive migration"
    );

    let hash: Vec<u8> = client
        .query_one("SELECT password_hash FROM users WHERE uuid = $1", &[&"u1"])
        .unwrap()
        .get(0);
    assert_eq!(
        hash,
        vec![0xde, 0xad, 0xbe, 0xef],
        "binary fixture must survive migration"
    );

    let count: i64 = client
        .query_one("SELECT COUNT(*) FROM seq_items", &[])
        .unwrap()
        .get(0);
    assert_eq!(count, 2, "sequence-backed child rows must copy");

    let ids: Vec<i32> = client
        .query("SELECT id FROM seq_items ORDER BY id", &[])
        .unwrap()
        .into_iter()
        .map(|r| r.get(0))
        .collect();
    assert_eq!(
        ids,
        vec![1, 2],
        "copied INTEGER PRIMARY KEY values must be kept"
    );

    let next: i64 = client
        .query_one(
            "SELECT nextval(pg_get_serial_sequence('seq_items', 'id'))",
            &[],
        )
        .unwrap()
        .get(0);
    assert_eq!(
        next, 3,
        "PostgreSQL sequence must continue after the copied rowids"
    );

    let payload: Vec<u8> = client
        .query_one("SELECT payload FROM seq_items WHERE id = 1", &[])
        .unwrap()
        .get(0);
    assert_eq!(payload, vec![0x00, 0xff], "child blob must survive");
}
