//! Last line of defense for the mail host: if RAM is almost gone or a watched
//! disk reaches its usage ceiling, SIGKILL builder hogs (Lean/Lake/rustc/nixbld).
//! Never mail, sshd, UI, et, grok-oss, tmux, or self.
//!
//! Thresholds are **host** `MemAvailable` and filesystem `statvfs` usage, not a
//! process RSS target. Tests use a fake proc tree; they never signal live PIDs.

#[cfg(unix)]
use std::ffi::CString;
use std::fs;
use std::io::{self, Write};
#[cfg(unix)]
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

pub const AVAIL_FLOOR_KIB: u64 = 16 * 1024 * 1024; // 16 GiB
pub const DISK_CEILING_PCT: u8 = 90;
pub const NIXBLD_UID_MIN: u32 = 30000;
pub const NIXBLD_UID_MAX: u32 = 34999;

const HOG_COMMS: &[&str] = &["lean", "lake", "rustc"];

const PROTECTED_COMMS: &[&str] = &[
    "systemd",
    "sshd",
    "sshd-session",
    "dbus-broker",
    "dbus-broker-launch",
    "systemd-journald",
    "journald",
    "stalwart",
    "stalwart-mail",
    "surmount-management-ui",
    "etserver",
    "etterminal",
    "surmount-scram",
    "just",
    "grok-oss",
    "tmux",
    "tmux: server",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Proc {
    pub pid: i32,
    pub uid: u32,
    pub rss_kib: u64,
    pub comm: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiskUsage {
    pub path: PathBuf,
    pub used_pct: u8,
    pub avail_gib: u64,
    pub total_bytes: u64,
    pub avail_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub mem_available_kib: u64,
    pub procs: Vec<Proc>,
    pub disks: Vec<DiskUsage>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cfg {
    pub avail_floor_kib: u64,
    pub nixbuilder_uid: Option<u32>,
    pub poll_interval_secs: u64,
    pub log_idle: bool,
    pub watch_disks: Vec<PathBuf>,
    pub disk_ceiling_pct: u8,
}

impl Default for Cfg {
    fn default() -> Self {
        Self {
            avail_floor_kib: AVAIL_FLOOR_KIB,
            nixbuilder_uid: None,
            poll_interval_secs: 1,
            log_idle: false,
            watch_disks: Vec::new(),
            disk_ceiling_pct: DISK_CEILING_PCT,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub pids: Vec<i32>,
    pub slice: Option<String>,
    pub tripped_disks: Vec<DiskUsage>,
}

impl Plan {
    pub fn is_idle(&self) -> bool {
        self.pids.is_empty() && self.slice.is_none() && self.tripped_disks.is_empty()
    }
}

/// --now always logs. --watch logs on change, or every poll when log_idle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogMode<'a> {
    Now,
    Watch { last: Option<&'a Plan> },
}

pub fn parse_meminfo(text: &str) -> Option<u64> {
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("MemAvailable:") {
            let num: String = rest.chars().filter(|c| c.is_ascii_digit()).collect();
            return num.parse().ok();
        }
    }
    None
}

pub fn parse_status(text: &str, pid: i32) -> Option<Proc> {
    let mut comm = String::new();
    let mut uid = None;
    let mut rss = None;
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("Name:") {
            comm = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("Uid:") {
            uid = v.split_whitespace().next().and_then(|s| s.parse().ok());
        } else if let Some(v) = line.strip_prefix("VmRSS:") {
            let num: String = v.chars().filter(|c| c.is_ascii_digit()).collect();
            rss = num.parse().ok();
        }
    }
    Some(Proc {
        pid,
        uid: uid?,
        rss_kib: rss.unwrap_or(0),
        comm,
    })
}

pub fn is_protected(p: &Proc) -> bool {
    let c = p.comm.as_str();
    PROTECTED_COMMS.contains(&c)
}

pub fn is_hog(p: &Proc, cfg: &Cfg) -> bool {
    if is_protected(p) {
        return false;
    }
    let c = p.comm.to_ascii_lowercase();
    if HOG_COMMS.iter().any(|n| c == *n) {
        return true;
    }
    if let Some(u) = cfg.nixbuilder_uid
        && p.uid == u
    {
        return true;
    }
    (NIXBLD_UID_MIN..=NIXBLD_UID_MAX).contains(&p.uid)
}

pub fn calc_used_pct(total_bytes: u64, avail_bytes: u64) -> u8 {
    if total_bytes == 0 || avail_bytes >= total_bytes {
        return 0;
    }
    let used = u128::from(total_bytes - avail_bytes);
    let total = u128::from(total_bytes);
    let pct = used * 100 / total;
    u8::try_from(pct.min(100)).unwrap_or(100)
}

#[cfg(unix)]
pub fn read_disk_usage(path: &Path) -> io::Result<DiskUsage> {
    const GIB_BYTES: u64 = 1024 * 1024 * 1024;
    let c_path = CString::new(path.as_os_str().as_bytes()).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "path contains interior NUL byte",
        )
    })?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::zeroed();
    // SAFETY: c_path is NUL-terminated and stat points to valid writable storage.
    let rc = unsafe { libc::statvfs(c_path.as_ptr(), stat.as_mut_ptr()) };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: libc::statvfs succeeded and initialized stat.
    let stat = unsafe { stat.assume_init() };
    let frsize = if stat.f_frsize != 0 {
        u128::from(stat.f_frsize)
    } else {
        u128::from(stat.f_bsize)
    };
    let total_u128 = u128::from(stat.f_blocks).saturating_mul(frsize);
    let avail_u128 = u128::from(stat.f_bavail).saturating_mul(frsize);
    let total_bytes = u64::try_from(total_u128).unwrap_or(u64::MAX);
    let avail_bytes = u64::try_from(avail_u128).unwrap_or(u64::MAX);
    let used_pct = calc_used_pct(total_bytes, avail_bytes);
    let avail_gib = avail_bytes / GIB_BYTES;
    Ok(DiskUsage {
        path: path.to_path_buf(),
        used_pct,
        avail_gib,
        total_bytes,
        avail_bytes,
    })
}

#[cfg(not(unix))]
pub fn read_disk_usage(_path: &Path) -> io::Result<DiskUsage> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "statvfs is only supported on Unix",
    ))
}

