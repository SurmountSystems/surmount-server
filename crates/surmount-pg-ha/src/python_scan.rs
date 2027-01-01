//! Fail if this crate's runtime sources, Cargo.toml, or Nix package pull
//! Python or Patroni. Comments that forbid those names are stripped first.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

const FORBIDDEN_DEP_NAMES: &[&str] = &["python", "python3", "pyo3", "cpython", "patroni"];

pub fn scan_crate_tree(crate_root: &Path) -> Result<()> {
    scan_cargo_toml(&crate_root.join("Cargo.toml"))?;
    scan_rs_dir(&crate_root.join("src"))?;
    if crate_root.join("tests").is_dir() {
        scan_rs_dir(&crate_root.join("tests"))?;
    }
    if let Some(nix) = find_nix_package(crate_root) {
        scan_nix(&nix)?;
    }
    Ok(())
}

fn find_nix_package(crate_root: &Path) -> Option<PathBuf> {
    if let Ok(p) = std::env::var("SURMOUNT_PG_HA_NIX") {
        let path = PathBuf::from(p);
        if path.is_file() {
            return Some(path);
        }
    }
    let relative = crate_root.join("../../nix/packages/surmount-pg-ha.nix");
    if relative.is_file() {
        return Some(relative);
    }
    None
}

fn scan_cargo_toml(path: &Path) -> Result<()> {
    let raw = fs::read_to_string(path)
        .map_err(|err| Error::Path(path.to_path_buf(), format!("read Cargo.toml: {err}")))?;
    let stripped = strip_toml_comments(&raw);
    let mut in_dep_table = false;
    for line in stripped.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_dep_table = t.contains("dependencies");
            continue;
        }
        if !in_dep_table {
            continue;
        }
        let name = t.split(['=', '.', ' ']).next().unwrap_or("").trim();
        if name.is_empty() {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        for forbidden in FORBIDDEN_DEP_NAMES {
            if lower == *forbidden || lower.contains(forbidden) {
                return Err(Error::PythonOrPatroni(format!(
                    "Cargo.toml dependency {name} at {}",
                    path.display()
                )));
            }
        }
    }
    Ok(())
}

fn scan_rs_dir(dir: &Path) -> Result<()> {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let entries = fs::read_dir(&cur)
            .map_err(|err| Error::Path(cur.clone(), format!("read_dir: {err}")))?;
        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            scan_rs_file(&path)?;
        }
    }
    Ok(())
}

fn scan_rs_file(path: &Path) -> Result<()> {
    let raw = fs::read_to_string(path)
        .map_err(|err| Error::Path(path.to_path_buf(), format!("read: {err}")))?;
    let stripped = strip_rs_comments(&raw);
    for needle in [
        "Command::new(\"python\")",
        "Command::new(\"python3\")",
        "Command::new(\"patroni\")",
        "Command::new(\"Patroni\")",
    ] {
        if stripped.contains(needle) {
            return Err(Error::PythonOrPatroni(format!(
                "{} invokes {needle}",
                path.display()
            )));
        }
    }
    Ok(())
}

fn scan_nix(path: &Path) -> Result<()> {
    let raw = fs::read_to_string(path)
        .map_err(|err| Error::Path(path.to_path_buf(), format!("read nix: {err}")))?;
    let stripped = strip_hash_comments(&raw);
    for needle in [
        "pkgs.python",
        "python3",
        "python311",
        "python312",
        "python313",
        "patroni",
        "Patroni",
    ] {
        if stripped.contains(needle) {
            return Err(Error::PythonOrPatroni(format!(
                "{} contains {needle}",
                path.display()
            )));
        }
    }
    Ok(())
}

fn strip_hash_comments(src: &str) -> String {
    src.lines()
        .map(|line| line.split('#').next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}

fn strip_toml_comments(src: &str) -> String {
    strip_hash_comments(src)
}

fn strip_rs_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '/' && chars.peek() == Some(&'/') {
            chars.next();
            for nc in chars.by_ref() {
                if nc == '\n' {
                    out.push('\n');
                    break;
                }
            }
            continue;
        }
        if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            while let Some(nc) = chars.next() {
                if nc == '*' && chars.peek() == Some(&'/') {
                    chars.next();
                    break;
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}
