//! Dest Nix store cutover onto `/mnt/hdd`.
//!
//! Subcommands: `pre-sync` | `cutover` | `cleanup`.
//! This library plans argv and guards. Tests never run dest live cutover
//! or dest live cleanup.

use std::ffi::CString;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const DEST_HDD_UUID: &str = "8534d085-41dd-4ce0-9660-c6a6322c931a";
pub const NIX_SRC: &str = "/nix/";
pub const NIX_DST: &str = "/mnt/hdd/nix/";
pub const HDD_ROOT: &str = "/mnt/hdd";
pub const CLEANUP_TMP: &str = "/mnt/hdd/nix-hdd-cutover-root-bind";
pub const LIVE_NIX: &str = "/nix";
pub const CURRENT_SYSTEM: &str = "/run/current-system";
pub const DB_SQLITE_REL: &str = "var/nix/db/db.sqlite";

mod fail_closed;
pub use fail_closed::{
    ACTIVATABLE_GCROOT, CUTOVER_PASS_LINE, TOPLEVEL_GCROOT, cutover_fail_closed,
};

pub const USAGE: &str = "\
Usage:
  dest-nix-hdd-cutover pre-sync
  dest-nix-hdd-cutover cutover [--require-path STORE-PATH]...
  dest-nix-hdd-cutover cleanup
  dest-nix-hdd-cutover --help

Copy dest /nix onto dest /mnt/hdd, then cut over, then delete the old
root copy. pre-sync is allowed while dest rustc/cargo/nix clients run.
cutover and cleanup refuse those clients (nix-daemon is allowed).
After rsync, cutover fails closed unless backing db.sqlite is a non-empty
file, /run/current-system and surmount-2-activatable resolve under
/mnt/hdd/nix/store, surmount-2-toplevel does the same when present, and
each --require-path exists under /mnt/hdd/nix/store.
";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Help,
    PreSync,
    Cutover,
    Cleanup,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    pub phase: Phase,
    pub require_paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub message: String,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

impl Error {
    fn msg(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

pub fn parse_args<I, S>(args: I) -> Result<Args, Error>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut iter = args.into_iter();
    let _argv0 = iter.next();
    let rest: Vec<String> = iter.map(|s| s.as_ref().to_string()).collect();
    if rest.is_empty() {
        return Err(Error::msg(
            "subcommand required: pre-sync | cutover | cleanup",
        ));
    }
    let mut phase = None;
    let mut require_paths = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        let tok = rest[i].as_str();
        match tok {
            "-h" | "--help" | "help" => {
                if phase.is_some() || !require_paths.is_empty() {
                    return Err(Error::msg(format!("unexpected arguments: {tok}")));
                }
                phase = Some(Phase::Help);
            }
            "pre-sync" => {
                if phase.is_some() {
                    return Err(Error::msg(format!("unexpected arguments: {tok}")));
                }
                phase = Some(Phase::PreSync);
            }
            "cutover" => {
                if phase.is_some() {
                    return Err(Error::msg(format!("unexpected arguments: {tok}")));
                }
                phase = Some(Phase::Cutover);
            }
            "cleanup" => {
                if phase.is_some() {
                    return Err(Error::msg(format!("unexpected arguments: {tok}")));
                }
                phase = Some(Phase::Cleanup);
            }
            "--require-path" => {
                i += 1;
                if i >= rest.len() {
                    return Err(Error::msg("missing value for --require-path"));
                }
                let p = rest[i].as_str();
                if p.is_empty() || p.starts_with('-') {
                    return Err(Error::msg("missing value for --require-path"));
                }
                require_paths.push(PathBuf::from(p));
            }
            other if let Some(p) = other.strip_prefix("--require-path=") => {
                if p.is_empty() {
                    return Err(Error::msg("missing value for --require-path"));
                }
                require_paths.push(PathBuf::from(p));
            }
            other if other.starts_with('-') => {
                return Err(Error::msg(format!("unexpected arguments: {other}")));
            }
            other => {
                return Err(Error::msg(format!("unknown subcommand: {other}")));
            }
        }
        i += 1;
    }
    let Some(phase) = phase else {
        return Err(Error::msg(
            "subcommand required: pre-sync | cutover | cleanup",
        ));
    };
    if !require_paths.is_empty() && phase != Phase::Cutover {
        return Err(Error::msg("--require-path is only valid with cutover"));
    }
    Ok(Args {
        phase,
        require_paths,
    })
}

