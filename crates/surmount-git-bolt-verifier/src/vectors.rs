use crate::base32;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

pub const VECTOR_FILES: &[&str] = &[
    "b31.json",
    "history.json",
    "v1-sha256.json",
    "v1.json",
    "v3-conformance.json",
    "v3.json",
];

pub fn vector_dir() -> Option<PathBuf> {
    let env = std::env::var_os("GIT_BOLT_VECTORS").map(PathBuf::from);
    let crate_copied = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("vectors");
    let candidates = [
        env,
        Some(PathBuf::from("/home/nixbuilder/forks/git-bolt/vectors")),
        Some(crate_copied),
        Some(PathBuf::from(
            "/home/hunter/Projects/surmount/forks/git-bolt/vectors",
        )),
    ];
    candidates.into_iter().flatten().find(|p| p.is_dir())
}

pub fn load_json(dir: &Path, name: &str) -> Result<Value, String> {
    let path = dir.join(name);
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn unhex32(text: &str) -> Result<[u8; 32], String> {
    if text.len() != 64 {
        return Err(format!("expected 64 hex digits, got {}", text.len()));
    }
    let mut out = [0u8; 32];
    for i in 0..32 {
        out[i] = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16)
            .map_err(|_| format!("bad hex at {i}"))?;
    }
    Ok(out)
}

/// Check the v6.1.0 `vectors/` files: present, JSON, digest encodings.
pub fn check_upstream_vectors(dir: &Path) -> Result<(), String> {
    for name in VECTOR_FILES {
        let path = dir.join(name);
        if !path.is_file() {
            return Err(format!("missing vector {}", path.display()));
        }
        let value = load_json(dir, name)?;
        if !value.is_object() {
            return Err(format!("{name}: not an object"));
        }
    }
    let b31 = load_json(dir, "b31.json")?;
    let digests = b31
        .get("digests")
        .and_then(Value::as_array)
        .ok_or_else(|| "b31.json: missing digests".to_string())?;
    if digests.len() < 8 {
        return Err("b31.json: too few digests".into());
    }
    for (i, d) in digests.iter().enumerate() {
        let hex = d
            .get("hex")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("b31.json digest {i}: hex"))?;
        let version = d
            .get("version")
            .and_then(Value::as_u64)
            .ok_or_else(|| format!("b31.json digest {i}: version"))?;
        let text = d
            .get("text")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("b31.json digest {i}: text"))?;
        let bytes = unhex32(hex)?;
        let encoded = base32::encode(&bytes, version as u8);
        if encoded != text {
            return Err(format!(
                "b31.json digest {i}: encode mismatch {encoded} != {text}"
            ));
        }
        let (decoded, ver) = base32::decode(text)?;
        if decoded != bytes || u64::from(ver) != version {
            return Err(format!("b31.json digest {i}: decode mismatch"));
        }
    }
    Ok(())
}
