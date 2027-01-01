//! Dest dedicated Nix SSD and home/var pool CLI: inspect, format-blank,
//! sync-onto, sync-trees, cutover-direct, cleanup-hdd-nix,
//! cleanup-shadowed-root.
//!
//! This library plans argv and guards. Tests never format dest `/dev/sda`,
//! `/dev/sdc`, or `/dev/sdd`, never rsync dest live `/nix` `/home` `/var`,
//! never bind-mount dest live `/nix`, and never run dest live cutover or
//! dest live cleanup.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use inspect::{default_label_for_by_id, live_inspect_layout};
use sync_trees::{default_mount_for_pool, parse_pool_kind, run_sync_trees};

pub const NIX_SRC: &str = "/nix/";
pub const HDD_ROOT: &str = "/mnt/hdd";
pub const HDD_NIX: &str = "/mnt/hdd/nix";
pub const CLEANUP_TMP: &str = "/mnt/hdd/nix-hdd-cutover-root-bind";
pub const LIVE_NIX: &str = "/nix";
pub const CURRENT_SYSTEM: &str = "/run/current-system";
pub const DB_SQLITE_REL: &str = "var/nix/db/db.sqlite";
pub const CUTOVER_DIRECT_LINE: &str =
    "Hunter writes UUID into host-local hardware, just deploy surmount-2, reboot";

mod cleanup_hdd_nix;
mod cleanup_shadowed_root;
mod fail_closed;
mod format_blank;
mod inspect;
mod sync_onto;
mod sync_trees;
pub use cleanup_hdd_nix::{
    CleanupHddNixGuard, cleanup_hdd_nix_guard, mountinfo_root_for, mounts_fields,
};
pub use cleanup_shadowed_root::{
    SHADOWED_DIRS, ShadowedLiveDevs, VerifiedShadowedDirs, delete_shadowed_contents,
    shadowed_root_bind_argv, shadowed_root_st_dev_guard,
};
pub use fail_closed::{
    ACTIVATABLE_GCROOT, CUTOVER_PASS_LINE, TOPLEVEL_GCROOT, cutover_fail_closed,
};
pub use format_blank::{
    EXT4_LABEL, FormatPlan, format_blank_plan, mkfs_ext4_argv, sfdisk_script, sfdisk_script_for,
};
pub use inspect::{
    DEST_HDD_SSD_BY_ID, DEST_HOME_SSD_BY_ID, DEST_NIX_SSD_BY_ID, DEST_ROOT_SSD_BY_ID,
    DEST_SPARE_SSD_BY_ID, DEST_VAR_SSD_BY_ID, GPT_LINUX_FS_GUID, HOME_LABEL, InspectLayout,
    InspectStatus, PartitionProbe, VAR_LABEL, inspect_disk, inspect_target,
};
pub use sync_onto::{PROVISION_MOUNT, rsync_onto_argv, sync_mount_allowed, sync_onto_fail_closed};
pub use sync_trees::{
    HOME_PROVISION_MOUNT, PoolKind, VAR_PROVISION_MOUNT, harden_secrets, set_tmp_mode,
    sync_trees_mount_allowed, sync_trees_rsync_argv,
};

pub const USAGE: &str = "\
Usage:
  dest-nix-hdd-cutover inspect [--by-id BY-ID] [--expect-label LABEL]
  dest-nix-hdd-cutover format-blank [--by-id BY-ID] [--label LABEL]
  dest-nix-hdd-cutover sync-onto [--mount MOUNT] [--require-path STORE-PATH]...
  dest-nix-hdd-cutover sync-trees --pool home|var [--mount MOUNT]
  dest-nix-hdd-cutover cutover-direct
  dest-nix-hdd-cutover cleanup-hdd-nix
  dest-nix-hdd-cutover cleanup-shadowed-root
  dest-nix-hdd-cutover --help

