use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;

use chrono::NaiveDateTime;
use postgres::types::ToSql;
use postgres::{Client, NoTls, Transaction};
use rusqlite::types::Value;
use rusqlite::{Connection, OpenFlags};

use crate::database_url::assert_postgres_runtime_url;
use crate::digest::{TableDigest, canonical_cell, compare_digests, digest_rows};
use crate::error::{MigrateError, Result};
use crate::schema::{is_internal_sqlite_table, preferred_then_rest, quote_ident};
use crate::types::{PgParam, convert_sqlite_value};

#[derive(Debug, Clone)]
pub struct MigrateRequest {
    pub sqlite_path: PathBuf,
    pub database_url: String,
}

#[derive(Debug, Clone, Default)]
pub struct MigrateReport {
    pub tables: Vec<TableDigest>,
}

struct PgCol {
    name: String,
    pg_type: String,
}

/// Copy typed SQLite rows into PostgreSQL in foreign-key order.
pub fn migrate(req: &MigrateRequest) -> Result<MigrateReport> {
    migrate_with_fault(req, None)
}

pub fn verify(req: &MigrateRequest) -> Result<MigrateReport> {
    assert_postgres_runtime_url(&req.database_url)?;
    let sqlite = open_sqlite(&req.sqlite_path)?;
    let mut client = Client::connect(&req.database_url, NoTls)?;
    let mut tx = client.transaction()?;
    let tables = ordered_tables(&sqlite)?;
    let mut source = Vec::new();
    let mut dest = Vec::new();
    for table in &tables {
        if !pg_table_exists(&mut tx, table)? {
            continue;
        }
        let cols = aligned_cols(&sqlite, &mut tx, table)?;
        source.push(sqlite_digest(&sqlite, table, &cols)?);
        dest.push(pg_digest(&mut tx, table, &cols)?);
    }
    compare_digests(&source, &dest)?;
    Ok(MigrateReport { tables: dest })
}

pub fn migrate_with_fault(req: &MigrateRequest, fail_after: Option<&str>) -> Result<MigrateReport> {
    assert_postgres_runtime_url(&req.database_url)?;
    let sqlite = open_sqlite(&req.sqlite_path)?;
    let mut client = Client::connect(&req.database_url, NoTls)?;
    let mut tx = client.transaction()?;
    let tables = ordered_tables(&sqlite)?;
    let mut report = Vec::new();
    for table in &tables {
        if !pg_table_exists(&mut tx, table)? {
            continue;
        }
        report.push(copy_table(&sqlite, &mut tx, table)?);
        if fail_after == Some(table.as_str()) {
            return Err(MigrateError::fail(format!(
                "injected fault after table {table}"
            )));
        }
    }
    reset_sequences(&mut tx, &tables)?;
    tx.commit()?;
    Ok(MigrateReport { tables: report })
}

fn open_sqlite(path: &std::path::Path) -> Result<Connection> {
    Ok(Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?)
}

fn sqlite_user_tables(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT name FROM sqlite_master WHERE type = 'table'")?;
    let names = stmt.query_map([], |row| row.get::<_, String>(0))?;
    let mut out = Vec::new();
    for name in names {
        let name = name?;
        if !is_internal_sqlite_table(&name) {
            out.push(name);
        }
    }
    Ok(out)
}

fn ordered_tables(conn: &Connection) -> Result<Vec<String>> {
    let names = sqlite_user_tables(conn)?;
    let preferred: HashSet<&str> = crate::schema::PREFERRED_TABLE_ORDER
        .iter()
        .copied()
        .collect();
    let rest: Vec<String> = names
        .iter()
        .filter(|n| !preferred.contains(n.as_str()))
        .cloned()
        .collect();
    let rest = topo_sort(conn, rest)?;
    Ok(preferred_then_rest(&names, rest))
}

fn topo_sort(conn: &Connection, tables: Vec<String>) -> Result<Vec<String>> {
    let set: HashSet<String> = tables.iter().cloned().collect();
    let mut indeg: HashMap<String, usize> = tables.iter().map(|t| (t.clone(), 0)).collect();
    let mut kids: HashMap<String, Vec<String>> = HashMap::new();
    for child in &tables {
        for parent in sqlite_fk_parents(conn, child)? {
            if set.contains(&parent) && parent != *child {
                kids.entry(parent.clone()).or_default().push(child.clone());
                *indeg.entry(child.clone()).or_default() += 1;
            }
        }
    }
    let mut ready: Vec<String> = tables
        .iter()
        .filter(|t| indeg.get(*t).copied().unwrap_or(0) == 0)
        .cloned()
        .collect();
    ready.sort();
    let mut q: VecDeque<String> = ready.into();
    let mut out = Vec::new();
    while let Some(t) = q.pop_front() {
        out.push(t.clone());
        if let Some(cs) = kids.remove(&t) {
            let mut next = Vec::new();
            for c in cs {
                if let Some(d) = indeg.get_mut(&c) {
                    *d = d.saturating_sub(1);
                    if *d == 0 {
                        next.push(c);
                    }
                }
            }
            next.sort();
            q.extend(next);
        }
    }
    if out.len() != tables.len() {
        let mut leftover: Vec<_> = tables.into_iter().filter(|t| !out.contains(t)).collect();
        leftover.sort();
        out.extend(leftover);
    }
    Ok(out)
}

