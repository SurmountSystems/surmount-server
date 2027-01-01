//! Fail-closed vendor crate scanner: publish age, `build.rs`, and proc-macro.
//!
//! Publish times come from `https://crates.io/api/v1/crates/<name>` (not the
//! sparse index). Scan parallelism is `std::thread::scope` with at most
//! [`SCAN_THREADS_MAX`] threads, one crate directory per job.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use serde::Deserialize;

pub const ALLOW_EVIDENCE_PATH: &str = "crates/surmount-vendor-store/allow-evidence.json";
pub const PUBLISH_INDEX_REL: &str = "vendor/crate-publish-times.json";
pub const MIN_AGE_DAYS_DEFAULT: u32 = 3;
pub const SCAN_THREADS_MAX: usize = 32;

const FETCH_USER_AGENT: &str = "surmount-vendor-store (https://github.com/SurmountSystems/surmount-server; fetch_publish_index)";
const SECONDS_PER_DAY: u64 = 86_400;
const FETCH_TIMEOUT: Duration = Duration::from_secs(30);
const MIN_FETCH_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AllowKind {
    BuildRs,
    ProcMacro,
    AgeException,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AllowEntry {
    pub name: String,
    pub version: String,
    pub checksum: String,
    pub kind: AllowKind,
    pub because: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AllowEvidence {
    pub min_age_days: u32,
    pub allow: Vec<AllowEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PublishRecord {
    pub name: String,
    pub version: String,
    pub checksum: String,
    pub published_unix: u64,
}

pub struct ScanConfig<'a> {
    pub crate_tree: &'a Path,
    pub allow_evidence: &'a Path,
    pub publish_index: &'a Path,
    pub now_unix: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanFinding {
    pub name: String,
    pub version: String,
    pub path: PathBuf,
    pub rule: &'static str,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanReport {
    pub findings: Vec<ScanFinding>,
}

#[derive(Debug)]
pub enum VendorScanError {
    Io(std::io::Error),
    Json(String),
    Http(String),
    MissingPublishIndex,
    Failed(ScanReport),
}

impl std::fmt::Display for VendorScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "vendor scan io: {e}"),
            Self::Json(e) => write!(f, "vendor scan json: {e}"),
            Self::Http(e) => write!(f, "vendor scan http: {e}"),
            Self::MissingPublishIndex => {
                write!(f, "vendor scan: crate-publish-times.json is missing")
            }
            Self::Failed(r) => write!(f, "vendor scan failed: {} finding(s)", r.findings.len()),
        }
    }
}

impl std::error::Error for VendorScanError {}

impl From<std::io::Error> for VendorScanError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// Walk `cfg.crate_tree` (one crate directory per job, at most 32 threads).
/// Fail closed when `publish_index` is missing, when a crate is younger than
/// `min_age_days` without `AllowKind::AgeException` for that name+version+checksum,
/// or when `build.rs` / a proc-macro uses network, process spawn, or writes
/// outside `OUT_DIR` without a matching `AllowEntry`. A bare crate name is not
/// an exception. Exceptions never un-yank.
pub fn scan_vendor_tree(cfg: ScanConfig<'_>) -> Result<ScanReport, VendorScanError> {
    if !cfg.publish_index.is_file() {
        return Err(VendorScanError::MissingPublishIndex);
    }
    let allow: AllowEvidence = serde_json::from_str(&fs::read_to_string(cfg.allow_evidence)?)
        .map_err(|e| VendorScanError::Json(e.to_string()))?;
    let records: Vec<PublishRecord> = serde_json::from_str(&fs::read_to_string(cfg.publish_index)?)
        .map_err(|e| VendorScanError::Json(e.to_string()))?;
    let mut published = HashMap::with_capacity(records.len());
    for r in records {
        published.insert((r.name, r.version, r.checksum), r.published_unix);
    }
    let dirs = list_crate_dirs(cfg.crate_tree)?;
    let ctx = ScanCtx {
        allow: &allow,
        published: &published,
        now_unix: cfg.now_unix,
    };
    let mut findings = run_parallel(dirs, &ctx)?;
    findings.sort_by(|a, b| {
        (
            a.name.as_str(),
            a.version.as_str(),
            a.path.as_os_str(),
            a.rule,
            a.detail.as_str(),
        )
            .cmp(&(
                b.name.as_str(),
                b.version.as_str(),
                b.path.as_os_str(),
                b.rule,
                b.detail.as_str(),
            ))
    });
    Ok(ScanReport { findings })
}

