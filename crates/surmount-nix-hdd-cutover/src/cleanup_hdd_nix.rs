//! Remove leftover `/mnt/hdd/nix` only after live `/nix` is the dedicated SSD.
//!
//! UUID compare is live (root vs `/mnt/hdd` vs `/nix`), not a hardcoded
//! dest `/mnt/hdd` UUID. Keep the `st_dev` cleanup guard. Fail closed
//! unless `/nix` is already a dedicated direct mount distinct from
//! `/mnt/hdd` (no bind alias of `/mnt/hdd` or `/mnt/hdd/nix`).

use std::fs;
use std::path::Path;

use super::{
    Error, HDD_NIX, HDD_ROOT, LIVE_NIX, device_for_mount, st_dev_guard, st_dev_of, uuid_for_device,
};

/// Inputs for [`cleanup_hdd_nix_guard`].
///
/// Packed so the guard stays under clippy `too_many_arguments`.
#[derive(Clone, Copy, Debug)]
pub struct CleanupHddNixGuard<'a> {
    pub live_nix_uuid: &'a str,
    pub root_uuid: &'a str,
    pub hdd_uuid: &'a str,
    pub hdd_nix_dev: u64,
    pub hdd_dev: u64,
    pub live_nix_dev: u64,
    pub live_nix_source: &'a str,
    pub live_nix_fstype: &'a str,
    pub live_nix_options: &'a str,
    pub mountinfo_root: &'a str,
}

/// Live `/nix` must be the dedicated disk, not `/mnt/hdd` and not dest root.
/// `/mnt/hdd/nix` must share `st_dev` with `/mnt/hdd` and differ from live `/nix`.
/// `live_nix_source` / `live_nix_fstype` / `live_nix_options` come from
/// `/proc/self/mounts`. `mountinfo_root` is field 4 of `/proc/self/mountinfo`
/// for `/nix` (`/` means a whole-filesystem mount).
pub fn cleanup_hdd_nix_guard(g: CleanupHddNixGuard<'_>) -> Result<(), Error> {
    let live = g.live_nix_uuid.trim();
    let root = g.root_uuid.trim();
    let hdd = g.hdd_uuid.trim();
    if live.is_empty() {
        return Err(Error::msg(
            "cleanup-hdd-nix refuses: live /nix UUID missing",
        ));
    }
    refuse_bind_alias(
        g.live_nix_source,
        g.live_nix_fstype,
        g.live_nix_options,
        g.mountinfo_root,
    )?;
    if live == hdd {
        return Err(Error::msg(
            "cleanup-hdd-nix refuses: live /nix source is still /mnt/hdd",
        ));
    }
    if live == root {
        return Err(Error::msg(
            "cleanup-hdd-nix refuses: live /nix source is still dest root",
        ));
    }
    if g.hdd_nix_dev != g.hdd_dev {
        return Err(Error::msg(
            "refuse delete: /mnt/hdd/nix st_dev must equal /mnt/hdd",
        ));
    }
    if g.hdd_nix_dev == g.live_nix_dev {
        return Err(Error::msg(
            "refuse delete: /mnt/hdd/nix st_dev must differ from live /nix",
        ));
    }
    Ok(())
}

/// SOURCE, FSTYPE, OPTIONS for `mountpoint` from `/proc/self/mounts` text.
/// The last matching line wins.
pub fn mounts_fields(mounts: &str, mountpoint: &str) -> Option<(String, String, String)> {
    let mut found = None;
    for line in mounts.lines() {
        let mut parts = line.split_whitespace();
        let Some(src) = parts.next() else {
            continue;
        };
        let Some(dst) = parts.next() else {
            continue;
        };
        let Some(fstype) = parts.next() else {
            continue;
        };
        let Some(opts) = parts.next() else {
            continue;
        };
        if dst == mountpoint {
            found = Some((src.to_string(), fstype.to_string(), opts.to_string()));
        }
    }
    found
}

/// Field 4 (root within the filesystem) for `mountpoint` from mountinfo text.
/// A dedicated direct mount has root `/`. A bind of `/mnt/hdd/nix` has root `/nix`.
pub fn mountinfo_root_for(mountinfo: &str, mountpoint: &str) -> Option<String> {
    let mut found = None;
    for line in mountinfo.lines() {
        let Some((left, _right)) = line.split_once(" - ") else {
            continue;
        };
        let mut parts = left.split_whitespace();
        let Some(_id) = parts.next() else {
            continue;
        };
        let Some(_parent) = parts.next() else {
            continue;
        };
        let Some(_dev) = parts.next() else {
            continue;
        };
        let Some(root) = parts.next() else {
            continue;
        };
        let Some(mp) = parts.next() else {
            continue;
        };
        if mp == mountpoint {
            found = Some(root.to_string());
        }
    }
    found
}