fn sqlite_fk_parents(conn: &Connection, table: &str) -> Result<Vec<String>> {
    let sql = format!("PRAGMA foreign_key_list({})", quote_ident(table));
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query([])?;
    let mut parents = Vec::new();
    while let Some(row) = rows.next()? {
        let parent: String = row.get(2)?;
        parents.push(parent);
    }
    Ok(parents)
}

fn pg_table_exists(tx: &mut Transaction<'_>, table: &str) -> Result<bool> {
    let row = tx.query_one(
        "SELECT EXISTS (
            SELECT 1 FROM information_schema.tables
            WHERE table_schema = 'public' AND table_name = $1
         )",
        &[&table],
    )?;
    Ok(row.get(0))
}

fn pg_columns(tx: &mut Transaction<'_>, table: &str) -> Result<Vec<PgCol>> {
    let rows = tx.query(
        "SELECT column_name, data_type, udt_name
         FROM information_schema.columns
         WHERE table_schema = 'public' AND table_name = $1
         ORDER BY ordinal_position",
        &[&table],
    )?;
    let mut out = Vec::new();
    for row in rows {
        let name: String = row.get(0);
        let data_type: String = row.get(1);
        let udt: String = row.get(2);
        out.push(PgCol {
            name,
            pg_type: normalize_pg_type(&data_type, &udt),
        });
    }
    Ok(out)
}

fn normalize_pg_type(data_type: &str, udt: &str) -> String {
    let d = data_type.to_ascii_lowercase();
    let u = udt.to_ascii_lowercase();
    if d.contains("timestamp") || u.contains("timestamp") {
        return "timestamp".into();
    }
    if u == "bool" || d == "boolean" {
        return "boolean".into();
    }
    if u == "bytea" || d == "bytea" {
        return "bytea".into();
    }
    u
}

fn sqlite_columns(conn: &Connection, table: &str) -> Result<Vec<String>> {
    let sql = format!("PRAGMA table_info({})", quote_ident(table));
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query([])?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        let name: String = row.get(1)?;
        out.push(name);
    }
    Ok(out)
}

fn aligned_cols(sqlite: &Connection, tx: &mut Transaction<'_>, table: &str) -> Result<Vec<PgCol>> {
    let dest = pg_columns(tx, table)?;
    let src = sqlite_columns(sqlite, table)?;
    let set: HashSet<String> = src.into_iter().collect();
    Ok(dest.into_iter().filter(|c| set.contains(&c.name)).collect())
}