pub fn fail_closed(report: &ScanReport) -> Result<(), VendorScanError> {
    if report.findings.is_empty() {
        Ok(())
    } else {
        Err(VendorScanError::Failed(ScanReport {
            findings: report.findings.clone(),
        }))
    }
}

/// GET `https://crates.io/api/v1/crates/<name>` (not the sparse index).
/// User-Agent: exactly
/// `surmount-vendor-store (https://github.com/SurmountSystems/surmount-server; fetch_publish_index)`
/// At most one request per second. Incremental: reuse already-cached
/// name+version+checksum rows in `dest`. Write `Vec<PublishRecord>` JSON.
pub fn fetch_publish_index(lockfile: &Path, dest: &Path) -> Result<(), VendorScanError> {
    let wanted = crates_io_lock_packages(&fs::read_to_string(lockfile)?);
    let mut by_key: HashMap<(String, String, String), PublishRecord> = HashMap::new();
    if dest.is_file() {
        let cached: Vec<PublishRecord> = serde_json::from_str(&fs::read_to_string(dest)?)
            .map_err(|e| VendorScanError::Json(e.to_string()))?;
        for row in cached {
            by_key.insert(
                (row.name.clone(), row.version.clone(), row.checksum.clone()),
                row,
            );
        }
    }
    let mut missing_names: Vec<String> = Vec::new();
    let mut seen_names = HashSet::new();
    for pkg in &wanted {
        if by_key.contains_key(&(pkg.name.clone(), pkg.version.clone(), pkg.checksum.clone())) {
            continue;
        }
        if seen_names.insert(pkg.name.clone()) {
            missing_names.push(pkg.name.clone());
        }
    }
    if !missing_names.is_empty() {
        let client = reqwest::blocking::Client::builder()
            .user_agent(FETCH_USER_AGENT)
            .timeout(FETCH_TIMEOUT)
            .build()
            .map_err(|e| VendorScanError::Http(e.to_string()))?;
        let mut last_start: Option<Instant> = None;
        for name in missing_names {
            if let Some(started) = last_start {
                let elapsed = started.elapsed();
                if elapsed < MIN_FETCH_INTERVAL {
                    thread::sleep(MIN_FETCH_INTERVAL - elapsed);
                }
            }
            last_start = Some(Instant::now());
            let url = format!("https://crates.io/api/v1/crates/{name}");
            let response = client
                .get(&url)
                .send()
                .map_err(|e| VendorScanError::Http(e.to_string()))?;
            let status = response.status();
            if !status.is_success() {
                return Err(VendorScanError::Http(format!(
                    "crates.io {status} for crate {name}"
                )));
            }
            let body: CrateApiResponse = response
                .json()
                .map_err(|e| VendorScanError::Http(e.to_string()))?;
            for ver in body.versions {
                let checksum = ver.checksum.unwrap_or_default();
                if checksum.is_empty() {
                    continue;
                }
                let Some(published_unix) = rfc3339_utc_to_unix(&ver.created_at) else {
                    continue;
                };
                let rec = PublishRecord {
                    name: name.clone(),
                    version: ver.num,
                    checksum: checksum.clone(),
                    published_unix,
                };
                by_key.insert((name.clone(), rec.version.clone(), checksum), rec);
            }
        }
    }
    let mut out: Vec<PublishRecord> = by_key.into_values().collect();
    out.sort_by(|a, b| {
        (a.name.as_str(), a.version.as_str(), a.checksum.as_str()).cmp(&(
            b.name.as_str(),
            b.version.as_str(),
            b.checksum.as_str(),
        ))
    });
    if let Some(parent) = dest.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let bytes =
        serde_json::to_vec_pretty(&out).map_err(|e| VendorScanError::Json(e.to_string()))?;
    let tmp = dest.with_extension("json.tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, dest)?;
    Ok(())
}

struct ScanCtx<'a> {
    allow: &'a AllowEvidence,
    published: &'a HashMap<(String, String, String), u64>,
    now_unix: u64,
}

#[derive(Deserialize)]
struct CrateApiResponse {
    versions: Vec<ApiVersion>,
}

#[derive(Deserialize)]
struct ApiVersion {
    num: String,
    #[serde(default)]
    checksum: Option<String>,
    created_at: String,
}

#[derive(Deserialize)]
struct CargoChecksumFile {
    package: Option<String>,
}

