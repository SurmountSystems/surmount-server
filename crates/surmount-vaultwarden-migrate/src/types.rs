use chrono::NaiveDateTime;
use postgres::types::{IsNull, ToSql, Type};
use rusqlite::types::Value;
use std::error::Error as StdError;

use crate::error::{MigrateError, Result};

/// Value ready to bind to PostgreSQL, converted from SQLite using dest types.
#[derive(Debug, Clone)]
pub enum PgParam {
    Null,
    Bool(bool),
    I64(i64),
    F64(f64),
    Text(String),
    Bytes(Vec<u8>),
    Timestamp(NaiveDateTime),
}

impl ToSql for PgParam {
    fn to_sql(
        &self,
        ty: &Type,
        out: &mut bytes::BytesMut,
    ) -> std::result::Result<IsNull, Box<dyn StdError + Sync + Send>> {
        match self {
            PgParam::Null => Ok(IsNull::Yes),
            PgParam::Bool(v) => v.to_sql(ty, out),
            PgParam::I64(v) => match *ty {
                Type::INT2 => i16::try_from(*v)
                    .map_err(|e| Box::new(e) as Box<dyn StdError + Sync + Send>)?
                    .to_sql(ty, out),
                Type::INT4 => i32::try_from(*v)
                    .map_err(|e| Box::new(e) as Box<dyn StdError + Sync + Send>)?
                    .to_sql(ty, out),
                _ => v.to_sql(ty, out),
            },
            PgParam::F64(v) => v.to_sql(ty, out),
            PgParam::Text(v) => v.to_sql(ty, out),
            PgParam::Bytes(v) => v.as_slice().to_sql(ty, out),
            PgParam::Timestamp(v) => v.to_sql(ty, out),
        }
    }

    fn accepts(ty: &Type) -> bool {
        matches!(
            *ty,
            Type::BOOL
                | Type::INT2
                | Type::INT4
                | Type::INT8
                | Type::FLOAT4
                | Type::FLOAT8
                | Type::TEXT
                | Type::VARCHAR
                | Type::BPCHAR
                | Type::BYTEA
                | Type::TIMESTAMP
                | Type::TIMESTAMPTZ
                | Type::DATE
        ) || ty.name() == "citext"
    }

    postgres::types::to_sql_checked!();
}

/// Convert a SQLite cell to the destination PostgreSQL column type.
pub fn convert_sqlite_value(value: Value, pg_type: &str) -> Result<PgParam> {
    let ty = pg_type.to_ascii_lowercase();
    if matches!(value, Value::Null) {
        return Ok(PgParam::Null);
    }
    if ty == "bool" || ty == "boolean" {
        return Ok(PgParam::Bool(sqlite_as_bool(&value)?));
    }
    if ty == "bytea" {
        return Ok(PgParam::Bytes(sqlite_as_bytes(value)));
    }
    if ty == "timestamp"
        || ty == "timestamptz"
        || ty == "timestamp without time zone"
        || ty == "timestamp with time zone"
    {
        return Ok(PgParam::Timestamp(sqlite_as_timestamp(&value)?));
    }
    if ty == "int2"
        || ty == "int4"
        || ty == "int8"
        || ty == "integer"
        || ty == "bigint"
        || ty == "smallint"
        || ty == "oid"
    {
        return Ok(PgParam::I64(sqlite_as_i64(&value)?));
    }
    if ty == "float4"
        || ty == "float8"
        || ty == "real"
        || ty == "double precision"
        || ty == "numeric"
    {
        return Ok(PgParam::F64(sqlite_as_f64(&value)?));
    }
    match value {
        Value::Text(s) => Ok(PgParam::Text(s)),
        Value::Integer(i) => Ok(PgParam::Text(i.to_string())),
        Value::Real(f) => Ok(PgParam::Text(f.to_string())),
        Value::Blob(b) => Ok(PgParam::Text(String::from_utf8_lossy(&b).into_owned())),
        Value::Null => Ok(PgParam::Null),
    }
}

fn sqlite_as_bool(value: &Value) -> Result<bool> {
    match value {
        Value::Integer(0) => Ok(false),
        Value::Integer(_) => Ok(true),
        Value::Text(s) => match s.to_ascii_lowercase().as_str() {
            "1" | "true" | "t" | "yes" => Ok(true),
            "0" | "false" | "f" | "no" => Ok(false),
            other => Err(MigrateError::fail(format!(
                "cannot convert {other:?} to boolean"
            ))),
        },
        Value::Real(f) => Ok(*f != 0.0),
        Value::Blob(_) | Value::Null => {
            Err(MigrateError::fail("cannot convert blob/null to boolean"))
        }
    }
}

fn sqlite_as_bytes(value: Value) -> Vec<u8> {
    match value {
        Value::Blob(b) => b,
        Value::Text(s) => s.into_bytes(),
        Value::Integer(i) => i.to_le_bytes().to_vec(),
        Value::Real(f) => f.to_le_bytes().to_vec(),
        Value::Null => Vec::new(),
    }
}

fn sqlite_as_i64(value: &Value) -> Result<i64> {
    match value {
        Value::Integer(i) => Ok(*i),
        Value::Text(s) => s
            .parse::<i64>()
            .map_err(|_| MigrateError::fail(format!("cannot convert {s:?} to integer"))),
        Value::Real(f) => Ok(*f as i64),
        _ => Err(MigrateError::fail("cannot convert value to integer")),
    }
}

fn sqlite_as_f64(value: &Value) -> Result<f64> {
    match value {
        Value::Real(f) => Ok(*f),
        Value::Integer(i) => Ok(*i as f64),
        Value::Text(s) => s
            .parse::<f64>()
            .map_err(|_| MigrateError::fail(format!("cannot convert {s:?} to float"))),
        _ => Err(MigrateError::fail("cannot convert value to float")),
    }
}

fn sqlite_as_timestamp(value: &Value) -> Result<NaiveDateTime> {
    match value {
        Value::Text(s) => parse_sqlite_timestamp(s),
        Value::Integer(i) => chrono::DateTime::from_timestamp(*i, 0)
            .map(|d| d.naive_utc())
            .ok_or_else(|| MigrateError::fail(format!("unix timestamp {i} is out of range"))),
        Value::Real(f) => {
            let secs = *f as i64;
            chrono::DateTime::from_timestamp(secs, 0)
                .map(|d| d.naive_utc())
                .ok_or_else(|| MigrateError::fail(format!("unix timestamp {f} is out of range")))
        }
        _ => Err(MigrateError::fail("cannot convert value to timestamp")),
    }
}

fn parse_sqlite_timestamp(s: &str) -> Result<NaiveDateTime> {
    let s = s.trim();
    let fmts = [
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M:%SZ",
        "%Y-%m-%d",
    ];
    for fmt in fmts {
        if let Ok(dt) = NaiveDateTime::parse_from_str(s, fmt) {
            return Ok(dt);
        }
        if fmt == "%Y-%m-%d"
            && let Ok(d) = chrono::NaiveDate::parse_from_str(s, fmt)
            && let Some(dt) = d.and_hms_opt(0, 0, 0)
        {
            return Ok(dt);
        }
    }
    Err(MigrateError::fail(format!("cannot parse timestamp {s:?}")))
}
