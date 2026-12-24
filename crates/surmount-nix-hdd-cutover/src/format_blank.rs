//! GPT + ext4 format of a blank dedicated `/nix` SSD after inspect.
//!
//! Tests never call this on dest live `/dev/sda`. Live format refuses
//! unless `inspect_disk` would pass.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::inspect::{InspectLayout, inspect_disk};
use super::{Error, run_argv};

pub const EXT4_LABEL: &str = "surmount-nix";

pub fn sfdisk_script() -> &'static str {
    "label: gpt\nstart=1MiB, type=0FC63DAF-8483-4772-8E79-3D69D8477DE4, name=surmount-nix\n"
}

pub fn format_blank_part_node(by_id_dir: &Path, by_id: &str) -> PathBuf {
    by_id_dir.join(format!("{by_id}-part1"))
}

pub fn mkfs_ext4_argv(part: &Path) -> Vec<String> {
    vec![
        "mkfs.ext4".into(),
        "-F".into(),
        "-L".into(),
        EXT4_LABEL.into(),
        part.to_string_lossy().into_owned(),
    ]
}

/// Inspect, then GPT one partition, ext4 label `surmount-nix`, print UUID.
pub fn run_format_blank(layout: &InspectLayout, by_id: &str) -> Result<String, Error> {
    inspect_disk(layout, by_id)?;
    let node = layout.by_id_dir.join(by_id);
    run_sfdisk(&node)?;
    run_argv(&["udevadm".into(), "settle".into()])?;
    let part = format_blank_part_node(&layout.by_id_dir, by_id);
    if !part.exists() {
        return Err(Error::msg(format!(
            "partition node missing after sfdisk: {}",
            part.display()
        )));
    }
    run_argv(&mkfs_ext4_argv(&part))?;
    let out = Command::new("blkid")
        .args(["-s", "UUID", "-o", "value"])
        .arg(&part)
        .output()
        .map_err(|e| Error::msg(format!("blkid: {e}")))?;
    if !out.status.success() {
        return Err(Error::msg(format!(
            "blkid UUID exit {}",
            out.status.code().unwrap_or(-1)
        )));
    }
    let uuid = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if uuid.is_empty() {
        return Err(Error::msg("blkid printed an empty partition UUID"));
    }
    Ok(uuid)
}

fn run_sfdisk(node: &Path) -> Result<(), Error> {
    let mut child = Command::new("sfdisk")
        .args(["--wipe", "always"])
        .arg(node)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| Error::msg(format!("sfdisk: {e}")))?;
    {
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| Error::msg("sfdisk stdin missing"))?;
        stdin
            .write_all(sfdisk_script().as_bytes())
            .map_err(|e| Error::msg(format!("sfdisk stdin write: {e}")))?;
    }
    let status = child
        .wait()
        .map_err(|e| Error::msg(format!("sfdisk wait: {e}")))?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::msg(format!(
            "sfdisk exit {}",
            status.code().unwrap_or(-1)
        )))
    }
}