struct LockPackage {
    name: String,
    version: String,
    checksum: String,
}

#[derive(Clone, Copy)]
struct SourceHits {
    network: bool,
    spawn: bool,
    write_outside: bool,
}

fn run_parallel(
    dirs: Vec<PathBuf>,
    ctx: &ScanCtx<'_>,
) -> Result<Vec<ScanFinding>, VendorScanError> {
    if dirs.is_empty() {
        return Ok(Vec::new());
    }
    let mut findings = Vec::new();
    let mut first_err: Option<VendorScanError> = None;
    for chunk in dirs.chunks(SCAN_THREADS_MAX) {
        thread::scope(|scope| {
            let mut rxs = Vec::with_capacity(chunk.len());
            for dir in chunk {
                let (tx, rx) = mpsc::channel();
                scope.spawn(move || {
                    let _ = tx.send(scan_one_crate(dir, ctx));
                });
                rxs.push(rx);
            }
            for rx in rxs {
                match rx.recv() {
                    Ok(Ok(fs)) => findings.extend(fs),
                    Ok(Err(e)) => {
                        if first_err.is_none() {
                            first_err = Some(e);
                        }
                    }
                    Err(_) => {
                        if first_err.is_none() {
                            first_err = Some(VendorScanError::Io(io::Error::other(
                                "vendor scan worker channel closed",
                            )));
                        }
                    }
                }
            }
        });
        if first_err.is_some() {
            break;
        }
    }
    match first_err {
        Some(e) => Err(e),
        None => Ok(findings),
    }
}

fn list_crate_dirs(tree: &Path) -> Result<Vec<PathBuf>, VendorScanError> {
    let mut dirs = Vec::new();
    for ent in fs::read_dir(tree)? {
        let ent = ent?;
        let path = ent.path();
        let ft = ent.file_type()?;
        if ft.is_symlink() || !ft.is_dir() {
            continue;
        }
        let name = ent.file_name();
        if name.as_os_str().to_string_lossy().starts_with('.') {
            continue;
        }
        if path.join("Cargo.toml").is_file() {
            dirs.push(path);
        }
    }
    dirs.sort();
    Ok(dirs)
}

fn scan_one_crate(dir: &Path, ctx: &ScanCtx<'_>) -> Result<Vec<ScanFinding>, VendorScanError> {
    let manifest = fs::read_to_string(dir.join("Cargo.toml"))?;
    let Some((crate_name, version)) = parse_package_ident(&manifest) else {
        return Ok(vec![ScanFinding {
            name: dir
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
            version: String::new(),
            path: dir.to_path_buf(),
            rule: "unreadable-manifest",
            detail: format!("no [package] name and version in {}", dir.display()),
        }]);
    };
    let checksum = match read_crate_checksum(&dir.join(".cargo-checksum.json")) {
        Ok(Some(c)) => c,
        Ok(None) => {
            return Ok(vec![finding(
                &crate_name,
                &version,
                dir,
                "missing-checksum",
                "crate has no .cargo-checksum.json package checksum",
            )]);
        }
        Err(e) => {
            return Ok(vec![finding(
                &crate_name,
                &version,
                dir,
                "missing-checksum",
                &format!("unreadable .cargo-checksum.json: {e}"),
            )]);
        }
    };

    let mut findings = Vec::new();
    let key = (crate_name.clone(), version.clone(), checksum.clone());
    match ctx.published.get(&key) {
        None => findings.push(finding(
            &crate_name,
            &version,
            dir,
            "missing-publish-record",
            "name+version+checksum is not in the publish index",
        )),
        Some(&published_unix) => {
            let age_secs = ctx.now_unix.saturating_sub(published_unix);
            let min_secs = u64::from(ctx.allow.min_age_days) * SECONDS_PER_DAY;
            if age_secs < min_secs
                && !allow_matches(
                    ctx.allow,
                    &crate_name,
                    &version,
                    &checksum,
                    AllowKind::AgeException,
                )
            {
                let age_days = age_secs / SECONDS_PER_DAY;
                findings.push(finding(
                    &crate_name,
                    &version,
                    dir,
                    "too-new",
                    &format!(
                        "published {age_days} days ago; min_age_days is {}",
                        ctx.allow.min_age_days
                    ),
                ));
            }
        }
    }

    let build_path = dir.join("build.rs");
    if build_path.is_file() && !package_build_disabled(&manifest) {
        let src = fs::read_to_string(&build_path)?;
        let hits = classify_source(&src);
        if !allow_matches(
            ctx.allow,
            &crate_name,
            &version,
            &checksum,
            AllowKind::BuildRs,
        ) {
            push_source_findings(
                &mut findings,
                &crate_name,
                &version,
                &build_path,
                "build-rs",
                hits,
            );
        }
    }

    if is_proc_macro_crate(&manifest) {
        let mut sources = Vec::new();
        walk_rs_files(dir, &mut sources)?;
        let mut hits = SourceHits {
            network: false,
            spawn: false,
            write_outside: false,
        };
        for path in sources {
            if path.file_name().is_some_and(|n| n == "build.rs") {
                continue;
            }
            let src = fs::read_to_string(&path)?;
            let one = classify_source(&src);
            hits.network |= one.network;
            hits.spawn |= one.spawn;
            hits.write_outside |= one.write_outside;
        }
        if !allow_matches(
            ctx.allow,
            &crate_name,
            &version,
            &checksum,
            AllowKind::ProcMacro,
        ) {
            push_source_findings(
                &mut findings,
                &crate_name,
                &version,
                dir,
                "proc-macro",
                hits,
            );
        }
    }

    Ok(findings)
}

