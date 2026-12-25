//! Build-time and runtime source stamp.
//!
//! `build.rs` includes this file so the compiled stamp and the runtime
//! recompute use one algorithm. No crate-relative imports.

use std::fs;
use std::io;
use std::path::Path;

const STAMP_ALG: &str = "surmount-private-data-stamp-1";

/// Hex stamp of crate sources that change scanner behavior.
///
/// Hashed paths: `Cargo.toml`, `build.rs` when present, and `src/**/*.rs`.
pub fn derive_source_stamp(crate_dir: &Path) -> io::Result<String> {
    let mut files = list_stamp_files(crate_dir)?;
    files.sort();
    let mut h = fnv1a64(STAMP_ALG.as_bytes());
    for rel in &files {
        let path = crate_dir.join(rel);
        let bytes = fs::read(&path)?;
        h = fnv1a64_update(h, rel.as_bytes());
        h = fnv1a64_update(h, &[0]);
        h = fnv1a64_update(h, &(bytes.len() as u64).to_le_bytes());
        h = fnv1a64_update(h, &bytes);
    }
    Ok(format!("{STAMP_ALG}:{h:016x}:{}", files.len()))
}

fn list_stamp_files(crate_dir: &Path) -> io::Result<Vec<String>> {
    let mut out = Vec::new();
    for name in ["Cargo.toml", "build.rs"] {
        if crate_dir.join(name).is_file() {
            out.push(name.to_string());
        }
    }
    collect_rs(&crate_dir.join("src"), "src", &mut out)?;
    Ok(out)
}

fn collect_rs(dir: &Path, rel: &str, out: &mut Vec<String>) -> io::Result<()> {
    if !dir.is_dir() {
        return Ok(());
    }
    let mut entries: Vec<fs::DirEntry> = fs::read_dir(dir)?.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let child_rel = format!("{rel}/{name}");
        let ft = entry.file_type()?;
        if ft.is_dir() {
            collect_rs(&entry.path(), &child_rel, out)?;
        } else if ft.is_file() && name.ends_with(".rs") {
            out.push(child_rel);
        }
    }
    Ok(())
}

fn fnv1a64(data: &[u8]) -> u64 {
    fnv1a64_update(0xcbf29ce484222325, data)
}

fn fnv1a64_update(mut h: u64, data: &[u8]) -> u64 {
    for b in data {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}
