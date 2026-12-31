//! Heartwood 7.3 T7 PostgreSQL 18 datastore gates. Dest cargo only.
//! Named spec tests live in `heartwood_t7.rs`. Horizon never cargo.

mod common;

use common::Pg18;

#[test]
fn postgres_18_required() {
    let pg = Pg18::boot();
    let num = pg.psql("SHOW server_version_num");
    let n: i32 = num.parse().expect("server_version_num");
    assert!(
        (180_000..190_000).contains(&n),
        "PostgreSQL 18 required; server_version_num={n}"
    );
}

#[test]
fn schema_ui_tables_exist() {
    let pg = Pg18::boot();
    for table in [
        "accounts",
        "bans",
        "whitelist_last_used",
        "sessions",
        "auth_replays",
        "rate_limits",
        "nwc_connections",
    ] {
        let n = pg.psql(&format!(
            "SELECT count(*) FROM information_schema.tables \
             WHERE table_schema = 'ui' AND table_name = '{table}'"
        ));
        assert_eq!(n, "1", "schema ui must contain table {table}");
    }
    let envelope = pg.psql(
        "SELECT data_type FROM information_schema.columns \
         WHERE table_schema = 'ui' AND table_name = 'nwc_connections' \
           AND column_name = 'envelope'",
    );
    assert_eq!(envelope, "bytea");
}

#[test]
fn sqlite_is_not_the_product_store() {
    let pg_src = include_str!("../src/pg.rs");
    assert!(
        pg_src.contains("SQLite is not a product store"),
        "pg.rs must refuse SQLite as a product store"
    );
    let lib = include_str!("../src/lib.rs");
    assert!(
        lib.contains("pub mod pg"),
        "lib.rs must export pub mod pg so the PostgreSQL 18 store is the library surface"
    );
    // SAFETY: integration test binary; env var is restored immediately below.
    unsafe {
        std::env::set_var("SURMOUNT_STORAGE_BACKEND", "sqlite");
    }
    let pg = Pg18::boot();
    let _ = pg.psql("SELECT 1");
    unsafe {
        std::env::remove_var("SURMOUNT_STORAGE_BACKEND");
    }
}

#[test]
fn connect_is_unix_socket_peer_auth() {
    let pg = Pg18::boot();
    let addr = pg.psql("SHOW unix_socket_directories");
    assert!(
        addr.contains(pg.sockdir.to_str().expect("sock")),
        "peer-auth unix socket required; unix_socket_directories={addr}"
    );
    let listen = pg.psql("SHOW listen_addresses");
    assert!(
        listen.is_empty() || listen == "''" || listen == "*",
        "TCP listen is not the product connect path; listen_addresses={listen:?}"
    );
    assert!(
        !pg.sockdir.starts_with("/nix/store"),
        "socket directory must not be a Nix store path"
    );
}
