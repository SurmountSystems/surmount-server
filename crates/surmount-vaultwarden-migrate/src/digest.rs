use sha2::{Digest, Sha256};

use crate::error::Result;
use crate::types::PgParam;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableDigest {
    pub table: String,
    pub row_count: u64,
    pub digest_hex: String,
}

pub fn digest_rows(table: &str, rows: &[Vec<String>]) -> TableDigest {
    let mut hasher = Sha256::new();
    hasher.update(table.as_bytes());
    hasher.update([0]);
    for row in rows {
        for cell in row {
            hasher.update(cell.as_bytes());
            hasher.update([0]);
        }
        hasher.update([1]);
    }
    TableDigest {
        table: table.to_string(),
        row_count: rows.len() as u64,
        digest_hex: hex_lower(&hasher.finalize()),
    }
}

pub fn canonical_cell(param: &PgParam) -> String {
    match param {
        PgParam::Null => "null".into(),
        PgParam::Bool(v) => format!("b:{v}"),
        PgParam::I64(v) => format!("i:{v}"),
        PgParam::F64(v) => format!("f:{v}"),
        PgParam::Text(v) => format!("t:{v}"),
        PgParam::Bytes(v) => format!("x:{}", hex_lower(v)),
        PgParam::Timestamp(v) => format!("ts:{}", v.format("%Y-%m-%d %H:%M:%S%.f")),
    }
}

pub fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub fn compare_digests(source: &[TableDigest], dest: &[TableDigest]) -> Result<()> {
    if source.len() != dest.len() {
        return Err(crate::error::MigrateError::fail(format!(
            "table count mismatch: sqlite {} postgres {}",
            source.len(),
            dest.len()
        )));
    }
    for (s, d) in source.iter().zip(dest.iter()) {
        if s.table != d.table || s.row_count != d.row_count || s.digest_hex != d.digest_hex {
            return Err(crate::error::MigrateError::fail(format!(
                "digest mismatch for table {}: sqlite {}/{} postgres {}/{}",
                s.table, s.row_count, s.digest_hex, d.row_count, d.digest_hex
            )));
        }
    }
    Ok(())
}
