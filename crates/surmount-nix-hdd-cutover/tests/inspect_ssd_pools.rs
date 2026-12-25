//! Inspect unused vs idempotent expected label vs refuse protected disks.
//!
//! Fixtures only. Never partition, format, or mount dest `/dev/sda`,
//! `/dev/sdc`, or `/dev/sdd`. Never probe dest live `/nix` or `/home`.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_nix_hdd_cutover::{
    DEST_HDD_SSD_BY_ID, DEST_HOME_SSD_BY_ID, DEST_NIX_SSD_BY_ID, DEST_ROOT_SSD_BY_ID,
    DEST_SPARE_SSD_BY_ID, DEST_VAR_SSD_BY_ID, GPT_LINUX_FS_GUID, HOME_LABEL, InspectLayout,
    InspectStatus, PartitionProbe, VAR_LABEL, inspect_disk, inspect_target, parse_args,
};

fn scratch() -> PathBuf {
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!(
        "surmount-ssd-pool-inspect-{}-{}",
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

/// Candidate `sdc` (home), root `sdf2`, `/mnt/hdd` `sde1`, `/nix` `sda1`.
fn blank_home_layout() -> InspectLayout {
    layout_for(DEST_HOME_SSD_BY_ID, "sdc")
}

fn layout_for(by_id: &str, kname: &str) -> InspectLayout {
    let root = scratch();
    let by_id_dir = root.join("dev/disk/by-id");
    let sys_block = root.join("sys/block");
    fs::create_dir_all(&by_id_dir).unwrap();
    fs::create_dir_all(root.join("dev")).unwrap();
    fs::write(root.join(format!("dev/{kname}")), b"").unwrap();
    symlink(format!("../../{kname}"), by_id_dir.join(by_id)).unwrap();
    fs::create_dir_all(sys_block.join(kname)).unwrap();
    write_partition_marker(&sys_block, "sdf", "sdf2", "2");
    write_partition_marker(&sys_block, "sde", "sde1", "1");
    write_partition_marker(&sys_block, "sda", "sda1", "1");
    InspectLayout {
        by_id_dir,
        sys_block_dir: sys_block,
        mounts:
            "/dev/sdf2 / ext4 rw 0 0\n/dev/sde1 /mnt/hdd ext4 rw 0 0\n/dev/sda1 /nix ext4 rw 0 0\n"
                .into(),
        filesystem_type_override: Some(None),
        partitions_override: None,
    }
}

fn idempotent_home_layout(uuid: &str, label: &str) -> InspectLayout {
    let mut layout = blank_home_layout();
    write_partition_marker(&layout.sys_block_dir, "sdc", "sdc1", "1");
    fs::write(
        layout
            .by_id_dir
            .join(format!("{DEST_HOME_SSD_BY_ID}-part1")),
        b"",
    )
    .unwrap();
    layout.filesystem_type_override = Some(Some("ext4".into()));
    layout.partitions_override = Some(vec![PartitionProbe {
        gpt_type: GPT_LINUX_FS_GUID.into(),
        label: label.into(),
        uuid: uuid.into(),
    }]);
    layout
}

#[test]
fn inspect_unused_home_and_var_by_id_pass() {
    inspect_disk(&blank_home_layout(), DEST_HOME_SSD_BY_ID).expect("unused home SSD");
    inspect_disk(&layout_for(DEST_VAR_SSD_BY_ID, "sdd"), DEST_VAR_SSD_BY_ID)
        .expect("unused var SSD");
}

#[test]
fn inspect_idempotent_expected_home_label_prints_uuid() {
    let uuid = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
    let layout = idempotent_home_layout(uuid, HOME_LABEL);
    match inspect_target(&layout, DEST_HOME_SSD_BY_ID, Some(HOME_LABEL)) {
        Ok(InspectStatus::Idempotent { uuid: got }) => assert_eq!(got, uuid),
        other => panic!("expected idempotent uuid, got {other:?}"),
    }
}

#[test]
fn inspect_refuses_wrong_label_with_partitions() {
    let layout = idempotent_home_layout("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee", "surmount-nix");
    match inspect_target(&layout, DEST_HOME_SSD_BY_ID, Some(HOME_LABEL)) {
        Ok(status) => panic!("wrong label must refuse, got {status:?}"),
        Err(e) => {
            let msg = e.to_string();
            assert!(msg.contains("label"), "{msg}");
        }
    }
}

#[test]
fn inspect_refuses_sdf_sdb_sda_sde() {
    for (by_id, kname, needle) in [
        (DEST_ROOT_SSD_BY_ID, "sdf", "sdf"),
        (DEST_SPARE_SSD_BY_ID, "sdb", "sdb"),
        (DEST_NIX_SSD_BY_ID, "sda", "sda"),
        (DEST_HDD_SSD_BY_ID, "sde", "sde"),
    ] {
        let layout = layout_for(by_id, kname);
        match inspect_target(&layout, by_id, Some(HOME_LABEL)) {
            Ok(status) => panic!("inspect must refuse {kname}, got {status:?}"),
            Err(e) => {
                let msg = e.to_string();
                assert!(
                    msg.contains(needle) || msg.contains("refuse") || msg.contains("never format"),
                    "refuse {kname}: {msg}"
                );
            }
        }
    }
}

#[test]
fn inspect_refuses_shared_parent_mounted() {
    let mut layout = blank_home_layout();
    layout
        .mounts
        .push_str("/dev/sdc /mnt/home-provision ext4 rw 0 0\n");
    match inspect_target(&layout, DEST_HOME_SSD_BY_ID, Some(HOME_LABEL)) {
        Ok(status) => panic!("mounted disk must refuse, got {status:?}"),
        Err(e) => assert!(e.to_string().contains("mounted"), "{}", e),
    }

    let root = scratch();
    let by_id_dir = root.join("dev/disk/by-id");
    let sys_block = root.join("sys/block");
    fs::create_dir_all(&by_id_dir).unwrap();
    fs::create_dir_all(root.join("dev")).unwrap();
    fs::write(root.join("dev/sda"), b"").unwrap();
    symlink("../../sda", by_id_dir.join(DEST_HOME_SSD_BY_ID)).unwrap();
    fs::create_dir_all(sys_block.join("sda")).unwrap();
    write_partition_marker(&sys_block, "sdf", "sdf2", "2");
    write_partition_marker(&sys_block, "sde", "sde1", "1");
    write_partition_marker(&sys_block, "sda", "sda1", "1");
    let layout = InspectLayout {
        by_id_dir,
        sys_block_dir: sys_block,
        mounts:
            "/dev/sdf2 / ext4 rw 0 0\n/dev/sde1 /mnt/hdd ext4 rw 0 0\n/dev/sda1 /nix ext4 rw 0 0\n"
                .into(),
        filesystem_type_override: Some(None),
        partitions_override: None,
    };
    match inspect_target(&layout, DEST_HOME_SSD_BY_ID, Some(HOME_LABEL)) {
        Ok(status) => panic!("shared parent with /nix must refuse, got {status:?}"),
        Err(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains("shared parent") || msg.contains("sda") || msg.contains("refuse"),
                "{msg}"
            );
        }
    }
}

#[test]
fn parse_inspect_expect_label_and_home_by_id() {
    let args = parse_args([
        "dest-nix-hdd-cutover",
        "inspect",
        "--by-id",
        DEST_HOME_SSD_BY_ID,
        "--expect-label",
        HOME_LABEL,
    ])
    .unwrap();
    assert_eq!(args.by_id, DEST_HOME_SSD_BY_ID);
    assert_eq!(args.expect_label.as_deref(), Some(HOME_LABEL));
    let var = parse_args([
        "dest-nix-hdd-cutover",
        "inspect",
        "--by-id",
        DEST_VAR_SSD_BY_ID,
        "--expect-label",
        VAR_LABEL,
    ])
    .unwrap();
    assert_eq!(var.by_id, DEST_VAR_SSD_BY_ID);
    assert_eq!(var.expect_label.as_deref(), Some(VAR_LABEL));
}