Inspect a dedicated dest SSD by /dev/disk/by-id. Default --by-id is dest
/nix (sda). format-blank GPT one partition and ext4 --label (default from
--by-id: surmount-nix, surmount-home, or surmount-var) after inspect.
sync-onto rsyncs live /nix/ onto --mount (default /mnt/nix-provision, not
under /mnt/hdd/nix). sync-trees --pool home rsyncs /home then /srv onto
--mount (default /mnt/home-provision). sync-trees --pool var rsyncs /var
excluding /run and /lock then /tmp onto --mount (default
/mnt/var-provision). cutover-direct prints: Hunter writes UUID into
host-local hardware, just deploy surmount-2, reboot. It does not
bind-mount onto /mnt/hdd and does not rewrite host-local.
cleanup-hdd-nix deletes /mnt/hdd/nix only after live /nix is a dedicated
direct mount whose UUID is distinct from dest root and dest /mnt/hdd
(no bind alias of /mnt/hdd or /mnt/hdd/nix). cleanup-shadowed-root
deletes leftover /nix /home /srv /var /tmp on dest root sdf2 after live
/nix /home /srv /var /tmp are mounted and differ from root.
";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Help,
    Inspect,
    FormatBlank,
    SyncOnto,
    SyncTrees,
    CutoverDirect,
    CleanupHddNix,
    CleanupShadowedRoot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    pub phase: Phase,
    pub by_id: String,
    pub mount: PathBuf,
    pub require_paths: Vec<PathBuf>,
    pub expect_label: Option<String>,
    pub label: String,
    pub pool: Option<PoolKind>,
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
    pub(crate) fn msg(message: impl Into<String>) -> Self {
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
            "subcommand required: inspect | format-blank | sync-onto | sync-trees | cutover-direct | cleanup-hdd-nix | cleanup-shadowed-root",
        ));
    }
    let mut phase = None;
    let mut by_id = None;
    let mut mount = None;
    let mut require_paths = Vec::new();
    let mut expect_label = None;
    let mut label = None;
    let mut pool = None;
    let mut i = 0;
    while i < rest.len() {
        let tok = rest[i].as_str();
        match tok {
            "-h" | "--help" | "help" => {
                if phase.is_some()
                    || by_id.is_some()
                    || mount.is_some()
                    || !require_paths.is_empty()
                    || expect_label.is_some()
                    || label.is_some()
                    || pool.is_some()
                {
                    return Err(Error::msg(format!("unexpected arguments: {tok}")));
                }
                phase = Some(Phase::Help);
            }
            "inspect" => set_phase(&mut phase, Phase::Inspect)?,
            "format-blank" => set_phase(&mut phase, Phase::FormatBlank)?,
            "sync-onto" => set_phase(&mut phase, Phase::SyncOnto)?,
            "sync-trees" => set_phase(&mut phase, Phase::SyncTrees)?,
            "cutover-direct" => set_phase(&mut phase, Phase::CutoverDirect)?,
            "cleanup-hdd-nix" => set_phase(&mut phase, Phase::CleanupHddNix)?,
            "cleanup-shadowed-root" => set_phase(&mut phase, Phase::CleanupShadowedRoot)?,
            "--by-id" => {
                i += 1;
                let Some(v) = rest.get(i) else {
                    return Err(Error::msg("--by-id requires a value"));
                };
                if by_id.is_some() {
                    return Err(Error::msg("duplicate --by-id"));
                }
                by_id = Some(v.clone());
            }
            "--mount" => {
                i += 1;
                let Some(v) = rest.get(i) else {
                    return Err(Error::msg("--mount requires a value"));
                };
                if mount.is_some() {
                    return Err(Error::msg("duplicate --mount"));
                }
                mount = Some(PathBuf::from(v));
            }
            "--require-path" => {
                i += 1;
                let Some(v) = rest.get(i) else {
                    return Err(Error::msg("--require-path requires a store path"));
                };
                require_paths.push(PathBuf::from(v));
            }
            "--expect-label" => {
                i += 1;
                let Some(v) = rest.get(i) else {
                    return Err(Error::msg("--expect-label requires a value"));
                };
                if expect_label.is_some() {
                    return Err(Error::msg("duplicate --expect-label"));
                }
                expect_label = Some(v.clone());
            }
            "--label" => {
                i += 1;
                let Some(v) = rest.get(i) else {
                    return Err(Error::msg("--label requires a value"));
                };
                if label.is_some() {
                    return Err(Error::msg("duplicate --label"));
                }
                label = Some(v.clone());
            }
            "--pool" => {
                i += 1;
                let Some(v) = rest.get(i) else {
                    return Err(Error::msg("--pool requires a value"));
                };
                if pool.is_some() {
                    return Err(Error::msg("duplicate --pool"));
                }
                pool = Some(parse_pool_kind(v)?);
            }
            other if let Some(v) = other.strip_prefix("--by-id=") => {
                if by_id.is_some() {
                    return Err(Error::msg("duplicate --by-id"));
                }
                by_id = Some(v.to_string());
            }
            other if let Some(v) = other.strip_prefix("--mount=") => {
                if mount.is_some() {
                    return Err(Error::msg("duplicate --mount"));
                }
                mount = Some(PathBuf::from(v));
            }
            other if let Some(v) = other.strip_prefix("--require-path=") => {
                require_paths.push(PathBuf::from(v));
            }
            other if let Some(v) = other.strip_prefix("--expect-label=") => {
                if expect_label.is_some() {
                    return Err(Error::msg("duplicate --expect-label"));
                }
                expect_label = Some(v.to_string());
            }
            other if let Some(v) = other.strip_prefix("--label=") => {
                if label.is_some() {
                    return Err(Error::msg("duplicate --label"));
                }
                label = Some(v.to_string());
            }
            other if let Some(v) = other.strip_prefix("--pool=") => {
                if pool.is_some() {
                    return Err(Error::msg("duplicate --pool"));
                }
                pool = Some(parse_pool_kind(v)?);
            }
            other if other.starts_with('-') => {
                return Err(Error::msg(format!("unknown flag: {other}")));
            }
            other => {
                return Err(Error::msg(format!("unexpected arguments: {other}")));
            }
        }
        i += 1;
    }
    let Some(phase) = phase else {
        return Err(Error::msg(
            "subcommand required: inspect | format-blank | sync-onto | sync-trees | cutover-direct | cleanup-hdd-nix | cleanup-shadowed-root",
        ));
    };
    if by_id.is_some() && phase != Phase::Inspect && phase != Phase::FormatBlank {
        return Err(Error::msg(
            "--by-id is only valid with inspect | format-blank",
        ));
    }
    if expect_label.is_some() && phase != Phase::Inspect {
        return Err(Error::msg("--expect-label is only valid with inspect"));
    }
    if label.is_some() && phase != Phase::FormatBlank {
        return Err(Error::msg("--label is only valid with format-blank"));
    }
    if pool.is_some() && phase != Phase::SyncTrees {
        return Err(Error::msg("--pool is only valid with sync-trees"));
    }
    if mount.is_some() && phase != Phase::SyncOnto && phase != Phase::SyncTrees {
        return Err(Error::msg(
            "--mount is only valid with sync-onto | sync-trees",
        ));
    }
    if !require_paths.is_empty() && phase != Phase::SyncOnto {
        return Err(Error::msg("--require-path is only valid with sync-onto"));
    }
    if phase == Phase::SyncTrees && pool.is_none() {
        return Err(Error::msg("sync-trees --pool is required"));
    }
    let by_id = by_id.unwrap_or_else(|| DEST_NIX_SSD_BY_ID.to_string());
    let label = label.unwrap_or_else(|| default_label_for_by_id(&by_id).to_string());
    let mount = match (phase, pool) {
        (Phase::SyncTrees, Some(p)) => {
            mount.unwrap_or_else(|| PathBuf::from(default_mount_for_pool(p)))
        }
        _ => mount.unwrap_or_else(|| PathBuf::from(PROVISION_MOUNT)),
    };
    if phase == Phase::SyncOnto {
        sync_mount_allowed(&mount)?;
    }
    if phase == Phase::SyncTrees {
        sync_trees_mount_allowed(&mount)?;
    }
    Ok(Args {
        phase,
        by_id,
        mount,
        require_paths,
        expect_label,
        label,
        pool,
    })
}