pub fn rsync_argv() -> Vec<String> {
    vec![
        "rsync".into(),
        "-aHAX".into(),
        "--numeric-ids".into(),
        NIX_SRC.into(),
        NIX_DST.into(),
    ]
}

pub fn systemctl_stop_argv() -> Vec<String> {
    vec![
        "systemctl".into(),
        "stop".into(),
        "nix-daemon.socket".into(),
        "nix-daemon.service".into(),
    ]
}

pub fn cleanup_tmp_under_hdd(tmp: &Path) -> bool {
    tmp.starts_with("/mnt/hdd/") && tmp != Path::new("/mnt/hdd") && tmp != Path::new("/mnt/hdd/")
}

pub fn cleanup_bind_argv(tmp: &Path) -> Result<Vec<String>, Error> {
    if !cleanup_tmp_under_hdd(tmp) {
        return Err(Error::msg(
            "cleanup bind tmp must be under /mnt/hdd (not /)",
        ));
    }
    Ok(vec![
        "mount".into(),
        "--bind".into(),
        "/".into(),
        tmp.to_string_lossy().into_owned(),
    ])
}

pub fn cleanup_umount_argv(tmp: &Path) -> Result<Vec<String>, Error> {
    if !cleanup_tmp_under_hdd(tmp) {
        return Err(Error::msg(
            "cleanup umount tmp must be under /mnt/hdd (not /)",
        ));
    }
    Ok(vec!["umount".into(), tmp.to_string_lossy().into_owned()])
}

pub fn argv_has_rbind(argv: &[String]) -> bool {
    argv.iter().any(|a| a == "--rbind")
}

pub fn st_dev_of(path: &Path) -> std::io::Result<u64> {
    Ok(fs::metadata(path)?.dev())
}

/// Delete `<tmp>/nix` only when that tree is still on the root disk
/// (same st_dev as the bind of `/`) and is not the live HDD `/nix`.
pub fn st_dev_guard(tmp_nix_dev: u64, tmp_root_dev: u64, live_nix_dev: u64) -> Result<(), Error> {
    if tmp_nix_dev != tmp_root_dev {
        return Err(Error::msg(
            "refuse delete: <tmp>/nix st_dev must equal <tmp> (root sdf2)",
        ));
    }
    if tmp_nix_dev == live_nix_dev {
        return Err(Error::msg(
            "refuse delete: <tmp>/nix st_dev must differ from live /nix (hdd sde1)",
        ));
    }
    Ok(())
}

pub fn is_refused_builder_comm(comm: &str) -> bool {
    let c = comm.trim();
    if c == "nix-daemon" {
        return false;
    }
    c == "rustc" || c == "cargo" || c == "nix" || c.starts_with("nix-")
}

pub fn builder_comms(proc_root: &Path) -> std::io::Result<Vec<String>> {
    let mut out = Vec::new();
    let rd = match fs::read_dir(proc_root) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(e),
    };
    for ent in rd.flatten() {
        let name = ent.file_name();
        if name.to_str().and_then(|s| s.parse::<u32>().ok()).is_none() {
            continue;
        }
        let comm_path = ent.path().join("comm");
        let comm = match fs::read_to_string(&comm_path) {
            Ok(s) => s.trim().to_string(),
            Err(_) => continue,
        };
        if is_refused_builder_comm(&comm) {
            out.push(comm);
        }
    }
    Ok(out)
}