fn push_source_findings(
    findings: &mut Vec<ScanFinding>,
    name: &str,
    version: &str,
    path: &Path,
    prefix: &'static str,
    hits: SourceHits,
) {
    if hits.network {
        findings.push(finding(
            name,
            version,
            path,
            intern_rule(prefix, "network"),
            "uses network APIs",
        ));
    }
    if hits.spawn {
        findings.push(finding(
            name,
            version,
            path,
            intern_rule(prefix, "process-spawn"),
            "uses process spawn or a native compiler crate",
        ));
    }
    if hits.write_outside {
        findings.push(finding(
            name,
            version,
            path,
            intern_rule(prefix, "write-outside-out-dir"),
            "writes outside OUT_DIR",
        ));
    }
}

fn intern_rule(prefix: &'static str, suffix: &'static str) -> &'static str {
    match (prefix, suffix) {
        ("build-rs", "network") => "build-rs-network",
        ("build-rs", "process-spawn") => "build-rs-process-spawn",
        ("build-rs", "write-outside-out-dir") => "build-rs-write-outside-out-dir",
        ("proc-macro", "network") => "proc-macro-network",
        ("proc-macro", "process-spawn") => "proc-macro-process-spawn",
        ("proc-macro", "write-outside-out-dir") => "proc-macro-write-outside-out-dir",
        _ => "unknown-rule",
    }
}

fn finding(
    name: &str,
    version: &str,
    path: &Path,
    rule: &'static str,
    detail: &str,
) -> ScanFinding {
    ScanFinding {
        name: name.to_string(),
        version: version.to_string(),
        path: path.to_path_buf(),
        rule,
        detail: detail.to_string(),
    }
}

fn allow_matches(
    allow: &AllowEvidence,
    name: &str,
    version: &str,
    checksum: &str,
    kind: AllowKind,
) -> bool {
    allow
        .allow
        .iter()
        .any(|e| e.name == name && e.version == version && e.checksum == checksum && e.kind == kind)
}

fn read_crate_checksum(path: &Path) -> Result<Option<String>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let parsed: CargoChecksumFile =
        serde_json::from_str(&fs::read_to_string(path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    match parsed.package {
        Some(c) if !c.is_empty() => Ok(Some(c)),
        _ => Ok(None),
    }
}

fn parse_package_ident(manifest: &str) -> Option<(String, String)> {
    let mut in_package = false;
    let mut name = None;
    let mut version = None;
    for line in manifest.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_package = t == "[package]";
            continue;
        }
        if !in_package || t.starts_with('#') {
            continue;
        }
        if name.is_none()
            && let Some(v) = toml_quoted(t, "name")
        {
            name = Some(v);
        }
        if version.is_none()
            && let Some(v) = toml_quoted(t, "version")
        {
            version = Some(v);
        }
        if name.is_some() && version.is_some() {
            break;
        }
    }
    Some((name?, version?))
}

