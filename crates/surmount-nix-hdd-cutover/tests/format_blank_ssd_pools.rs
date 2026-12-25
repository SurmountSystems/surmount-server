//! format-blank unused GPT linux filesystem GUID plus mkfs.ext4 -F -L LABEL.
//! Idempotent expected label skips mkfs. Fixtures only. Never format dest
//! `/dev/sda`, `/dev/sdc`, or `/dev/sdd`.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_nix_hdd_cutover::{
    DEST_HDD_SSD_BY_ID, DEST_HOME_SSD_BY_ID, DEST_NIX_SSD_BY_ID, DEST_ROOT_SSD_BY_ID,
    DEST_SPARE_SSD_BY_ID, DEST_VAR_SSD_BY_ID, FormatPlan, GPT_LINUX_FS_GUID, HOME_LABEL,
    InspectLayout, PartitionProbe, VAR_LABEL, format_blank_plan, parse_args, sfdisk_script_for,
};

fn scratch() -> PathBuf {
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!(
        "surmount-ssd-pool-format-{}-{}",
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

fn blank_layout(by_id: &str, kname: &str) -> InspectLayout {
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

#[test]
fn format_blank_unused_home_gpt_linux_guid_and_mkfs_label() {
    let layout = blank_layout(DEST_HOME_SSD_BY_ID, "sdc");
    match format_blank_plan(&layout, DEST_HOME_SSD_BY_ID, HOME_LABEL) {
        Ok(FormatPlan::Format { script, mkfs_argv }) => {
            assert!(
                script.contains(GPT_LINUX_FS_GUID),
                "sfdisk script missing Linux filesystem GPT GUID: {script}"
            );
            assert!(
                script.contains(HOME_LABEL),
                "sfdisk script missing name {HOME_LABEL}: {script}"
            );
            assert_eq!(mkfs_argv[0], "mkfs.ext4");
            assert!(mkfs_argv.contains(&"-F".into()));
            assert!(mkfs_argv.contains(&"-L".into()));
            assert!(mkfs_argv.contains(&HOME_LABEL.into()));
        }
        other => panic!("unused home must plan mkfs, got {other:?}"),
    }
}

#[test]
fn format_blank_unused_var_label() {
    let layout = blank_layout(DEST_VAR_SSD_BY_ID, "sdd");
    match format_blank_plan(&layout, DEST_VAR_SSD_BY_ID, VAR_LABEL) {
        Ok(FormatPlan::Format { mkfs_argv, script }) => {
            assert!(script.contains(GPT_LINUX_FS_GUID), "{script}");
            assert!(mkfs_argv.contains(&VAR_LABEL.into()));
        }
        other => panic!("unused var must plan mkfs, got {other:?}"),
    }
}

#[test]
fn format_blank_idempotent_expected_label_skips_mkfs() {
    let uuid = "bbbbbbbb-cccc-dddd-eeee-ffffffffffff";
    let mut layout = blank_layout(DEST_HOME_SSD_BY_ID, "sdc");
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
        label: HOME_LABEL.into(),
        uuid: uuid.into(),
    }]);
    match format_blank_plan(&layout, DEST_HOME_SSD_BY_ID, HOME_LABEL) {
        Ok(FormatPlan::SkipMkfs { uuid: got }) => assert_eq!(got, uuid),
        other => panic!("idempotent expected label must skip mkfs, got {other:?}"),
    }
}

#[test]
fn format_blank_refuses_sdf_sdb_sda_sde() {
    for (by_id, kname) in [
        (DEST_ROOT_SSD_BY_ID, "sdf"),
        (DEST_SPARE_SSD_BY_ID, "sdb"),
        (DEST_NIX_SSD_BY_ID, "sda"),
        (DEST_HDD_SSD_BY_ID, "sde"),
    ] {
        let layout = blank_layout(by_id, kname);
        match format_blank_plan(&layout, by_id, HOME_LABEL) {
            Ok(plan) => panic!("format-blank must refuse {kname}, got {plan:?}"),
            Err(e) => {
                let msg = e.to_string();
                assert!(
                    msg.contains(kname) || msg.contains("refuse") || msg.contains("never format"),
                    "refuse {kname}: {msg}"
                );
            }
        }
    }
}

#[test]
fn parse_format_blank_label_and_home_by_id() {
    let args = parse_args([
        "dest-nix-hdd-cutover",
        "format-blank",
        "--by-id",
        DEST_HOME_SSD_BY_ID,
        "--label",
        HOME_LABEL,
    ])
    .unwrap();
    assert_eq!(args.by_id, DEST_HOME_SSD_BY_ID);
    assert_eq!(args.label, HOME_LABEL);
}

#[test]
fn sfdisk_script_for_home_has_linux_guid() {
    let script = sfdisk_script_for(HOME_LABEL);
    assert!(script.contains(GPT_LINUX_FS_GUID), "{script}");
    assert!(script.contains(HOME_LABEL), "{script}");
    assert!(script.contains("label: gpt"), "{script}");
}
