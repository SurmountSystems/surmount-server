//! Dest production-disk reservation (spec 5.3).
//!
//! Fixed 300 GiB image at `/srv/surmount-production.img`, format only on
//! first initialization, mount at `/srv/surmount-production`, preallocate
//! the whole image, ext4 project quotas for builder data, stop admitting
//! new builds below 15% free, refuse deploy when `/nix` has less than
//! 100 GiB free, retain GC roots for active and previous slots, never put
//! Cargo targets on `/dev/shm`. Numeric values are checked against dest
//! capacity at preflight.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Design image size (spec 5.3). Preflight checks dest capacity.
pub const PRODUCTION_IMAGE_SIZE_GIB: u64 = 300;

/// Refuse a deployment when `/nix` free space is below this (spec 5.3).
pub const NIX_MIN_FREE_GIB: u64 = 100;

/// Stop admitting new builds at or below this free-space percent.
pub const ADMISSION_MIN_FREE_PERCENT: u8 = 15;

/// Default image path.
pub const DEFAULT_IMAGE_PATH: &str = "/srv/surmount-production.img";

/// Default mount path for PostgreSQL, mail, and Git data.
pub const DEFAULT_MOUNT_PATH: &str = "/srv/surmount-production";

/// GC roots for active and previous slots.
pub const SLOT_GC_ROOTS: &str = "/nix/var/nix/gcroots/surmount-slots";

/// Marker written next to the image after first mkfs. Format never repeats.
pub const FORMATTED_MARKER: &str = "surmount-production.formatted";

const GIB: u64 = 1024 * 1024 * 1024;

/// Fail-loud production-disk error. Never includes secret bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionDiskError {
    pub message: String,
    pub exit_code: i32,
}

impl ProductionDiskError {
    pub fn fail(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            exit_code: 1,
        }
    }
}

impl fmt::Display for ProductionDiskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ProductionDiskError {}

impl From<io::Error> for ProductionDiskError {
    fn from(e: io::Error) -> Self {
        Self::fail(e.to_string())
    }
}

/// Operator / Nix-unit configuration. Tests inject scaled sizes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionDiskConfig {
    pub image_path: PathBuf,
    pub mount_path: PathBuf,
    pub size_bytes: u64,
    pub nix_path: PathBuf,
    pub slot_gc_roots: PathBuf,
    pub cargo_target_dir: Option<PathBuf>,
    pub min_nix_free_bytes: u64,
    pub min_free_percent: u8,
    pub enable_project_quota: bool,
    pub dry_run: bool,
}

impl ProductionDiskConfig {
    pub fn production_defaults() -> Self {
        Self {
            image_path: PathBuf::from(DEFAULT_IMAGE_PATH),
            mount_path: PathBuf::from(DEFAULT_MOUNT_PATH),
            size_bytes: PRODUCTION_IMAGE_SIZE_GIB * GIB,
            nix_path: PathBuf::from("/nix"),
            slot_gc_roots: PathBuf::from(SLOT_GC_ROOTS),
            cargo_target_dir: std::env::var_os("CARGO_TARGET_DIR").map(PathBuf::from),
            min_nix_free_bytes: NIX_MIN_FREE_GIB * GIB,
            min_free_percent: ADMISSION_MIN_FREE_PERCENT,
            enable_project_quota: true,
            dry_run: false,
        }
    }
}

/// Filesystem free-space sample used by admission control.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsFree {
    pub path: PathBuf,
    pub free_percent: u8,
}

/// Production pressure on dest. When surmount-2 is the active writer,
/// new builder admission pauses until pressure subsides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionPressure {
    pub surmount_2_is_active_writer: bool,
    pub filesystems: Vec<FsFree>,
}