pub fn preflight_builders(phase: Phase, comms: &[String]) -> Result<(), Error> {
    match phase {
        Phase::Help | Phase::PreSync => Ok(()),
        Phase::Cutover | Phase::Cleanup => {
            if comms.is_empty() {
                Ok(())
            } else {
                Err(Error::msg(format!(
                    "refuse {phase:?}: dest /proc has rustc/cargo/nix except nix-daemon: {}",
                    comms.join(",")
                )))
            }
        }
    }
}

pub fn preflight_uuid(got: &str) -> Result<(), Error> {
    if got.trim() == DEST_HDD_UUID {
        Ok(())
    } else {
        Err(Error::msg(format!(
            "dest /mnt/hdd UUID must be {DEST_HDD_UUID}, got {}",
            got.trim()
        )))
    }
}

pub fn preflight_nix_source_uuid(got: &str) -> Result<(), Error> {
    if got.trim() == DEST_HDD_UUID {
        Ok(())
    } else {
        Err(Error::msg(format!(
            "cleanup requires /nix source UUID {DEST_HDD_UUID}, got {}",
            got.trim()
        )))
    }
}

pub fn preflight_space(hdd_free: u64, nix_used: u64) -> Result<(), Error> {
    if hdd_free >= nix_used {
        Ok(())
    } else {
        Err(Error::msg(format!(
            "dest /mnt/hdd free {hdd_free} is less than dest /nix used {nix_used}"
        )))
    }
}

pub fn device_for_mount(mounts: &str, mountpoint: &str) -> Option<String> {
    let mut found = None;
    for line in mounts.lines() {
        let mut parts = line.split_whitespace();
        let src = parts.next()?;
        let dst = parts.next()?;
        if dst == mountpoint {
            found = Some(src.to_string());
        }
    }
    found
}

pub fn uuid_for_device(by_uuid_dir: &Path, dev: &Path) -> Result<String, Error> {
    let want = fs::canonicalize(dev).unwrap_or_else(|_| dev.to_path_buf());
    let rd = fs::read_dir(by_uuid_dir).map_err(|e| Error::msg(format!("by-uuid: {e}")))?;
    for ent in rd.flatten() {
        let p = ent.path();
        let target = fs::canonicalize(&p).unwrap_or(p.clone());
        if target == want {
            return Ok(ent.file_name().to_string_lossy().into_owned());
        }
    }
    Err(Error::msg(format!(
        "no UUID for {} under {}",
        dev.display(),
        by_uuid_dir.display()
    )))
}

pub fn db_sqlite_path(hdd_nix: &Path) -> PathBuf {
    hdd_nix.join(DB_SQLITE_REL)
}

pub fn current_system_copied(current_system: &Path, hdd_nix: &Path) -> Result<(), Error> {
    let target = fs::read_link(current_system).unwrap_or_else(|_| current_system.to_path_buf());
    let rel = target
        .strip_prefix("/nix")
        .or_else(|_| target.strip_prefix("/nix/"))
        .map_err(|_| Error::msg(format!("{} is not under /nix", target.display())))?;
    let hdd_path = hdd_nix.join(rel);
    if hdd_path.exists() {
        Ok(())
    } else {
        Err(Error::msg(format!(
            "/run/current-system {} missing under {}",
            hdd_path.display(),
            hdd_nix.display()
        )))
    }
}

fn statvfs_bytes(path: &Path) -> Result<(u64, u64), Error> {
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    let c = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| Error::msg(format!("statvfs path: {}", path.display())))?;
    let rc = unsafe { libc::statvfs(c.as_ptr(), &mut s) };
    if rc != 0 {
        return Err(Error::msg(format!("statvfs {}: errno", path.display())));
    }
    let frsize = s.f_frsize as u64;
    let free = s.f_bavail.wrapping_mul(frsize);
    let used = s.f_blocks.wrapping_sub(s.f_bfree).wrapping_mul(frsize);
    Ok((free, used))
}

fn live_uuid(mountpoint: &str) -> Result<String, Error> {
    let mounts = fs::read_to_string("/proc/self/mounts")
        .map_err(|e| Error::msg(format!("/proc/self/mounts: {e}")))?;
    let dev = device_for_mount(&mounts, mountpoint)
        .ok_or_else(|| Error::msg(format!("no mount for {mountpoint} in /proc/self/mounts")))?;
    uuid_for_device(Path::new("/dev/disk/by-uuid"), Path::new(&dev))
}

