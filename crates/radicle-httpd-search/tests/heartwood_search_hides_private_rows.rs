//! Spec 5.6 SEARCH: public search never returns private repository content.
//! Dest PATH must include PostgreSQL 18 initdb and postgres.

mod common;

use radicle_httpd_search::{apply_schema, public_search};

#[test]
fn heartwood_search_hides_private_rows() {
    let pg = common::PgCluster::start("hide-private");
    let mut client = pg.connect();
    apply_schema(&mut client).expect("apply FTS schema");

    let version: String = client
        .query_one("SHOW server_version", &[])
        .expect("server_version")
        .get(0);
    assert!(
        version.starts_with("18."),
        "need real PostgreSQL 18, got {version}"
    );

    client
        .execute(
            "INSERT INTO heartwood.search_documents (rid, visibility, kind, title, body)
             VALUES ($1, 'public', 'readme', $2, $3)",
            &[
                &"rad:z3gqcJUoA1n9HaHKufZs5FCSGazv5",
                &"public seed readme",
                &"PUBLICREADMEBODY searchable public text",
            ],
        )
        .expect("insert public");
    client
        .execute(
            "INSERT INTO heartwood.search_documents (rid, visibility, kind, title, body)
             VALUES ($1, 'private', 'issue', $2, $3)",
            &[
                &"rad:zPrivateRepoDoNotLeak00000001",
                &"secret issue",
                &"PRIVATESECRETTOKEN must never appear in public search",
            ],
        )
        .expect("insert private");

    let leaked = public_search(&mut client, "PRIVATESECRETTOKEN").expect("search private token");
    assert!(
        leaked.is_empty(),
        "public search returned private repository content: {leaked:?}"
    );

    let public_hits = public_search(&mut client, "PUBLICREADMEBODY").expect("search public token");
    assert_eq!(
        public_hits.len(),
        1,
        "public row must be searchable: {public_hits:?}"
    );
    assert_eq!(public_hits[0].rid, "rad:z3gqcJUoA1n9HaHKufZs5FCSGazv5");
    assert_ne!(public_hits[0].rid, "rad:zPrivateRepoDoNotLeak00000001");
}

#[test]
fn heartwood_search_pg_fts() {
    let schema = include_str!("../src/schema.sql");
    assert!(schema.contains("tsvector"), "generated tsvector column");
    assert!(schema.contains("GENERATED ALWAYS AS"), "generated column");
    assert!(schema.contains("USING GIN"), "GIN index");
    assert!(schema.contains("repository"), "index repository names");
    assert!(schema.contains("issue"), "index issues");
    assert!(schema.contains("patch"), "index patches");
    assert!(schema.contains("readme"), "index README text");
    assert!(schema.contains("visibility"), "visibility on every row");
    assert!(schema.contains("rid"), "RID on every row");
}

#[test]
fn heartwood_search_no_meilisearch() {
    let files = [
        include_str!("../src/lib.rs"),
        include_str!("../src/schema.sql"),
        include_str!("../src/public_search.sql"),
        include_str!("../Cargo.toml"),
    ];
    for text in files {
        let lower = text.to_ascii_lowercase();
        assert!(
            !lower.contains("meilisearch") && !lower.contains("meili"),
            "search crate must not mention that external search service"
        );
        assert!(!lower.contains("python3"), "no python3 in search crate");
    }
}