pub fn sample_disks(paths: &[PathBuf]) -> (Vec<DiskUsage>, Vec<(PathBuf, String)>) {
    let mut disks = Vec::new();
    let mut errs = Vec::new();
    for path in paths {
        match read_disk_usage(path) {
            Ok(usage) => disks.push(usage),
            Err(e) => errs.push((path.clone(), e.to_string())),
        }
    }
    (disks, errs)
}

pub fn plan_scram(snap: &Snapshot, cfg: &Cfg) -> Plan {
    let ram_tripped = snap.mem_available_kib < cfg.avail_floor_kib;
    let tripped_disks: Vec<DiskUsage> = snap
        .disks
        .iter()
        .filter(|d| d.used_pct >= cfg.disk_ceiling_pct)
        .cloned()
        .collect();
    if !ram_tripped && tripped_disks.is_empty() {
        return Plan::default();
    }
    let mut hogs: Vec<&Proc> = snap.procs.iter().filter(|p| is_hog(p, cfg)).collect();
    hogs.sort_by_key(|b| std::cmp::Reverse(b.rss_kib));
    let pids: Vec<i32> = hogs.iter().map(|p| p.pid).collect();
    let slice = cfg.nixbuilder_uid.map(|u| format!("user-{u}.slice"));
    Plan {
        pids,
        slice,
        tripped_disks,
    }
}

