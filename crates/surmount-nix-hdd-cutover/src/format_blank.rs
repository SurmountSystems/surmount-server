//! GPT + ext4 format of a blank dedicated dest SSD after inspect.
//!
//! Tests never call this on dest live `/dev/sda`, `/dev/sdc`, or `/dev/sdd`.
//! Live format refuses unless inspect would pass unused, or skips mkfs when
//! the expected label is already present.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::inspect::{GPT_LINUX_FS_GUID, InspectLayout, InspectStatus, inspect_target};
use super::{Error, run_argv};

pub const EXT4_LABEL: &str = "surmount-nix";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatPlan {
    Format {
        script: String,
        mkfs_argv: Vec<String>,
    },
    SkipMkfs {
        uuid: String,
    },
}

pub fn sfdisk_script() -> &'static str {
    "label: gpt\nstart=1MiB, type=0FC63DAF-8483-4772-8E79-3D69D8477DE4, name=surmount-nix\n"
}

pub fn sfdisk_script_for(label: &str) -> String {
    format!("label: gpt\nstart=1MiB, type={GPT_LINUX_FS_GUID}, name={label}\n")
}

pub fn format_blank_part_node(by_id_dir: &Path, by_id: &str) -> PathBuf {
    by_id_dir.join(format!("{by_id}-part1"))
}

pub fn mkfs_ext4_argv(part: &Path) -> Vec<String> {
    mkfs_ext4_argv_for(part, EXT4_LABEL)
}

pub fn mkfs_ext4_argv_for(part: &Path, label: &str) -> Vec<String> {
    vec![
        "mkfs.ext4".into(),
        "-F".into(),
        "-L".into(),
        label.into(),
        part.to_string_lossy().into_owned(),
    ]
}

/// Unused: GPT Linux filesystem GUID plus mkfs.ext4 -F -L LABEL.
/// Idempotent expected label: skip mkfs, print existing UUID.
pub fn format_blank_plan(
    layout: &InspectLayout,
    by_id: &str,
    label: &str,
) -> Result<FormatPlan, Error> {
    match inspect_target(layout, by_id, Some(label))? {
        InspectStatus::Unused => {
            let part = format_blank_part_node(&layout.by_id_dir, by_id);
            Ok(FormatPlan::Format {
                script: sfdisk_script_for(label),
                mkfs_argv: mkfs_ext4_argv_for(&part, label),
            })
        }
        InspectStatus::Idempotent { uuid } => Ok(FormatPlan::SkipMkfs { uuid }),
    }
}

/// Inspect, then GPT one partition, ext4 label, print UUID. Idempotent
/// expected label skips mkfs.
pub fn run_format_blank(layout: &InspectLayout, by_id: &str, label: &str) -> Result<String, Error> {
    match format_blank_plan(layout, by_id, label)? {
        FormatPlan::SkipMkfs { uuid } => Ok(uuid),
        FormatPlan::Format { script, mkfs_argv } => {
            let node = layout.by_id_dir.join(by_id);
            run_sfdisk(&node, &script)?;
            run_argv(&["udevadm".into(), "settle".into()])?;
            let part = format_blank_part_node(&layout.by_id_dir, by_id);
            if !part.exists() {
                return Err(Error::msg(format!(
                    "partition node missing after sfdisk: {}",
                    part.display()
                )));
            }
            run_argv(&mkfs_argv)?;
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
    }
}

fn run_sfdisk(node: &Path, script: &str) -> Result<(), Error> {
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
            .write_all(script.as_bytes())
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
