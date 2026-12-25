//! Inspect fail-closed contracts for the dedicated `/nix` SSD.
//!
//! Fixtures only. Never partition, format, or mount dest `/dev/sda`.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_nix_hdd_cutover::{DEST_NIX_SSD_BY_ID, InspectLayout, inspect_disk};

fn scratch() -> PathBuf {
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!(
        "surmount-nix-ssd-inspect-{}-{}",
        std::process::id(),
        n
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

fn write_partition_marker(sys_block: &Path, disk: &str, part: &str, n: &str) {
    let p = sys_block.join(disk).join(part);
    fs::create_dir_all(&p).unwrap();
    fs::write(p.join("partition"), n.as_bytes()).unwrap();
}

/// Candidate `sda`, root on `sdb2`, `/mnt/hdd` on `sdc1`.
fn blank_distinct_layout() -> InspectLayout {
    let root = scratch();
    let by_id_dir = root.join("dev/disk/by-id");
    let sys_block = root.join("sys/block");
    fs::create_dir_all(&by_id_dir).unwrap();
    fs::create_dir_all(root.join("dev")).unwrap();
    fs::write(root.join("dev/sda"), b"").unwrap();
    symlink("../../sda", by_id_dir.join(DEST_NIX_SSD_BY_ID)).unwrap();
    fs::create_dir_all(sys_block.join("sda")).unwrap();
    write_partition_marker(&sys_block, "sdb", "sdb2", "2");
    write_partition_marker(&sys_block, "sdc", "sdc1", "1");
    InspectLayout {
        by_id_dir,
        sys_block_dir: sys_block,
        mounts: "/dev/sdb2 / ext4 rw 0 0\n/dev/sdc1 /mnt/hdd ext4 rw 0 0\n".into(),
        filesystem_type_override: Some(None),
        partitions_override: None,
    }
}

fn assert_inspect_err(layout: &InspectLayout, needle: &str) {
    match inspect_disk(layout, DEST_NIX_SSD_BY_ID) {
        Ok(()) => panic!("inspect must fail closed ({needle})"),
        Err(e) => {
            let msg = e.to_string();
            assert!(msg.contains(needle), "{msg}");
        }
    }
}

#[test]
fn inspect_fails_closed_when_disk_has_partitions() {
    let layout = blank_distinct_layout();
    write_partition_marker(&layout.sys_block_dir, "sda", "sda1", "1");
    let part = layout.by_id_dir.join(format!("{DEST_NIX_SSD_BY_ID}-part1"));
    fs::write(&part, b"").unwrap();
    assert_inspect_err(&layout, "partition");
}

#[test]
fn inspect_fails_closed_when_disk_has_filesystem_signature() {
    let mut layout = blank_distinct_layout();
    layout.filesystem_type_override = Some(Some("ext4".into()));
    assert_inspect_err(&layout, "filesystem");
}

#[test]
fn inspect_fails_closed_when_disk_is_mounted() {
    let mut layout = blank_distinct_layout();
    layout
        .mounts
        .push_str("/dev/sda /mnt/nix-provision ext4 rw 0 0\n");
    assert_inspect_err(&layout, "mounted");
}

#[test]
fn inspect_fails_closed_when_shared_parent_with_root() {
    let root = scratch();
    let by_id_dir = root.join("dev/disk/by-id");
    let sys_block = root.join("sys/block");
    fs::create_dir_all(&by_id_dir).unwrap();
    fs::create_dir_all(root.join("dev")).unwrap();
    fs::write(root.join("dev/sdb"), b"").unwrap();
    symlink("../../sdb", by_id_dir.join(DEST_NIX_SSD_BY_ID)).unwrap();
    fs::create_dir_all(sys_block.join("sdb")).unwrap();
    write_partition_marker(&sys_block, "sdb", "sdb2", "2");
    write_partition_marker(&sys_block, "sdc", "sdc1", "1");
    let layout = InspectLayout {
        by_id_dir,
        sys_block_dir: sys_block,
        mounts: "/dev/sdb2 / ext4 rw 0 0\n/dev/sdc1 /mnt/hdd ext4 rw 0 0\n".into(),
        filesystem_type_override: Some(None),
        partitions_override: None,
    };
    match inspect_disk(&layout, DEST_NIX_SSD_BY_ID) {
        Ok(()) => panic!("inspect must fail closed (shared parent with /)"),
        Err(e) => {
            let msg = e.to_string();
            assert!(msg.contains("shared parent"), "{msg}");
            assert!(msg.contains('/') || msg.contains("root"), "{msg}");
        }
    }
}

#[test]
fn inspect_fails_closed_when_shared_parent_with_mnt_hdd() {
    let root = scratch();
    let by_id_dir = root.join("dev/disk/by-id");
    let sys_block = root.join("sys/block");
    fs::create_dir_all(&by_id_dir).unwrap();
    fs::create_dir_all(root.join("dev")).unwrap();
    fs::write(root.join("dev/sdc"), b"").unwrap();
    symlink("../../sdc", by_id_dir.join(DEST_NIX_SSD_BY_ID)).unwrap();
    fs::create_dir_all(sys_block.join("sdc")).unwrap();
    write_partition_marker(&sys_block, "sdb", "sdb2", "2");
    write_partition_marker(&sys_block, "sdc", "sdc1", "1");
    let layout = InspectLayout {
        by_id_dir,
        sys_block_dir: sys_block,
        mounts: "/dev/sdb2 / ext4 rw 0 0\n/dev/sdc1 /mnt/hdd ext4 rw 0 0\n".into(),
        filesystem_type_override: Some(None),
        partitions_override: None,
    };
    match inspect_disk(&layout, DEST_NIX_SSD_BY_ID) {
        Ok(()) => panic!("inspect must fail closed (shared parent with /mnt/hdd)"),
        Err(e) => {
            let msg = e.to_string();
            assert!(msg.contains("shared parent"), "{msg}");
            assert!(msg.contains("/mnt/hdd"), "{msg}");
        }
    }
}

#[test]
fn inspect_passes_when_blank_distinct_disk() {
    let layout = blank_distinct_layout();
    inspect_disk(&layout, DEST_NIX_SSD_BY_ID)
        .expect("blank distinct dedicated disk must pass inspect");
}