fn set_phase(slot: &mut Option<Phase>, next: Phase) -> Result<(), Error> {
    if slot.is_some() {
        return Err(Error::msg(format!("unexpected arguments: {next:?}")));
    }
    *slot = Some(next);
    Ok(())
}

pub fn argv_has_rbind(argv: &[String]) -> bool {
    argv.iter().any(|a| a == "--rbind")
}

pub fn is_refused_builder_comm(comm: &str) -> bool {
    let c = comm.trim();
    if c == "nix-daemon" {
        return false;
    }
    c == "rustc" || c == "cargo" || c == "nix" || c.starts_with("nix-")
}

pub fn builder_comms(proc_root: &Path) -> Result<Vec<String>, std::io::Error> {
    let mut out = Vec::new();
    let rd = fs::read_dir(proc_root)?;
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
        Phase::Help
        | Phase::Inspect
        | Phase::SyncOnto
        | Phase::SyncTrees
        | Phase::CutoverDirect => Ok(()),
        Phase::FormatBlank | Phase::CleanupHddNix | Phase::CleanupShadowedRoot => {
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

pub fn device_for_mount(mounts: &str, mountpoint: &str) -> Option<String> {
    let mut found = None;
    for line in mounts.lines() {
        let mut parts = line.split_whitespace();
        let Some(src) = parts.next() else {
            continue;
        };
        let Some(dst) = parts.next() else {
            continue;
        };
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
    let target = fs::read_link(current_system).map_err(|_| {
        Error::msg(format!(
            "missing {}. Build the closure on surmount-2, then dest-nix-hdd-cutover sync-onto --require-path {}",
            current_system.display(),
            current_system.display()
        ))
    })?;
    let abs = if target.is_absolute() {
        target
    } else {
        current_system
            .parent()
            .unwrap_or(Path::new("/"))
            .join(target)
    };
    let rel = abs
        .strip_prefix("/nix/")
        .or_else(|_| abs.strip_prefix("/nix"))
        .map_err(|_| {
            Error::msg(format!(
                "missing {}. Build the closure on surmount-2, then dest-nix-hdd-cutover sync-onto --require-path {}",
                abs.display(),
                abs.display()
            ))
        })?;
    let backing = hdd_nix.join(rel);
    if backing.exists() {
        Ok(())
    } else {
        Err(Error::msg(format!(
            "missing {}. Build the closure on surmount-2, then dest-nix-hdd-cutover sync-onto --require-path {}",
            backing.display(),
            abs.display()
        )))
    }
}

pub fn cleanup_tmp_under_hdd(tmp: &Path) -> bool {
    tmp.starts_with(HDD_ROOT) && tmp != Path::new(HDD_ROOT)
}

pub fn cleanup_bind_argv(tmp: &Path) -> Result<Vec<String>, Error> {
    if !cleanup_tmp_under_hdd(tmp) {
        return Err(Error::msg(format!(
            "cleanup bind tmp must be under {HDD_ROOT} and not {HDD_ROOT}: {}",
            tmp.display()
        )));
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
        return Err(Error::msg(format!(
            "cleanup umount tmp must be under {HDD_ROOT}: {}",
            tmp.display()
        )));
    }
    Ok(vec!["umount".into(), tmp.to_string_lossy().into_owned()])
}

pub fn st_dev_of(path: &Path) -> Result<u64, std::io::Error> {
    Ok(fs::metadata(path)?.dev())
}

pub fn st_dev_guard(tmp_nix_dev: u64, tmp_root_dev: u64, live_nix_dev: u64) -> Result<(), Error> {
    if tmp_nix_dev != tmp_root_dev {
        return Err(Error::msg(
            "refuse delete: tmp/nix st_dev must equal tmp root (root sdf2)",
        ));
    }
    if tmp_nix_dev == live_nix_dev {
        return Err(Error::msg(
            "refuse delete: tmp/nix st_dev must differ from live /nix (hdd sde1)",
        ));
    }
    Ok(())
}

pub(crate) fn run_argv(argv: &[String]) -> Result<(), Error> {
    if argv.is_empty() {
        return Err(Error::msg("empty argv"));
    }
    if argv_has_rbind(argv) {
        return Err(Error::msg("refuse --rbind"));
    }
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]);
    let status = cmd
        .status()
        .map_err(|e| Error::msg(format!("{}: {e}", argv[0])))?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::msg(format!(
            "{} exit {}",
            argv[0],
            status.code().unwrap_or(-1)
        )))
    }
}

