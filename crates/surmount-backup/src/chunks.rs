//! Split backup plaintext under the Carbonado in-memory object cap.
//!
//! Quoted from `crates/surmount-carbonado/src/envelope.rs` (that crate's
//! INTEGRATION.md documents host keys and zstd 3/20, not this cap):
//! `pub const MAX_IN_MEMORY_OBJECT: usize = 16 * 1024 * 1024;`
//! That is 16777216 bytes. A ~25 MiB `pg_basebackup` tar (25179136 bytes)
//! is two chunks. Each chunk is a SURMOUNT-COBJ1 envelope to public keys.
//! No SMBK1. No plaintext content keys.

use surmount_carbonado::MAX_IN_MEMORY_OBJECT;

use crate::error::{Error, Result};
use crate::io;

/// Carbonado/Bao in-memory plaintext cap. Larger payloads are chunked.
pub const CHUNK_PLAINTEXT_MAX: usize = MAX_IN_MEMORY_OBJECT;

/// First line of a decoded chunk-index payload.
pub const CHUNK_INDEX_MAGIC: &str = "SURMOUNT-CHUNKS1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChunkPart {
    pub index: usize,
    pub name: String,
    pub bytes: usize,
    pub sha256_hex: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChunkIndex {
    pub chunk_max: usize,
    pub total_bytes: usize,
    pub parts: Vec<ChunkPart>,
}

/// Inclusive-exclusive byte ranges, each at most `max` bytes.
pub fn chunk_offsets(len: usize, max: usize) -> Vec<(usize, usize)> {
    if max == 0 {
        return Vec::new();
    }
    if len == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < len {
        let end = i.saturating_add(max).min(len);
        out.push((i, end));
        i = end;
    }
    out
}

pub fn part_object_name(object: &str, index: usize) -> String {
    format!("{object}.part.{index}")
}

pub fn build_chunk_index(object: &str, plaintext: &[u8]) -> Result<ChunkIndex> {
    if object.is_empty() || object.contains('/') || object.contains('\0') {
        return Err(Error::fail(format!(
            "object name {object:?} is not a single path component"
        )));
    }
    let ranges = chunk_offsets(plaintext.len(), CHUNK_PLAINTEXT_MAX);
    if ranges.len() < 2 {
        return Err(Error::fail(
            "chunk index is only for payloads larger than CHUNK_PLAINTEXT_MAX".into(),
        ));
    }
    let mut parts = Vec::with_capacity(ranges.len());
    for (i, (start, end)) in ranges.iter().copied().enumerate() {
        let slice = &plaintext[start..end];
        if slice.len() > CHUNK_PLAINTEXT_MAX {
            return Err(Error::fail(format!(
                "chunk {i} is {} bytes; Carbonado max is {CHUNK_PLAINTEXT_MAX}",
                slice.len()
            )));
        }
        parts.push(ChunkPart {
            index: i,
            name: part_object_name(object, i),
            bytes: slice.len(),
            sha256_hex: io::sha256_hex(slice),
        });
    }
    Ok(ChunkIndex {
        chunk_max: CHUNK_PLAINTEXT_MAX,
        total_bytes: plaintext.len(),
        parts,
    })
}

pub fn encode_chunk_index(index: &ChunkIndex) -> String {
    let mut body = String::new();
    body.push_str(CHUNK_INDEX_MAGIC);
    body.push('\n');
    body.push_str("version=1\n");
    body.push_str(&format!("chunk_max={}\n", index.chunk_max));
    body.push_str(&format!("total_bytes={}\n", index.total_bytes));
    body.push_str(&format!("count={}\n", index.parts.len()));
    for part in &index.parts {
        body.push_str(&format!(
            "part={} name={} bytes={} sha256={}\n",
            part.index, part.name, part.bytes, part.sha256_hex
        ));
    }
    body
}