fn copy_table(sqlite: &Connection, tx: &mut Transaction<'_>, table: &str) -> Result<TableDigest> {
    let cols = aligned_cols(sqlite, tx, table)?;
    if cols.is_empty() {
        return Ok(digest_rows(table, &[]));
    }
    let select_list = cols
        .iter()
        .map(|c| quote_ident(&c.name))
        .collect::<Vec<_>>()
        .join(", ");
    let select_sql = format!("SELECT {select_list} FROM {}", quote_ident(table));
    let mut stmt = sqlite.prepare(&select_sql)?;
    let mut rows = stmt.query([])?;
    let placeholders = (1..=cols.len())
        .map(|i| format!("${i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let insert_sql = format!(
        "INSERT INTO {} ({select_list}) VALUES ({placeholders})",
        quote_ident(table)
    );
    let mut canon_rows: Vec<Vec<String>> = Vec::new();
    while let Some(row) = rows.next()? {
        let mut params = Vec::with_capacity(cols.len());
        for (i, col) in cols.iter().enumerate() {
            let value: Value = row.get(i)?;
            params.push(convert_sqlite_value(value, &col.pg_type)?);
        }
        let refs: Vec<&(dyn ToSql + Sync)> = params.iter().map(|p| p as _).collect();
        tx.execute(&insert_sql, refs.as_slice())?;
        canon_rows.push(params.iter().map(canonical_cell).collect());
    }
    canon_rows.sort();
    Ok(digest_rows(table, &canon_rows))
}

fn sqlite_digest(sqlite: &Connection, table: &str, cols: &[PgCol]) -> Result<TableDigest> {
    if cols.is_empty() {
        return Ok(digest_rows(table, &[]));
    }
    let select_list = cols
        .iter()
        .map(|c| quote_ident(&c.name))
        .collect::<Vec<_>>()
        .join(", ");
    let select_sql = format!("SELECT {select_list} FROM {}", quote_ident(table));
    let mut stmt = sqlite.prepare(&select_sql)?;
    let mut rows = stmt.query([])?;
    let mut canon_rows: Vec<Vec<String>> = Vec::new();
    while let Some(row) = rows.next()? {
        let mut cells = Vec::with_capacity(cols.len());
        for (i, col) in cols.iter().enumerate() {
            let value: Value = row.get(i)?;
            let param = convert_sqlite_value(value, &col.pg_type)?;
            cells.push(canonical_cell(&param));
        }
        canon_rows.push(cells);
    }
    canon_rows.sort();
    Ok(digest_rows(table, &canon_rows))
}

fn pg_digest(tx: &mut Transaction<'_>, table: &str, cols: &[PgCol]) -> Result<TableDigest> {
    if cols.is_empty() {
        return Ok(digest_rows(table, &[]));
    }
    let select_list = cols
        .iter()
        .map(|c| quote_ident(&c.name))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!("SELECT {select_list} FROM {}", quote_ident(table));
    let rows = tx.query(&sql, &[])?;
    let mut canon_rows: Vec<Vec<String>> = Vec::new();
    for row in rows {
        let mut cells = Vec::with_capacity(cols.len());
        for (i, col) in cols.iter().enumerate() {
            cells.push(canonical_cell(&pg_cell(&row, i, &col.pg_type)?));
        }
        canon_rows.push(cells);
    }
    canon_rows.sort();
    Ok(digest_rows(table, &canon_rows))
}

fn pg_cell(row: &postgres::Row, i: usize, pg_type: &str) -> Result<PgParam> {
    let ty = pg_type.to_ascii_lowercase();
    if ty == "bool" || ty == "boolean" {
        let v: Option<bool> = row.try_get(i)?;
        return Ok(v.map(PgParam::Bool).unwrap_or(PgParam::Null));
    }
    if ty == "bytea" {
        let v: Option<Vec<u8>> = row.try_get(i)?;
        return Ok(v.map(PgParam::Bytes).unwrap_or(PgParam::Null));
    }
    if ty.contains("timestamp") {
        let v: Option<NaiveDateTime> = row.try_get(i)?;
        return Ok(v.map(PgParam::Timestamp).unwrap_or(PgParam::Null));
    }
    if ty == "int2" || ty == "smallint" {
        let v: Option<i16> = row.try_get(i)?;
        return Ok(v
            .map(|x| PgParam::I64(i64::from(x)))
            .unwrap_or(PgParam::Null));
    }
    if ty == "int4" || ty == "integer" {
        let v: Option<i32> = row.try_get(i)?;
        return Ok(v
            .map(|x| PgParam::I64(i64::from(x)))
            .unwrap_or(PgParam::Null));
    }
    if ty == "int8" || ty == "bigint" || ty == "oid" {
        let v: Option<i64> = row.try_get(i)?;
        return Ok(v.map(PgParam::I64).unwrap_or(PgParam::Null));
    }
    if ty == "float4" {
        let v: Option<f32> = row.try_get(i)?;
        return Ok(v
            .map(|x| PgParam::F64(f64::from(x)))
            .unwrap_or(PgParam::Null));
    }
    if ty == "float8" || ty == "real" || ty.contains("double") || ty == "numeric" {
        let v: Option<f64> = row.try_get(i)?;
        return Ok(v.map(PgParam::F64).unwrap_or(PgParam::Null));
    }
    let v: Option<String> = row.try_get(i)?;
    Ok(v.map(PgParam::Text).unwrap_or(PgParam::Null))
}

fn reset_sequences(tx: &mut Transaction<'_>, tables: &[String]) -> Result<()> {
    for table in tables {
        if !pg_table_exists(tx, table)? {
            continue;
        }
        let seqs = tx.query(
            "SELECT a.attname,
                    pg_get_serial_sequence(
                      quote_ident(n.nspname) || '.' || quote_ident(c.relname),
                      a.attname
                    )
             FROM pg_class c
             JOIN pg_namespace n ON n.oid = c.relnamespace
             JOIN pg_attribute a ON a.attrelid = c.oid
             WHERE n.nspname = 'public' AND c.relname = $1
               AND a.attnum > 0 AND NOT a.attisdropped",
            &[&table.as_str()],
        )?;
        for row in seqs {
            let col: String = row.get(0);
            let seq: Option<String> = row.get(1);
            let Some(seq) = seq else {
                continue;
            };
            let max_sql = format!(
                "SELECT COALESCE(MAX({}), 0)::bigint FROM {}",
                quote_ident(&col),
                quote_ident(table)
            );
            let max: i64 = tx.query_one(&max_sql, &[])?.get(0);
            if max > 0 {
                let escaped = seq.replace('\'', "''");
                let sql = format!("SELECT setval('{escaped}', $1, true)");
                tx.execute(&sql, &[&max])?;
            }
        }
    }
    Ok(())
}