pub trait ArgvRunner {
    fn run_argv(&mut self, argv: &[String]) -> Result<(), Error>;
}

pub struct RealArgv;

impl ArgvRunner for RealArgv {
    fn run_argv(&mut self, argv: &[String]) -> Result<(), Error> {
        crate::run_argv(argv)
    }
}

pub fn run_sync_onto(
    runner: &mut dyn ArgvRunner,
    src: &Path,
    mount: &Path,
    current_system: &Path,
    activatable: &Path,
    toplevel: &Path,
    require_paths: &[PathBuf],
) -> Result<(), Error> {
    let argv = rsync_onto_argv(mount)?;
    let src_meta = fs::metadata(src);
    let dst_meta = fs::metadata(mount);
    match (src_meta, dst_meta) {
        (Ok(src_meta), Ok(dst_meta))
            if src_meta.dev() == dst_meta.dev() && src_meta.ino() == dst_meta.ino() =>
        {
            eprintln!("sync-onto: skip rsync: source and destination are the same directory");
        }
        _ => {
            runner.run_argv(&argv)?;
        }
    }
    sync_onto_fail_closed(mount, current_system, activatable, toplevel, require_paths)
}

pub fn run(args: Args) -> Result<(), Error> {
    match args.phase {
        Phase::Help => {
            print!("{USAGE}");
            Ok(())
        }
        Phase::Inspect => {
            let layout = live_inspect_layout()?;
            match inspect_target(&layout, &args.by_id, args.expect_label.as_deref())? {
                InspectStatus::Unused => {
                    println!("inspect ok {}", args.by_id);
                    Ok(())
                }
                InspectStatus::Idempotent { uuid } => {
                    println!("{uuid}");
                    Ok(())
                }
            }
        }
        Phase::FormatBlank => {
            let comms =
                builder_comms(Path::new("/proc")).map_err(|e| Error::msg(format!("/proc: {e}")))?;
            preflight_builders(Phase::FormatBlank, &comms)?;
            let layout = live_inspect_layout()?;
            let uuid = format_blank::run_format_blank(&layout, &args.by_id, &args.label)?;
            println!("{uuid}");
            Ok(())
        }
        Phase::SyncOnto => {
            let comms =
                builder_comms(Path::new("/proc")).map_err(|e| Error::msg(format!("/proc: {e}")))?;
            preflight_builders(Phase::SyncOnto, &comms)?;
            run_sync_onto(
                &mut RealArgv,
                Path::new(LIVE_NIX),
                &args.mount,
                Path::new(CURRENT_SYSTEM),
                Path::new(ACTIVATABLE_GCROOT),
                Path::new(TOPLEVEL_GCROOT),
                &args.require_paths,
            )
        }
        Phase::SyncTrees => {
            let comms =
                builder_comms(Path::new("/proc")).map_err(|e| Error::msg(format!("/proc: {e}")))?;
            preflight_builders(Phase::SyncTrees, &comms)?;
            let pool = args
                .pool
                .ok_or_else(|| Error::msg("sync-trees --pool is required"))?;
            run_sync_trees(pool, &args.mount)
        }
        Phase::CutoverDirect => {
            println!("{CUTOVER_DIRECT_LINE}");
            Ok(())
        }
        Phase::CleanupHddNix => {
            let comms =
                builder_comms(Path::new("/proc")).map_err(|e| Error::msg(format!("/proc: {e}")))?;
            preflight_builders(Phase::CleanupHddNix, &comms)?;
            cleanup_hdd_nix::run_cleanup_hdd_nix()
        }
        Phase::CleanupShadowedRoot => {
            let comms =
                builder_comms(Path::new("/proc")).map_err(|e| Error::msg(format!("/proc: {e}")))?;
            preflight_builders(Phase::CleanupShadowedRoot, &comms)?;
            cleanup_shadowed_root::run_cleanup_shadowed_root()
        }
    }
}