fn run_argv(argv: &[String]) -> Result<(), Error> {
    if argv.is_empty() {
        return Err(Error::msg("empty argv"));
    }
    if argv_has_rbind(argv) {
        return Err(Error::msg("refusing --rbind"));
    }
    let status = Command::new(&argv[0])
        .args(&argv[1..])
        .status()
        .map_err(|e| Error::msg(format!("{}: {e}", argv[0])))?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::msg(format!(
            "{} exit {}",
            argv.join(" "),
            status.code().unwrap_or(-1)
        )))
    }
}

pub fn run(args: Args) -> Result<(), Error> {
    match args.phase {
        Phase::Help => {
            print!("{USAGE}");
            Ok(())
        }
        Phase::PreSync => run_pre_sync(),
        Phase::Cutover => run_cutover(&args.require_paths),
        Phase::Cleanup => run_cleanup(),
    }
}

fn run_pre_sync() -> Result<(), Error> {
    preflight_uuid(&live_uuid(HDD_ROOT)?)?;
    let (hdd_free, _) = statvfs_bytes(Path::new(HDD_ROOT))?;
    let (_, nix_used) = statvfs_bytes(Path::new(LIVE_NIX))?;
    preflight_space(hdd_free, nix_used)?;
    let _ = fs::create_dir_all(NIX_DST);
    run_argv(&rsync_argv())
}

fn run_cutover(require_paths: &[PathBuf]) -> Result<(), Error> {
    preflight_uuid(&live_uuid(HDD_ROOT)?)?;
    let (hdd_free, _) = statvfs_bytes(Path::new(HDD_ROOT))?;
    let (_, nix_used) = statvfs_bytes(Path::new(LIVE_NIX))?;
    preflight_space(hdd_free, nix_used)?;
    let comms = builder_comms(Path::new("/proc")).map_err(|e| Error::msg(format!("/proc: {e}")))?;
    preflight_builders(Phase::Cutover, &comms)?;
    run_argv(&systemctl_stop_argv())?;
    let _ = fs::create_dir_all(NIX_DST);
    run_argv(&rsync_argv())?;
    let line = cutover_fail_closed(
        Path::new("/mnt/hdd/nix"),
        Path::new(CURRENT_SYSTEM),
        Path::new(ACTIVATABLE_GCROOT),
        Path::new(TOPLEVEL_GCROOT),
        require_paths,
    )?;
    println!("{line}");
    Ok(())
}

fn run_cleanup() -> Result<(), Error> {
    preflight_nix_source_uuid(&live_uuid(LIVE_NIX)?)?;
    let comms = builder_comms(Path::new("/proc")).map_err(|e| Error::msg(format!("/proc: {e}")))?;
    preflight_builders(Phase::Cleanup, &comms)?;
    let tmp = Path::new(CLEANUP_TMP);
    let _ = fs::create_dir_all(tmp);
    run_argv(&cleanup_bind_argv(tmp)?)?;
    let tmp_root_dev = st_dev_of(tmp).map_err(|e| Error::msg(format!("stat tmp: {e}")))?;
    let tmp_nix = tmp.join("nix");
    let tmp_nix_dev = st_dev_of(&tmp_nix).map_err(|e| Error::msg(format!("stat tmp/nix: {e}")))?;
    let live_nix_dev =
        st_dev_of(Path::new(LIVE_NIX)).map_err(|e| Error::msg(format!("stat /nix: {e}")))?;
    if let Err(e) = st_dev_guard(tmp_nix_dev, tmp_root_dev, live_nix_dev) {
        let _ = run_argv(&cleanup_umount_argv(tmp)?);
        return Err(e);
    }
    fs::remove_dir_all(&tmp_nix).map_err(|e| Error::msg(format!("delete tmp/nix: {e}")))?;
    run_argv(&cleanup_umount_argv(tmp)?)
}