fn toml_quoted(line: &str, key: &str) -> Option<String> {
    let rest = line.strip_prefix(key)?.trim_start().strip_prefix('=')?;
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn is_proc_macro_crate(manifest: &str) -> bool {
    toml_bool_true(manifest, "proc-macro") || toml_bool_true(manifest, "proc_macro")
}

fn package_build_disabled(manifest: &str) -> bool {
    let mut in_package = false;
    for line in manifest.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_package = t == "[package]";
            continue;
        }
        if !in_package || t.starts_with('#') {
            continue;
        }
        if let Some(rest) = t.strip_prefix("build") {
            let Some(rest) = rest.trim_start().strip_prefix('=') else {
                continue;
            };
            return rest.trim() == "false";
        }
    }
    false
}

fn toml_bool_true(text: &str, key: &str) -> bool {
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('#') {
            continue;
        }
        if let Some(rest) = t.strip_prefix(key) {
            let Some(rest) = rest.trim_start().strip_prefix('=') else {
                continue;
            };
            if rest.trim() == "true" {
                return true;
            }
        }
    }
    false
}

fn walk_rs_files(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        for ent in fs::read_dir(&cur)? {
            let ent = ent?;
            let ft = ent.file_type()?;
            if ft.is_symlink() {
                continue;
            }
            let path = ent.path();
            if ft.is_dir() {
                let name = ent.file_name();
                if name == "tests"
                    || name == "benches"
                    || name == "examples"
                    || name == "target"
                    || name == ".git"
                {
                    continue;
                }
                stack.push(path);
            } else if ft.is_file() && path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    Ok(())
}

fn classify_source(src: &str) -> SourceHits {
    let network = contains_any(
        src,
        &[
            "std::net::",
            "TcpStream",
            "UdpSocket",
            "TcpListener",
            "ToSocketAddrs",
            "reqwest::",
            "ureq::",
            "hyper::",
            "curl::",
            "tokio::net::",
            "async_std::net::",
            "socket2::",
        ],
    );
    let spawn = contains_any(
        src,
        &[
            "std::process::Command",
            "process::Command",
            "Command::new",
            "Command::spawn",
            "cc::",
            "cmake::",
            "bindgen::",
            "libc::system",
            "libc::exec",
            "os::unix::process",
        ],
    );
    let write_api = contains_any(
        src,
        &[
            "std::fs::write",
            "fs::write(",
            "File::create",
            "OpenOptions",
            "fs::copy",
            "fs::rename",
            "create_dir",
        ],
    );
    let abs = contains_any(
        src,
        &[
            "\"/tmp", "\"/home", "\"/var", "\"/etc", "\"/root", "\"/usr", "'/tmp", "'/home",
            "'/var", "'/etc", "'/root",
        ],
    );
    let uses_out_dir = src.contains("OUT_DIR");
    let write_outside = write_api && (abs || !uses_out_dir);
    SourceHits {
        network,
        spawn,
        write_outside,
    }
}

fn contains_any(src: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| src.contains(n))
}

fn crates_io_lock_packages(text: &str) -> Vec<LockPackage> {
    let mut out = Vec::new();
    let mut name: Option<String> = None;
    let mut version: Option<String> = None;
    let mut source: Option<String> = None;
    let mut checksum: Option<String> = None;
    let mut flush = |name: &mut Option<String>,
                     version: &mut Option<String>,
                     source: &mut Option<String>,
                     checksum: &mut Option<String>| {
        if let (Some(n), Some(v), Some(c)) = (name.take(), version.take(), checksum.take()) {
            let src = source.take();
            if is_crates_io_source(src.as_deref()) {
                out.push(LockPackage {
                    name: n,
                    version: v,
                    checksum: c,
                });
            }
        } else {
            name.take();
            version.take();
            source.take();
            checksum.take();
        }
    };
    for line in text.lines() {
        let t = line.trim();
        if t == "[[package]]" {
            flush(&mut name, &mut version, &mut source, &mut checksum);
            continue;
        }
        if t.starts_with('[') {
            continue;
        }
        if let Some(v) = toml_quoted(t, "name")
            && name.is_none()
        {
            name = Some(v);
        } else if let Some(v) = toml_quoted(t, "version")
            && version.is_none()
        {
            version = Some(v);
        } else if let Some(v) = toml_quoted(t, "source") {
            source = Some(v);
        } else if let Some(v) = toml_quoted(t, "checksum") {
            checksum = Some(v);
        }
    }
    flush(&mut name, &mut version, &mut source, &mut checksum);
    out
}

fn is_crates_io_source(source: Option<&str>) -> bool {
    match source {
        None => false,
        Some(s) if s.starts_with("git+") || s.starts_with("path+") => false,
        Some(s) => s.contains("crates.io") || s.contains("registry+") || s.contains("sparse+"),
    }
}

