//! Std-only RUNPATH helper for systemd FDO ELF dlopen notes.
//!
//! Note name is `FDO\0`. Note type is `0x407c0c0a` (not `0x407c0de5`).
//! The walker execs `patchelf --set-rpath` and `patchelf --add-needed`.
//! It never uses `--add-rpath`.

mod elf;
mod json;

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use elf::{ElfImage, is_elf64_le};
use json::{NoteEntry, parse_fdo_json};

/// One invocation. `code` is 0 on success and 1 on a missing note or soname.
pub struct RunOutput {
    pub stdout: String,
    pub stderr: String,
    pub code: i32,
}

struct Args {
    root: PathBuf,
    lib_dirs: Vec<PathBuf>,
    add_needed: Vec<String>,
    require_soname: Vec<String>,
}

/// CLI after argv0.
pub fn run(args: &[String]) -> RunOutput {
    match run_inner(args) {
        Ok(()) => RunOutput {
            stdout: String::new(),
            stderr: String::new(),
            code: 0,
        },
        Err(stderr) => RunOutput {
            stdout: String::new(),
            stderr,
            code: 1,
        },
    }
}

fn run_inner(argv: &[String]) -> Result<(), String> {
    let args = parse_args(argv)?;
    let root =
        fs::canonicalize(&args.root).map_err(|e| format!("--root {}: {e}", args.root.display()))?;
    let elfs = collect_elfs(&root)?;
    for path in add_needed_targets(&root) {
        for soname in &args.add_needed {
            patchelf(&["--add-needed", soname], &path)?;
        }
    }
    let pid1 = root.join("lib/systemd/systemd");
    if pid1.exists() && !args.add_needed.is_empty() {
        let image = ElfImage::load(&pid1)?;
        let needed = image.dt_needed();
        for soname in &args.add_needed {
            if !needed.iter().any(|n| n == soname) {
                return Err(format!(
                    "pid1 {} must DT_NEEDED {soname} after --add-needed\n",
                    pid1.display()
                ));
            }
        }
    }

    let mut unsatisfied = Vec::new();
    let mut rpath_jobs = Vec::new();
    let mut resolved_sonames: BTreeSet<String> = BTreeSet::new();

    for path in &elfs {
        let image = match ElfImage::load(path) {
            Ok(img) => img,
            Err(e) => {
                unsatisfied.push(e);
                continue;
            }
        };
        let mut dirs = image.runpath_entries();
        for payload in image.fdo_note_payloads() {
            match parse_fdo_json(&payload) {
                Ok(entries) => {
                    for entry in entries {
                        match resolve_note(&entry, &args.lib_dirs) {
                            Ok((soname, dir)) => {
                                resolved_sonames.insert(soname);
                                push_unique(&mut dirs, &dir);
                            }
                            Err(line) => unsatisfied.push(line),
                        }
                    }
                }
                Err(e) => unsatisfied.push(format!(
                    "unsatisfied FDO dlopen note on {}: {e}",
                    path.display()
                )),
            }
        }
        for needed in image.dt_needed() {
            if let Some(dir) = find_soname(&args.lib_dirs, &needed) {
                resolved_sonames.insert(needed);
                push_unique(&mut dirs, &dir);
            }
        }
        if !dirs.is_empty() {
            rpath_jobs.push((path.clone(), dirs.join(":")));
        }
    }

    set_rpaths(rpath_jobs)?;

    let mut unresolved_require = Vec::new();
    for soname in &args.require_soname {
        if !resolved_sonames.contains(soname) {
            unresolved_require.push(format!("unresolved --require-soname {soname}"));
        }
    }

    if unsatisfied.is_empty() && unresolved_require.is_empty() {
        return Ok(());
    }
    let mut stderr = String::new();
    for line in unsatisfied.iter().chain(unresolved_require.iter()) {
        stderr.push_str(line);
        if !line.ends_with('\n') {
            stderr.push('\n');
        }
    }
    Err(stderr)
}

fn parse_args(argv: &[String]) -> Result<Args, String> {
    let mut root = None;
    let mut lib_dirs = Vec::new();
    let mut add_needed = Vec::new();
    let mut require_soname = Vec::new();
    let mut i = 0;
    while i < argv.len() {
        let flag = argv[i].as_str();
        i += 1;
        let value = match argv.get(i) {
            Some(v) => v.clone(),
            None => return Err(format!("{flag} needs a value\n")),
        };
        match flag {
            "--root" => {
                root = Some(PathBuf::from(value));
                i += 1;
            }
            "--lib-dir" => {
                lib_dirs.push(PathBuf::from(value));
                i += 1;
            }
            "--add-needed" => {
                add_needed.push(value);
                i += 1;
            }
            "--require-soname" => {
                require_soname.push(value);
                i += 1;
            }
            other => return Err(format!("unknown argument {other}\n")),
        }
    }
    let root = root.ok_or_else(|| "--root is required\n".to_string())?;
    Ok(Args {
        root,
        lib_dirs,
        add_needed,
        require_soname,
    })
}

fn collect_elfs(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = BTreeSet::new();
    visit(root, root, &mut out)?;
    Ok(out.into_iter().collect())
}

