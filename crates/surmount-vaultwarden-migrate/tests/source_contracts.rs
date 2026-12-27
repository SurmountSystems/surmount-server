//! Source-level Heartwood contracts: no Python, no pgloader, no DATABASE_URL
//! baked into a Nix store path.

use std::fs;
use std::path::Path;

fn crate_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn walk_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if name == "target" || name == ".git" {
            continue;
        }
        if path.is_dir() {
            walk_files(&path, out);
        } else {
            out.push(path);
        }
    }
}

#[test]
fn crate_has_no_python() {
    let mut files = Vec::new();
    walk_files(&crate_root(), &mut files);
    let py: Vec<_> = files
        .iter()
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("py"))
        .collect();
    assert!(py.is_empty(), "Python files are forbidden: {py:?}");
}

#[test]
fn crate_does_not_invoke_pgloader() {
    let mut files = Vec::new();
    walk_files(&crate_root().join("src"), &mut files);
    for path in files {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for (i, line) in text.lines().enumerate() {
            if line.contains("pgloader") && !line.contains("does not use pgloader") {
                panic!("{}:{} mentions pgloader: {line}", path.display(), i + 1);
            }
        }
    }
}

#[test]
fn crate_source_never_embeds_database_url_in_nix_store_path() {
    // Split so this detector line does not match itself.
    let store = concat!("/nix", "/store/");
    let mut files = Vec::new();
    walk_files(&crate_root().join("src"), &mut files);
    walk_files(&crate_root().join("tests"), &mut files);
    for path in files {
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for (i, line) in text.lines().enumerate() {
            let lower = line.to_ascii_lowercase();
            if lower.contains("database_url") && lower.contains(store) {
                if lower.contains("must not")
                    || lower.contains("refusing")
                    || lower.contains("never")
                {
                    continue;
                }
                panic!(
                    "{}:{} embeds DATABASE_URL with a Nix store path: {line}",
                    path.display(),
                    i + 1
                );
            }
        }
    }
}