pub fn parse_chunk_index(object: &str, decoded: &[u8]) -> Result<ChunkIndex> {
    let text = std::str::from_utf8(decoded)
        .map_err(|_| Error::fail("tamper detected: chunk index is not UTF-8".into()))?;
    let mut lines = text.lines();
    let magic = lines.next().unwrap_or("");
    if magic != CHUNK_INDEX_MAGIC {
        return Err(Error::fail(
            "tamper detected: chunk index missing SURMOUNT-CHUNKS1".into(),
        ));
    }
    let mut version = None;
    let mut chunk_max = None;
    let mut total_bytes = None;
    let mut count = None;
    let mut parts = Vec::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if let Some(v) = line.strip_prefix("version=") {
            version = Some(v);
            continue;
        }
        if let Some(v) = line.strip_prefix("chunk_max=") {
            chunk_max = Some(parse_usize(v, "chunk_max")?);
            continue;
        }
        if let Some(v) = line.strip_prefix("total_bytes=") {
            total_bytes = Some(parse_usize(v, "total_bytes")?);
            continue;
        }
        if let Some(v) = line.strip_prefix("count=") {
            count = Some(parse_usize(v, "count")?);
            continue;
        }
        if let Some(rest) = line.strip_prefix("part=") {
            parts.push(parse_part_line(object, rest)?);
            continue;
        }
        return Err(Error::fail(format!(
            "tamper detected: unknown chunk index line {line:?}"
        )));
    }
    if version != Some("1") {
        return Err(Error::fail(
            "tamper detected: chunk index version is not 1".into(),
        ));
    }
    let chunk_max = chunk_max
        .ok_or_else(|| Error::fail("tamper detected: chunk index missing chunk_max".into()))?;
    if chunk_max == 0 || chunk_max > CHUNK_PLAINTEXT_MAX {
        return Err(Error::fail(format!(
            "tamper detected: chunk_max {chunk_max} is not in 1..={CHUNK_PLAINTEXT_MAX}"
        )));
    }
    let total_bytes = total_bytes
        .ok_or_else(|| Error::fail("tamper detected: chunk index missing total_bytes".into()))?;
    let count =
        count.ok_or_else(|| Error::fail("tamper detected: chunk index missing count".into()))?;
    if parts.len() != count {
        return Err(Error::fail(format!(
            "tamper detected: chunk index count {count} != {} parts",
            parts.len()
        )));
    }
    if count < 2 {
        return Err(Error::fail(
            "tamper detected: chunk index must list at least two parts".into(),
        ));
    }
    let mut summed = 0usize;
    for (i, part) in parts.iter().enumerate() {
        if part.index != i {
            return Err(Error::fail(format!(
                "tamper detected: chunk part index {} != {i}",
                part.index
            )));
        }
        if part.bytes == 0 || part.bytes > chunk_max {
            return Err(Error::fail(format!(
                "tamper detected: chunk part {} bytes {} exceed chunk_max {chunk_max}",
                part.index, part.bytes
            )));
        }
        if part.name != part_object_name(object, i) {
            return Err(Error::fail(format!(
                "tamper detected: chunk part name {} is not {}",
                part.name,
                part_object_name(object, i)
            )));
        }
        summed = summed
            .checked_add(part.bytes)
            .ok_or_else(|| Error::fail("tamper detected: chunk total overflow".into()))?;
    }
    if summed != total_bytes {
        return Err(Error::fail(format!(
            "tamper detected: chunk bytes sum {summed} != total_bytes {total_bytes}"
        )));
    }
    Ok(ChunkIndex {
        chunk_max,
        total_bytes,
        parts,
    })
}

pub fn decoded_is_chunk_index(decoded: &[u8]) -> bool {
    decoded.starts_with(CHUNK_INDEX_MAGIC.as_bytes())
        && decoded
            .get(CHUNK_INDEX_MAGIC.len())
            .copied()
            .is_some_and(|b| b == b'\n')
}

fn parse_usize(v: &str, field: &str) -> Result<usize> {
    v.parse::<usize>()
        .map_err(|_| Error::fail(format!("tamper detected: {field} is not an integer")))
}