fn is_hdd_bind_source(source: &str) -> bool {
    let s = source.trim().trim_end_matches('/');
    s == HDD_NIX || s == HDD_ROOT || s.starts_with("/mnt/hdd/")
}

fn refuse_bind_alias(
    source: &str,
    fstype: &str,
    options: &str,
    mountinfo_root: &str,
) -> Result<(), Error> {
    let source = source.trim();
    if source.is_empty() {
        return Err(Error::msg(
            "cleanup-hdd-nix refuses: live /nix SOURCE missing",
        ));
    }
    if is_hdd_bind_source(source) {
        return Err(Error::msg(format!(
            "cleanup-hdd-nix refuses: bind alias of /nix from {source}; \
             dedicated /nix partition required"
        )));
    }
    let bindish = fstype.trim() == "none"
        || options
            .split(',')
            .any(|o| matches!(o.trim(), "bind" | "rbind"));
    if bindish {
        return Err(Error::msg(format!(
            "cleanup-hdd-nix refuses: /nix is a bind alias (source={source} \
             fstype={} options={}); dedicated direct mount required",
            fstype.trim(),
            options.trim()
        )));
    }
    let info_root = mountinfo_root.trim();
    if info_root.is_empty() {
        return Err(Error::msg(
            "cleanup-hdd-nix refuses: /nix mountinfo root missing",
        ));
    }
    if info_root != "/" {
        return Err(Error::msg(format!(
            "cleanup-hdd-nix refuses: /nix is not a dedicated direct mount \
             (mountinfo root {info_root}); no bind alias"
        )));
    }
    Ok(())
}

fn uuid_for_mount(mounts: &str, mountpoint: &str) -> Result<String, Error> {
    let dev = device_for_mount(mounts, mountpoint)
        .ok_or_else(|| Error::msg(format!("no device for {mountpoint} in /proc/self/mounts")))?;
    uuid_for_device(Path::new("/dev/disk/by-uuid"), Path::new(&dev))
}

/// Live `cleanup-hdd-nix`. Tests never call this. It deletes `/mnt/hdd/nix`
/// only after the dedicated-direct and `st_dev` guards pass.
pub fn run_cleanup_hdd_nix() -> Result<(), Error> {
    let mounts = fs::read_to_string("/proc/self/mounts")
        .map_err(|e| Error::msg(format!("/proc/self/mounts: {e}")))?;
    let mountinfo = fs::read_to_string("/proc/self/mountinfo")
        .map_err(|e| Error::msg(format!("/proc/self/mountinfo: {e}")))?;
    let (src, fstype, opts) = mounts_fields(&mounts, LIVE_NIX).ok_or_else(|| {
        Error::msg("cleanup-hdd-nix refuses: /nix is not a mount in /proc/self/mounts")
    })?;
    let info_root = mountinfo_root_for(&mountinfo, LIVE_NIX).ok_or_else(|| {
        Error::msg("cleanup-hdd-nix refuses: /nix is not a mount in /proc/self/mountinfo")
    })?;
    let live_nix_uuid = uuid_for_mount(&mounts, LIVE_NIX)?;
    let root_uuid = uuid_for_mount(&mounts, "/")?;
    let hdd_uuid = uuid_for_mount(&mounts, HDD_ROOT)?;
    let hdd_nix = Path::new(HDD_NIX);
    let hdd_nix_dev = st_dev_of(hdd_nix).map_err(|e| Error::msg(format!("stat {HDD_NIX}: {e}")))?;
    let hdd_dev =
        st_dev_of(Path::new(HDD_ROOT)).map_err(|e| Error::msg(format!("stat {HDD_ROOT}: {e}")))?;
    let live_nix_dev =
        st_dev_of(Path::new(LIVE_NIX)).map_err(|e| Error::msg(format!("stat {LIVE_NIX}: {e}")))?;
    cleanup_hdd_nix_guard(CleanupHddNixGuard {
        live_nix_uuid: &live_nix_uuid,
        root_uuid: &root_uuid,
        hdd_uuid: &hdd_uuid,
        hdd_nix_dev,
        hdd_dev,
        live_nix_dev,
        live_nix_source: &src,
        live_nix_fstype: &fstype,
        live_nix_options: &opts,
        mountinfo_root: &info_root,
    })?;
    st_dev_guard(hdd_nix_dev, hdd_dev, live_nix_dev)?;
    fs::remove_dir_all(hdd_nix).map_err(|e| Error::msg(format!("delete {HDD_NIX}: {e}")))?;
    Ok(())
}
