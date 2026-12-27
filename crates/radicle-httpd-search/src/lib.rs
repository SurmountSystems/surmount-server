//! PostgreSQL full-text search used by radicle-httpd.
//!
//! Generated tsvector columns and GIN indexes cover repository names,
//! descriptions, issues, patches, and selected README text. Every indexed
//! row stores visibility and RID. Public search filters authorization in SQL.

use postgres::Client;
use postgres::Error as PgError;

pub const SCHEMA_SQL: &str = include_str!("schema.sql");
pub const PUBLIC_SEARCH_SQL: &str = include_str!("public_search.sql");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub rid: String,
    pub kind: String,
    pub title: String,
}

pub fn apply_schema(client: &mut Client) -> Result<(), PgError> {
    client.batch_execute(SCHEMA_SQL)
}

pub fn public_search(client: &mut Client, query: &str) -> Result<Vec<SearchHit>, PgError> {
    let rows = client.query(PUBLIC_SEARCH_SQL, &[&query])?;
    Ok(rows
        .into_iter()
        .map(|row| SearchHit {
            rid: row.get(0),
            kind: row.get(1),
            title: row.get(2),
        })
        .collect())
}