/// Civil date-time to Unix seconds. Fractional seconds are dropped. `Z` and
/// numeric offsets are accepted. Not a rustc invoke.
fn rfc3339_utc_to_unix(s: &str) -> Option<u64> {
    let s = s.trim();
    if s.len() < 19 {
        return None;
    }
    let bytes = s.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' || (bytes[10] != b'T' && bytes[10] != b't') {
        return None;
    }
    if bytes[13] != b':' || bytes[16] != b':' {
        return None;
    }
    let year: i32 = s[0..4].parse().ok()?;
    let month: u32 = s[5..7].parse().ok()?;
    let day: u32 = s[8..10].parse().ok()?;
    let hour: u32 = s[11..13].parse().ok()?;
    let minute: u32 = s[14..16].parse().ok()?;
    let second: u32 = s[17..19].parse().ok()?;
    if !(1..=12).contains(&month) || day == 0 || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let days = days_from_civil(year, month, day);
    let mut unix = days
        .checked_mul(i64::try_from(SECONDS_PER_DAY).ok()?)?
        .checked_add(i64::from(hour) * 3600)?
        .checked_add(i64::from(minute) * 60)?
        .checked_add(i64::from(second))?;
    let mut rest = &s[19..];
    if rest.starts_with('.') {
        rest = rest.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    }
    if rest.is_empty() || rest == "Z" || rest == "z" {
        return u64::try_from(unix).ok();
    }
    let sign = rest.as_bytes().first().copied()?;
    if sign != b'+' && sign != b'-' {
        return None;
    }
    let rest = &rest[1..];
    if rest.len() < 5 || rest.as_bytes()[2] != b':' {
        return None;
    }
    let oh: i64 = rest[0..2].parse().ok()?;
    let om: i64 = rest[3..5].parse().ok()?;
    let offset = oh * 3600 + om * 60;
    if sign == b'+' {
        unix = unix.checked_sub(offset)?;
    } else {
        unix = unix.checked_add(offset)?;
    }
    u64::try_from(unix).ok()
}

fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    // Howard Hinnant civil-from-days, shifted so 1970-01-01 is 0.
    let mut y = i64::from(year);
    if month <= 2 {
        y -= 1;
    }
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 {
        i64::from(month) - 3
    } else {
        i64::from(month) + 9
    };
    let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frozen_constants_match_plan() {
        assert_eq!(
            ALLOW_EVIDENCE_PATH,
            "crates/surmount-vendor-store/allow-evidence.json"
        );
        assert_eq!(PUBLISH_INDEX_REL, "vendor/crate-publish-times.json");
        assert_eq!(MIN_AGE_DAYS_DEFAULT, 3);
        assert_eq!(SCAN_THREADS_MAX, 32);
    }

    #[test]
    fn allow_kind_serde_is_kebab_case() {
        assert_eq!(
            serde_json::to_string(&AllowKind::BuildRs).unwrap(),
            "\"build-rs\""
        );
        assert_eq!(
            serde_json::to_string(&AllowKind::ProcMacro).unwrap(),
            "\"proc-macro\""
        );
        assert_eq!(
            serde_json::to_string(&AllowKind::AgeException).unwrap(),
            "\"age-exception\""
        );
    }

    #[test]
    fn fail_closed_ok_when_no_findings() {
        assert!(fail_closed(&ScanReport { findings: vec![] }).is_ok());
    }

    #[test]
    fn rfc3339_epoch_and_next_day() {
        assert_eq!(rfc3339_utc_to_unix("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(rfc3339_utc_to_unix("1970-01-02T00:00:00Z"), Some(86_400));
        assert_eq!(rfc3339_utc_to_unix("1970-01-01T00:00:00.000000Z"), Some(0));
    }

    #[test]
    fn crates_io_lock_packages_skips_git_and_workspace() {
        let lock = r#"
[[package]]
name = "workspace-only"
version = "0.1.0"

[[package]]
name = "from-git"
version = "1.0.0"
source = "git+https://github.com/example/foo?rev=abc#abc"
checksum = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"

[[package]]
name = "serde"
version = "1.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
"#;
        let pkgs = crates_io_lock_packages(lock);
        assert_eq!(pkgs.len(), 1);
        assert_eq!(pkgs[0].name, "serde");
        assert_eq!(pkgs[0].version, "1.0.0");
    }
}