/// Host I/O for provision / preflight. Tests inject a fake.
pub trait ProductionDiskIo {
    fn exists(&self, path: &Path) -> bool;
    fn create_dir_all(&self, path: &Path) -> Result<(), ProductionDiskError>;
    fn preallocate(&self, path: &Path, size: u64) -> Result<u64, ProductionDiskError>;
    fn allocated_bytes(&self, path: &Path) -> Result<u64, ProductionDiskError>;
    fn is_formatted(&self, path: &Path) -> bool;
    fn format_ext4_project_quota(&self, path: &Path) -> Result<(), ProductionDiskError>;
    fn mount_loop(&self, image: &Path, mount: &Path) -> Result<(), ProductionDiskError>;
    fn nix_free_bytes(&self, nix: &Path) -> Result<u64, ProductionDiskError>;
    fn backing_free_bytes(&self, path: &Path) -> Result<u64, ProductionDiskError>;
    fn fs_free_percent(&self, path: &Path) -> Result<u8, ProductionDiskError>;
}

/// Dispatch `surmount-deploy-host production-disk ...`.
pub fn maybe_dispatch(args: &[String]) -> Option<Result<(), ProductionDiskError>> {
    let rest = skip_argv0(args);
    match rest.first().map(String::as_str) {
        Some("production-disk") => Some(run_production_disk(&rest[1..])),
        _ => None,
    }
}

fn skip_argv0(args: &[String]) -> &[String] {
    match args.first() {
        Some(a) if Path::new(a).file_name().and_then(|n| n.to_str()) == Some("production-disk") => {
            args
        }
        Some(_) => &args[1..],
        None => args,
    }
}

fn run_production_disk(args: &[String]) -> Result<(), ProductionDiskError> {
    let mut cmd = "provision";
    let mut config = ProductionDiskConfig::production_defaults();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "provision" | "preflight" | "admit" => cmd = args[i].as_str(),
            "--image" => {
                i += 1;
                config.image_path = PathBuf::from(args.get(i).ok_or_else(|| {
                    ProductionDiskError::fail("production-disk --image needs a path")
                })?);
            }
            "--mount" => {
                i += 1;
                config.mount_path = PathBuf::from(args.get(i).ok_or_else(|| {
                    ProductionDiskError::fail("production-disk --mount needs a path")
                })?);
            }
            "--size-gib" => {
                i += 1;
                let n: u64 = args
                    .get(i)
                    .ok_or_else(|| {
                        ProductionDiskError::fail("production-disk --size-gib needs a number")
                    })?
                    .parse()
                    .map_err(|_| ProductionDiskError::fail("production-disk --size-gib invalid"))?;
                config.size_bytes = n.saturating_mul(GIB);
            }
            "--dry-run" => config.dry_run = true,
            "-h" | "--help" => {
                return Err(ProductionDiskError::fail(
                    "Usage: surmount-deploy-host production-disk provision|preflight|admit [--image PATH] [--mount PATH] [--size-gib N] [--dry-run]",
                ));
            }
            other => {
                return Err(ProductionDiskError::fail(format!(
                    "production-disk: unknown argument {other}"
                )));
            }
        }
        i += 1;
    }
    let io = UnixProductionDiskIo;
    match cmd {
        "preflight" => {
            production_preflight(&config, &io)?;
            Ok(())
        }
        "admit" => {
            if !admit_new_build(
                &config,
                &io,
                &ProductionPressure {
                    surmount_2_is_active_writer: false,
                    filesystems: Vec::new(),
                },
            )? {
                return Err(ProductionDiskError::fail(
                    "refuse: dest is not admitting new builds",
                ));
            }
            Ok(())
        }
        _ => provision_production_disk(&config, &io),
    }
}

/// Unix I/O used by the Nix-managed provisioning unit.
pub struct UnixProductionDiskIo;

impl ProductionDiskIo for UnixProductionDiskIo {
    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn create_dir_all(&self, path: &Path) -> Result<(), ProductionDiskError> {
        fs::create_dir_all(path)?;
        Ok(())
    }