fn parse_part_line(object: &str, rest: &str) -> Result<ChunkPart> {
    let mut idx: Option<usize> = None;
    let mut name: Option<String> = None;
    let mut bytes: Option<usize> = None;
    let mut sha256_hex: Option<String> = None;
    let mut fields = rest.split(' ');
    if let Some(first) = fields.next() {
        idx = Some(parse_usize(first, "part index")?);
    }
    for field in fields {
        if let Some(v) = field.strip_prefix("name=") {
            if v.is_empty() || v.contains('/') || v.contains('\0') {
                return Err(Error::fail(
                    "tamper detected: chunk part name is not a single path component".into(),
                ));
            }
            name = Some(v.to_string());
        } else if let Some(v) = field.strip_prefix("bytes=") {
            bytes = Some(parse_usize(v, "part bytes")?);
        } else if let Some(v) = field.strip_prefix("sha256=") {
            if v.len() != 64 || !v.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(Error::fail(
                    "tamper detected: chunk part sha256 is not 64 hex digits".into(),
                ));
            }
            sha256_hex = Some(v.to_string());
        } else {
            return Err(Error::fail(format!(
                "tamper detected: unknown chunk part field {field:?}"
            )));
        }
    }
    let index =
        idx.ok_or_else(|| Error::fail("tamper detected: chunk part missing index".into()))?;
    let name =
        name.ok_or_else(|| Error::fail("tamper detected: chunk part missing name".into()))?;
    if name != part_object_name(object, index) {
        return Err(Error::fail(format!(
            "tamper detected: chunk part name {name} is not {}",
            part_object_name(object, index)
        )));
    }
    Ok(ChunkPart {
        index,
        name,
        bytes: bytes
            .ok_or_else(|| Error::fail("tamper detected: chunk part missing bytes".into()))?,
        sha256_hex: sha256_hex
            .ok_or_else(|| Error::fail("tamper detected: chunk part missing sha256".into()))?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_carbonado_max_is_16_mib() {
        assert_eq!(CHUNK_PLAINTEXT_MAX, 16 * 1024 * 1024);
        assert_eq!(CHUNK_PLAINTEXT_MAX, 16_777_216);
    }

    #[test]
    fn twenty_five_mib_pg_tar_splits_under_carbonado_max() {
        let n = 25_179_136;
        assert!(n > CHUNK_PLAINTEXT_MAX);
        let parts = chunk_offsets(n, CHUNK_PLAINTEXT_MAX);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0], (0, CHUNK_PLAINTEXT_MAX));
        assert_eq!(parts[1], (CHUNK_PLAINTEXT_MAX, n));
        assert!(
            parts
                .iter()
                .all(|(start, end)| end.saturating_sub(*start) <= CHUNK_PLAINTEXT_MAX)
        );
    }

    #[test]
    fn exact_max_is_one_range() {
        let parts = chunk_offsets(CHUNK_PLAINTEXT_MAX, CHUNK_PLAINTEXT_MAX);
        assert_eq!(parts, vec![(0, CHUNK_PLAINTEXT_MAX)]);
    }

    #[test]
    fn chunk_index_roundtrip_two_parts() {
        let mut payload = vec![0u8; CHUNK_PLAINTEXT_MAX + 3];
        payload[0] = 1;
        payload[CHUNK_PLAINTEXT_MAX] = 2;
        payload[CHUNK_PLAINTEXT_MAX + 2] = 3;
        let index = build_chunk_index("postgres-cluster.c15", &payload).expect("index");
        assert_eq!(index.parts.len(), 2);
        assert_eq!(index.parts[0].name, "postgres-cluster.c15.part.0");
        assert_eq!(index.parts[1].name, "postgres-cluster.c15.part.1");
        let encoded = encode_chunk_index(&index);
        assert!(encoded.starts_with(CHUNK_INDEX_MAGIC));
        let parsed = parse_chunk_index("postgres-cluster.c15", encoded.as_bytes()).expect("parse");
        assert_eq!(parsed, index);
    }
}