fn visit(root: &Path, dir: &Path, out: &mut BTreeSet<PathBuf>) -> Result<(), String> {
    if is_debug_path(dir) {
        return Ok(());
    }
    let entries = fs::read_dir(dir).map_err(|e| format!("read_dir {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("read_dir {}: {e}", dir.display()))?;
        let path = entry.path();
        let meta =
            fs::symlink_metadata(&path).map_err(|e| format!("lstat {}: {e}", path.display()))?;
        if meta.file_type().is_symlink() {
            let real = match fs::canonicalize(&path) {
                Ok(p) => p,
                Err(_) => continue,
            };
            if !real.starts_with(root) {
                continue;
            }
            if real.is_dir() {
                continue;
            }
            consider_file(root, &real, out);
            continue;
        }
        if meta.is_dir() {
            visit(root, &path, out)?;
            continue;
        }
        if meta.is_file() {
            consider_file(root, &path, out);
        }
    }
    Ok(())
}

fn consider_file(root: &Path, path: &Path, out: &mut BTreeSet<PathBuf>) {
    if is_debug_path(path) {
        return;
    }
    let real = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if !real.starts_with(root) {
        return;
    }
    if is_elf64_le(&real) {
        out.insert(real);
    }
}

fn is_debug_path(path: &Path) -> bool {
    let comps: Vec<&OsStr> = path.components().map(|c| c.as_os_str()).collect();
    comps.windows(2).any(|w| w[0] == "lib" && w[1] == "debug")
}

fn add_needed_targets(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let pid1 = root.join("lib/systemd/systemd");
    if pid1.is_file() {
        out.push(pid1);
    }
    for dir in [root.join("lib/systemd"), root.join("lib")] {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let name = entry.file_name();
            let bytes = name.as_bytes();
            let shared = bytes.starts_with(b"libsystemd-shared-") && bytes.ends_with(b".so");
            let core = bytes.starts_with(b"libsystemd-core-") && bytes.ends_with(b".so");
            if (shared || core) && entry.path().is_file() {
                out.push(entry.path());
            }
        }
    }
    for bin in ["systemd-analyze", "systemctl"] {
        let p = root.join("bin").join(bin);
        if p.is_file() {
            out.push(p);
        }
    }
    let mut seen = BTreeSet::new();
    out.retain(|p| {
        let real = fs::canonicalize(p).unwrap_or_else(|_| p.clone());
        seen.insert(real)
    });
    out
}

fn resolve_note(entry: &NoteEntry, lib_dirs: &[PathBuf]) -> Result<(String, String), String> {
    if entry.soname.is_empty() {
        return Err(format!(
            "unsatisfied FDO dlopen note: feature={} has empty soname",
            entry.feature
        ));
    }
    for soname in &entry.soname {
        if let Some(dir) = find_soname(lib_dirs, soname) {
            return Ok((soname.clone(), dir));
        }
    }
    Err(format!(
        "unsatisfied FDO dlopen note: feature={} soname={}",
        entry.feature,
        entry.soname.join(",")
    ))
}

fn find_soname(lib_dirs: &[PathBuf], soname: &str) -> Option<String> {
    for dir in lib_dirs {
        let candidate = dir.join(soname);
        if candidate.exists() {
            return Some(dir.to_string_lossy().into_owned());
        }
    }
    None
}

fn push_unique(dirs: &mut Vec<String>, dir: &str) {
    if dir.is_empty() {
        return;
    }
    if !dirs.iter().any(|d| d == dir) {
        dirs.push(dir.to_string());
    }
}

fn set_rpaths(jobs: Vec<(PathBuf, String)>) -> Result<(), String> {
    let err: Mutex<Option<String>> = Mutex::new(None);
    let mut rest = jobs.as_slice();
    while !rest.is_empty() {
        let n = rest.len().min(32);
        let (chunk, tail) = rest.split_at(n);
        rest = tail;
        std::thread::scope(|scope| {
            for (path, rpath) in chunk {
                scope.spawn(|| {
                    if let Err(e) = patchelf(&["--set-rpath", rpath], path) {
                        let mut guard = match err.lock() {
                            Ok(g) => g,
                            Err(p) => p.into_inner(),
                        };
                        if guard.is_none() {
                            *guard = Some(e);
                        }
                    }
                });
            }
        });
        let failed = match err.lock() {
            Ok(g) => g.is_some(),
            Err(p) => p.into_inner().is_some(),
        };
        if failed {
            break;
        }
    }
    match err.into_inner() {
        Ok(Some(e)) => Err(e),
        Ok(None) => Ok(()),
        Err(p) => match p.into_inner() {
            Some(e) => Err(e),
            None => Ok(()),
        },
    }
}

fn patchelf(args: &[&str], file: &Path) -> Result<(), String> {
    let output = Command::new("patchelf")
        .args(args)
        .arg(file)
        .output()
        .map_err(|e| format!("patchelf {}: {e}", file.display()))?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(format!(
        "patchelf {} {} failed: {stderr}",
        args.join(" "),
        file.display()
    ))
}