    fn preallocate(&self, path: &Path, size: u64) -> Result<u64, ProductionDiskError> {
        preallocate_file(path, size)
    }

    fn allocated_bytes(&self, path: &Path) -> Result<u64, ProductionDiskError> {
        allocated_bytes(path)
    }

    fn is_formatted(&self, path: &Path) -> bool {
        formatted_marker(path).is_file()
    }

    fn format_ext4_project_quota(&self, path: &Path) -> Result<(), ProductionDiskError> {
        let status = Command::new("mkfs.ext4")
            .args(["-F", "-O", "project,quota"])
            .arg(path)
            .status()?;
        if !status.success() {
            return Err(ProductionDiskError::fail(format!(
                "mkfs.ext4 -O project,quota failed: {status}"
            )));
        }
        write_formatted_marker(path)?;
        Ok(())
    }

    fn mount_loop(&self, image: &Path, mount: &Path) -> Result<(), ProductionDiskError> {
        fs::create_dir_all(mount)?;
        let status = Command::new("mount")
            .args(["-o", "loop,prjquota"])
            .arg(image)
            .arg(mount)
            .status()?;
        if !status.success() {
            return Err(ProductionDiskError::fail(format!(
                "mount -o loop,prjquota failed: {status}"
            )));
        }
        Ok(())
    }

    fn nix_free_bytes(&self, nix: &Path) -> Result<u64, ProductionDiskError> {
        statvfs_bavail(nix)
    }

    fn backing_free_bytes(&self, path: &Path) -> Result<u64, ProductionDiskError> {
        let dir = path.parent().unwrap_or(path);
        statvfs_bavail(dir)
    }

    fn fs_free_percent(&self, path: &Path) -> Result<u8, ProductionDiskError> {
        statvfs_free_percent(path)
    }
}

fn formatted_marker(image: &Path) -> PathBuf {
    match image.parent() {
        Some(dir) => dir.join(FORMATTED_MARKER),
        None => PathBuf::from(FORMATTED_MARKER),
    }
}

fn write_formatted_marker(image: &Path) -> Result<(), ProductionDiskError> {
    let marker = formatted_marker(image);
    if let Some(dir) = marker.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(marker, b"formatted\n")?;
    Ok(())
}

/// Preallocate `size` bytes so builder writes cannot steal the reservation.
pub fn preallocate_file(path: &Path, size: u64) -> Result<u64, ProductionDiskError> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)?;
    drop(file);
    let status = Command::new("fallocate")
        .arg("--length")
        .arg(size.to_string())
        .arg(path)
        .status();
    match status {
        Ok(st) if st.success() => allocated_bytes(path),
        Ok(st) => {
            preallocate_by_writing(path, size)?;
            let _ = st;
            allocated_bytes(path)
        }
        Err(_) => {
            preallocate_by_writing(path, size)?;
            allocated_bytes(path)
        }
    }
}

fn preallocate_by_writing(path: &Path, size: u64) -> Result<(), ProductionDiskError> {
    let mut file = File::create(path)?;
    const CHUNK: usize = 1024 * 1024;
    let zeros = vec![0u8; CHUNK];
    let mut left = size;
    while left > 0 {
        let n = usize::try_from(left.min(CHUNK as u64)).unwrap_or(CHUNK);
        file.write_all(&zeros[..n])?;
        left -= n as u64;
    }
    file.sync_all()?;
    Ok(())
}

pub fn allocated_bytes(path: &Path) -> Result<u64, ProductionDiskError> {
    let meta = fs::metadata(path)?;
    Ok(meta.blocks().saturating_mul(512))
}

fn statvfs_bavail(path: &Path) -> Result<u64, ProductionDiskError> {
    let s = fs::metadata(path).or_else(|_| {
        path.parent()
            .map(fs::metadata)
            .ok_or_else(|| io::Error::other("no parent for free-space sample"))?
    })?;
    // metadata.len is not free space. Prefer `stat -f` via statvfs syscall
    // without a new crate: read /proc/self/mountinfo is racy. Use df.
    df_avail_bytes(path).or_else(|_| {
        let _ = s;
        Err(ProductionDiskError::fail(format!(
            "could not sample free space for {}",
            path.display()
        )))
    })
}