pub fn read_snapshot(proc_root: &Path, cfg: &Cfg) -> io::Result<Snapshot> {
    let mem = fs::read_to_string(proc_root.join("meminfo"))?;
    let mem_available_kib = parse_meminfo(&mem)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "MemAvailable missing"))?;
    let mut procs = Vec::new();
    let rd = match fs::read_dir(proc_root) {
        Ok(r) => r,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(Snapshot {
                mem_available_kib,
                procs,
                disks: Vec::new(),
            });
        }
        Err(e) => return Err(e),
    };
    for ent in rd.flatten() {
        let name = ent.file_name();
        let Some(pid) = name.to_str().and_then(|s| s.parse::<i32>().ok()) else {
            continue;
        };
        let status_path = ent.path().join("status");
        let Ok(text) = fs::read_to_string(&status_path) else {
            continue;
        };
        if let Some(p) = parse_status(&text, pid) {
            let _ = cfg;
            procs.push(p);
        }
    }
    Ok(Snapshot {
        mem_available_kib,
        procs,
        disks: Vec::new(),
    })
}

pub fn lookup_nixbuilder_uid(passwd: &str) -> Option<u32> {
    for line in passwd.lines() {
        let mut parts = line.split(':');
        let name = parts.next()?;
        if name != "nixbuilder" {
            continue;
        }
        let _pw = parts.next()?;
        return parts.next()?.parse().ok();
    }
    None
}

/// SIGKILL listed PIDs. Errors are collected; we keep going.
pub fn kill_pids(pids: &[i32]) -> Vec<(i32, String)> {
    let mut errs = Vec::new();
    for &pid in pids {
        // SAFETY: kill is defined for any pid; ESRCH is reported as error.
        let rc = unsafe { libc_kill(pid, 9) };
        if rc != 0 {
            errs.push((pid, format!("kill {pid}: errno")));
        }
    }
    errs
}

#[cfg(unix)]
unsafe fn libc_kill(pid: i32, sig: i32) -> i32 {
    unsafe { libc::kill(pid as libc::pid_t, sig) }
}

#[cfg(not(unix))]
unsafe fn libc_kill(_pid: i32, _sig: i32) -> i32 {
    -1
}

pub fn slice_unit(uid: u32) -> String {
    format!("user-{uid}.slice")
}

/// Watch: idle Plan is silent unless log_idle. Unchanged Plan is silent
/// unless log_idle. Transition and kill still write.
pub fn should_log_watch(cfg: &Cfg, last: Option<&Plan>, plan: &Plan) -> bool {
    if cfg.log_idle {
        return true;
    }
    if plan.is_idle() {
        return false;
    }
    last != Some(plan)
}

/// Write one plan line when the mode says to. --now always writes.
/// Returns whether a line was written.
pub fn log_plan(
    mut w: impl Write,
    cfg: &Cfg,
    plan: &Plan,
    avail: u64,
    mode: LogMode<'_>,
) -> io::Result<bool> {
    let should = match mode {
        LogMode::Now => true,
        LogMode::Watch { last } => should_log_watch(cfg, last, plan),
    };
    if !should {
        return Ok(false);
    }
    if plan.tripped_disks.is_empty() {
        writeln!(
            w,
            "surmount-scram: MemAvailable={avail} KiB floor={} KiB pids={:?} slice={:?}",
            cfg.avail_floor_kib, plan.pids, plan.slice
        )?;
    } else {
        let disks: Vec<String> = plan
            .tripped_disks
            .iter()
            .map(|d| {
                format!(
                    "{} {}% avail={}GiB",
                    d.path.display(),
                    d.used_pct,
                    d.avail_gib
                )
            })
            .collect();
        writeln!(
            w,
            "surmount-scram: MemAvailable={avail} KiB floor={} KiB disk_ceiling={}% tripped_disks=[{}] pids={:?} slice={:?}",
            cfg.avail_floor_kib,
            cfg.disk_ceiling_pct,
            disks.join(", "),
            plan.pids,
            plan.slice
        )?;
    }
    Ok(true)
}

/// --now: always one line, including idle Plan.
pub fn log_plan_now(w: impl Write, cfg: &Cfg, plan: &Plan, avail: u64) -> io::Result<bool> {
    log_plan(w, cfg, plan, avail, LogMode::Now)
}

pub fn proc_root_from_env() -> PathBuf {
    std::env::var("SURMOUNT_SCRAM_PROC")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/proc"))
}

pub fn passwd_from_env() -> PathBuf {
    std::env::var("SURMOUNT_SCRAM_PASSWD")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/etc/passwd"))
}
