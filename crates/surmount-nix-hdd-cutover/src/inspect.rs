//! Inspect a dedicated `/nix` SSD by `/dev/disk/by-id` name.
//!
//! Tests pass an `InspectLayout` over fixture trees. Live inspect uses
//! `/dev/disk/by-id`, `/sys/block`, `/proc/self/mounts`, dest store
//! `blkid`, and dest store `wipefs`. Tests never probe dest `/dev/sda`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{Error, device_for_mount};

/// Operator-named dest dedicated `/nix` SSD (by-id, not a UUID).
pub const DEST_NIX_SSD_BY_ID: &str = "ata-VK001600GWCNT_PHDV716201A51P6EGN";

/// Fixture or live paths for inspect. `filesystem_type_override` skips
/// live `blkid`/`wipefs` so tests never touch dest `/dev/sda`.
#[derive(Debug, Clone)]
pub struct InspectLayout {
    pub by_id_dir: PathBuf,
    pub sys_block_dir: PathBuf,
    pub mounts: String,
    /// `None` means run live blkid/wipefs. `Some(None)` means no signature.
    /// `Some(Some(type))` means that filesystem TYPE.
    pub filesystem_type_override: Option<Option<String>>,
}

pub fn live_inspect_layout() -> Result<InspectLayout, Error> {
    let mounts = fs::read_to_string("/proc/self/mounts")
        .map_err(|e| Error::msg(format!("/proc/self/mounts: {e}")))?;
    Ok(InspectLayout {
        by_id_dir: PathBuf::from("/dev/disk/by-id"),
        sys_block_dir: PathBuf::from("/sys/block"),
        mounts,
        filesystem_type_override: None,
    })
}

/// Fail closed unless the by-id node exists, has no partitions, has no
/// filesystem signature, is not mounted, and its whole-disk parent is
/// distinct from `/` and `/mnt/hdd`.
pub fn inspect_disk(layout: &InspectLayout, by_id: &str) -> Result<(), Error> {
    if by_id.is_empty() || by_id.contains('/') || by_id.contains('\0') {
        return Err(Error::msg("invalid --by-id"));
    }
    let node = layout.by_id_dir.join(by_id);
    if !node.exists() {
        return Err(Error::msg(format!(
            "by-id node missing: {}",
            node.display()
        )));
    }
    let kname = kname_of_by_id(&node)?;
    let root_parent = mount_whole_disk(layout, "/")?;
    let hdd_parent = mount_whole_disk(layout, "/mnt/hdd")?;
    if kname == root_parent {
        return Err(Error::msg("shared parent with /"));
    }
    if kname == hdd_parent {
        return Err(Error::msg("shared parent with /mnt/hdd"));
    }
    if disk_is_mounted(layout, &kname) {
        return Err(Error::msg("disk is mounted"));
    }
    if has_partitions(layout, by_id, &kname) {
        return Err(Error::msg("disk has partitions"));
    }
    match filesystem_type(layout, &node)? {
        Some(t) => Err(Error::msg(format!("disk has filesystem signature {t}"))),
        None => Ok(()),
    }
}

fn kname_of_by_id(node: &Path) -> Result<String, Error> {
    let target = fs::read_link(node).unwrap_or_else(|_| node.to_path_buf());
    target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .ok_or_else(|| Error::msg(format!("by-id target has no name: {}", node.display())))
}

fn kname_from_src(layout: &InspectLayout, src: &str) -> String {
    let p = Path::new(src);
    if layout.sys_block_dir == Path::new("/sys/block") && p.exists() {
        if let Ok(real) = fs::canonicalize(p)
            && let Some(name) = real.file_name()
        {
            return name.to_string_lossy().into_owned();
        }
    }
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| src.trim().to_string())
}

fn whole_disk_kname(sys_block: &Path, kname: &str) -> String {
    if let Ok(rd) = fs::read_dir(sys_block) {
        for ent in rd.flatten() {
            let disk_s = ent.file_name().to_string_lossy().into_owned();
            if disk_s == kname {
                return kname.to_string();
            }
            if ent.path().join(kname).is_dir() {
                return disk_s;
            }
        }
    }
    strip_partition_suffix(kname)
}

fn strip_partition_suffix(kname: &str) -> String {
    if let Some((head, tail)) = kname.rsplit_once('p')
        && !tail.is_empty()
        && tail.chars().all(|c| c.is_ascii_digit())
        && head.chars().any(|c| c.is_ascii_digit())
    {
        return head.to_string();
    }
    let stripped: String = kname
        .chars()
        .rev()
        .skip_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    if stripped.is_empty() {
        kname.to_string()
    } else {
        stripped
    }
}

fn mount_whole_disk(layout: &InspectLayout, mountpoint: &str) -> Result<String, Error> {
    let src = device_for_mount(&layout.mounts, mountpoint)
        .ok_or_else(|| Error::msg(format!("no mount for {mountpoint} in inspect mounts")))?;
    let kname = kname_from_src(layout, &src);
    Ok(whole_disk_kname(&layout.sys_block_dir, &kname))
}

fn disk_is_mounted(layout: &InspectLayout, kname: &str) -> bool {
    for line in layout.mounts.lines() {
        let mut parts = line.split_whitespace();
        let Some(src) = parts.next() else {
            continue;
        };
        let src_k = kname_from_src(layout, src);
        if whole_disk_kname(&layout.sys_block_dir, &src_k) == kname {
            return true;
        }
    }
    false
}

fn has_partitions(layout: &InspectLayout, by_id: &str, kname: &str) -> bool {
    let prefix = format!("{by_id}-part");
    if let Ok(rd) = fs::read_dir(&layout.by_id_dir) {
        for ent in rd.flatten() {
            if ent.file_name().to_string_lossy().starts_with(&prefix) {
                return true;
            }
        }
    }
    let disk_dir = layout.sys_block_dir.join(kname);
    if let Ok(rd) = fs::read_dir(&disk_dir) {
        for ent in rd.flatten() {
            let s = ent.file_name().to_string_lossy().into_owned();
            if s != kname && s.starts_with(kname) && ent.path().is_dir() {
                return true;
            }
        }
    }
    false
}

fn filesystem_type(layout: &InspectLayout, node: &Path) -> Result<Option<String>, Error> {
    if let Some(over) = &layout.filesystem_type_override {
        return Ok(over.clone());
    }
    live_filesystem_type(node)
}

fn live_filesystem_type(node: &Path) -> Result<Option<String>, Error> {
    let blkid = Command::new("blkid")
        .args(["-o", "export"])
        .arg(node)
        .output()
        .map_err(|e| Error::msg(format!("blkid: {e}")))?;
    let text = String::from_utf8_lossy(&blkid.stdout);
    for line in text.lines() {
        if let Some(t) = line.strip_prefix("TYPE=") {
            let t = t.trim().trim_matches('"');
            if !t.is_empty() {
                return Ok(Some(t.to_string()));
            }
        }
    }
    let wipefs = Command::new("wipefs")
        .args(["-n"])
        .arg(node)
        .output()
        .map_err(|e| Error::msg(format!("wipefs: {e}")))?;
    let w = String::from_utf8_lossy(&wipefs.stdout);
    if w.trim().is_empty() {
        Ok(None)
    } else {
        Ok(Some("wipefs-signature".into()))
    }
}