fn df_avail_bytes(path: &Path) -> Result<u64, ProductionDiskError> {
    let out = Command::new("df")
        .args(["-B1", "--output=avail"])
        .arg(path)
        .output()?;
    if !out.status.success() {
        return Err(ProductionDiskError::fail(format!(
            "df failed for {}",
            path.display()
        )));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let n = text
        .lines()
        .nth(1)
        .or_else(|| text.lines().next())
        .unwrap_or("")
        .trim()
        .parse::<u64>()
        .map_err(|_| ProductionDiskError::fail("df avail did not parse"))?;
    Ok(n)
}

fn statvfs_free_percent(path: &Path) -> Result<u8, ProductionDiskError> {
    let out = Command::new("df")
        .args(["-B1", "--output=size,avail"])
        .arg(path)
        .output()?;
    if !out.status.success() {
        return Err(ProductionDiskError::fail(format!(
            "df failed for {}",
            path.display()
        )));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().nth(1).unwrap_or("").trim();
    let mut parts = line.split_whitespace();
    let size: u64 = parts.next().unwrap_or("0").parse().unwrap_or(0);
    let avail: u64 = parts.next().unwrap_or("0").parse().unwrap_or(0);
    if size == 0 {
        return Ok(0);
    }
    Ok(((avail.saturating_mul(100)) / size) as u8)
}

/// Cargo targets on `/dev/shm` are forbidden (spec 5.3 / dest policy).
pub fn cargo_target_is_forbidden(path: &Path) -> bool {
    path.starts_with("/dev/shm")
        || path
            .components()
            .any(|c| c.as_os_str() == "shm" && path.starts_with("/dev"))
}

/// True when `/nix` free space meets the 100 GiB floor (or injected floor).
pub fn nix_free_meets_floor(free_bytes: u64, min_bytes: u64) -> bool {
    free_bytes >= min_bytes
}

/// True when a filesystem is still admitting new builds.
pub fn fs_admits_builds(free_percent: u8, min_percent: u8) -> bool {
    free_percent > min_percent
}

/// Pause new builder admission when dest is the active writer or any
/// affected filesystem is at or below 15% free.
pub fn should_pause_builder_admission(pressure: &ProductionPressure, min_percent: u8) -> bool {
    if pressure.surmount_2_is_active_writer {
        return true;
    }
    pressure
        .filesystems
        .iter()
        .any(|fs| fs.free_percent <= min_percent)
}

/// Slot GC roots for active and previous colors. Deploy must retain both.
pub fn slot_gc_root_paths(roots: &Path, service: &str) -> [PathBuf; 2] {
    [
        roots.join(service).join("blue"),
        roots.join(service).join("green"),
    ]
}

pub fn retain_slot_gc_roots(
    io: &dyn ProductionDiskIo,
    roots: &Path,
    service: &str,
) -> Result<[PathBuf; 2], ProductionDiskError> {
    let paths = slot_gc_root_paths(roots, service);
    for p in &paths {
        io.create_dir_all(p)?;
    }
    Ok(paths)
}

pub fn refuse_delete_slot_gc_root(path: &Path) -> Result<(), ProductionDiskError> {
    Err(ProductionDiskError::fail(format!(
        "refuse: retain GC roots for active and previous slots ({})",
        path.display()
    )))
}

/// Check dest capacity against the 300 GiB / 100 GiB design values.
pub fn production_preflight(
    config: &ProductionDiskConfig,
    io: &dyn ProductionDiskIo,
) -> Result<(), ProductionDiskError> {
    if let Some(target) = config.cargo_target_dir.as_deref()
        && cargo_target_is_forbidden(target)
    {
        return Err(ProductionDiskError::fail(
            "refuse: Cargo target directory must not be /dev/shm",
        ));
    }
    let nix_free = io.nix_free_bytes(&config.nix_path)?;
    if !nix_free_meets_floor(nix_free, config.min_nix_free_bytes) {
        return Err(ProductionDiskError::fail(format!(
            "refuse deployment: /nix has {nix_free} bytes free; need at least {} bytes",
            config.min_nix_free_bytes
        )));
    }
    let backing = io.backing_free_bytes(&config.image_path)?;
    if backing < config.size_bytes && !io.exists(&config.image_path) {
        return Err(ProductionDiskError::fail(format!(
            "refuse: dest backing store has {backing} bytes free; 300 GiB production image does not fit. Check design values against dest capacity."
        )));
    }
    Ok(())
}

/// Admit a new builder job only when every sampled filesystem is above
/// the free-space floor and dest is not the active writer.
pub fn admit_new_build(
    config: &ProductionDiskConfig,
    io: &dyn ProductionDiskIo,
    pressure: &ProductionPressure,
) -> Result<bool, ProductionDiskError> {
    if should_pause_builder_admission(pressure, config.min_free_percent) {
        return Ok(false);
    }
    let mut samples = pressure.filesystems.clone();
    if samples.is_empty() {
        for path in [&config.mount_path, &config.nix_path] {
            if io.exists(path) {
                samples.push(FsFree {
                    path: path.clone(),
                    free_percent: io.fs_free_percent(path)?,
                });
            }
        }
    }
    Ok(samples
        .iter()
        .all(|fs| fs_admits_builds(fs.free_percent, config.min_free_percent)))
}

/// Create, preallocate, format-once, and (unless dry-run) mount the image.
pub fn provision_production_disk(
    config: &ProductionDiskConfig,
    io: &dyn ProductionDiskIo,
) -> Result<(), ProductionDiskError> {
    production_preflight(config, io)?;
    if config.dry_run {
        println!(
            "production-disk: dry-run image={} size_bytes={} mount={}",
            config.image_path.display(),
            config.size_bytes,
            config.mount_path.display()
        );
        return Ok(());
    }
    if let Some(dir) = config.image_path.parent() {
        io.create_dir_all(dir)?;
    }
    let allocated = io.preallocate(&config.image_path, config.size_bytes)?;
    if allocated < config.size_bytes {
        return Err(ProductionDiskError::fail(format!(
            "preallocate left {allocated} bytes allocated; wanted {}",
            config.size_bytes
        )));
    }
    if !io.is_formatted(&config.image_path) && config.enable_project_quota {
        io.format_ext4_project_quota(&config.image_path)?;
    }
    io.create_dir_all(&config.mount_path)?;
    io.mount_loop(&config.image_path, &config.mount_path)?;
    ensure_production_data_dirs(config, io)?;
    Ok(())
}

/// Create PostgreSQL, mail, and Git directories on the production mount.
pub fn ensure_production_data_dirs(
    config: &ProductionDiskConfig,
    io: &dyn ProductionDiskIo,
) -> Result<(), ProductionDiskError> {
    for dir in production_data_dirs(&config.mount_path) {
        io.create_dir_all(&dir)?;
    }
    Ok(())
}

/// Format is skipped when the first-init marker already exists.
pub fn format_needed(io: &dyn ProductionDiskIo, image: &Path) -> bool {
    !io.is_formatted(image)
}

/// PostgreSQL, mail, and Git data live on the production mount (spec 5.3).
pub fn production_data_dirs(mount: &Path) -> [PathBuf; 3] {
    [
        mount.join("postgresql"),
        mount.join("mail"),
        mount.join("git"),
    ]
}

/// In-memory I/O for dest tests. Never talks to a live disk.
#[derive(Debug)]
pub struct FakeProductionDiskIo {
    pub files: RefCell<BTreeSet<PathBuf>>,
    pub dirs: RefCell<BTreeSet<PathBuf>>,
    pub allocated: RefCell<BTreeMap<PathBuf, u64>>,
    pub formatted: RefCell<BTreeSet<PathBuf>>,
    pub format_calls: Cell<u32>,
    pub mount_calls: Cell<u32>,
    pub preallocate_calls: Cell<u32>,
    pub nix_free: Cell<u64>,
    pub backing_free: Cell<u64>,
    pub free_percent: Cell<u8>,
}

impl Default for FakeProductionDiskIo {
    fn default() -> Self {
        Self {
            files: RefCell::new(BTreeSet::new()),
            dirs: RefCell::new(BTreeSet::new()),
            allocated: RefCell::new(BTreeMap::new()),
            formatted: RefCell::new(BTreeSet::new()),
            format_calls: Cell::new(0),
            mount_calls: Cell::new(0),
            preallocate_calls: Cell::new(0),
            nix_free: Cell::new(NIX_MIN_FREE_GIB.saturating_mul(GIB).saturating_mul(2)),
            backing_free: Cell::new(
                PRODUCTION_IMAGE_SIZE_GIB
                    .saturating_mul(GIB)
                    .saturating_mul(2),
            ),
            free_percent: Cell::new(50),
        }
    }
}

impl ProductionDiskIo for FakeProductionDiskIo {
    fn exists(&self, path: &Path) -> bool {
        self.files.borrow().contains(path)
            || self.dirs.borrow().contains(path)
            || self.allocated.borrow().contains_key(path)
            || self.formatted.borrow().contains(path)
    }

    fn create_dir_all(&self, path: &Path) -> Result<(), ProductionDiskError> {
        let mut dirs = self.dirs.borrow_mut();
        dirs.insert(path.to_path_buf());
        let mut cur = path.to_path_buf();
        while let Some(parent) = cur.parent() {
            if parent.as_os_str().is_empty() {
                break;
            }
            dirs.insert(parent.to_path_buf());
            cur = parent.to_path_buf();
        }
        Ok(())
    }

    fn preallocate(&self, path: &Path, size: u64) -> Result<u64, ProductionDiskError> {
        self.preallocate_calls
            .set(self.preallocate_calls.get().saturating_add(1));
        self.files.borrow_mut().insert(path.to_path_buf());
        self.allocated.borrow_mut().insert(path.to_path_buf(), size);
        Ok(size)
    }

    fn allocated_bytes(&self, path: &Path) -> Result<u64, ProductionDiskError> {
        self.allocated
            .borrow()
            .get(path)
            .copied()
            .ok_or_else(|| ProductionDiskError::fail("fake allocated_bytes: missing path"))
    }

    fn is_formatted(&self, path: &Path) -> bool {
        self.formatted.borrow().contains(path)
    }

    fn format_ext4_project_quota(&self, path: &Path) -> Result<(), ProductionDiskError> {
        self.format_calls
            .set(self.format_calls.get().saturating_add(1));
        self.formatted.borrow_mut().insert(path.to_path_buf());
        self.files.borrow_mut().insert(path.to_path_buf());
        Ok(())
    }

    fn mount_loop(&self, _image: &Path, mount: &Path) -> Result<(), ProductionDiskError> {
        self.mount_calls
            .set(self.mount_calls.get().saturating_add(1));
        self.create_dir_all(mount)
    }

    fn nix_free_bytes(&self, _nix: &Path) -> Result<u64, ProductionDiskError> {
        Ok(self.nix_free.get())
    }

    fn backing_free_bytes(&self, _path: &Path) -> Result<u64, ProductionDiskError> {
        Ok(self.backing_free.get())
    }

    fn fs_free_percent(&self, _path: &Path) -> Result<u8, ProductionDiskError> {
        Ok(self.free_percent.get())
    }
}
