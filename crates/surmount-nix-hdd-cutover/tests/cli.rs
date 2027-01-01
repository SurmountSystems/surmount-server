//! CLI, inspect defaults, rsync-onto, st_dev guard, and cleanup contracts.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_nix_hdd_cutover::{
    CUTOVER_DIRECT_LINE, CleanupHddNixGuard, DEST_NIX_SSD_BY_ID, Phase, argv_has_rbind,
    builder_comms, cleanup_bind_argv, cleanup_hdd_nix_guard, cleanup_tmp_under_hdd,
    current_system_copied, db_sqlite_path, device_for_mount, is_refused_builder_comm,
    mountinfo_root_for, mounts_fields, parse_args, preflight_builders, rsync_onto_argv,
    st_dev_guard, st_dev_of, sync_mount_allowed, uuid_for_device,
};

/// Fixture UUID for by-uuid tests. Not dest live `/mnt/hdd`.
const FIXTURE_UUID: &str = "11111111-2222-3333-4444-555555555555";

fn bin() -> PathBuf {
    if let Some(p) = std::env::var_os("CARGO_BIN_EXE_dest-nix-hdd-cutover") {
        return PathBuf::from(p);
    }
    if let Ok(mut exe) = std::env::current_exe() {
        let in_deps = exe
            .parent()
            .and_then(|p| p.file_name())
            .is_some_and(|n| n == "deps");
        if in_deps {
            exe.pop();
            exe.pop();
            exe.push("dest-nix-hdd-cutover");
            if exe.is_file() {
                return exe;
            }
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/dest-nix-hdd-cutover")
}

fn scratch() -> PathBuf {
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!(
        "surmount-nix-hdd-cutover-{}-{}",
        std::process::id(),
        n
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn cli_parse_inspect_format_sync_cutover_cleanup() {
    let inspect = parse_args(["dest-nix-hdd-cutover", "inspect"]).unwrap();
    assert_eq!(inspect.phase, Phase::Inspect);
    assert_eq!(inspect.by_id, DEST_NIX_SSD_BY_ID);
    assert_eq!(
        parse_args([
            "dest-nix-hdd-cutover",
            "inspect",
            "--by-id",
            DEST_NIX_SSD_BY_ID
        ])
        .unwrap()
        .phase,
        Phase::Inspect
    );
    assert_eq!(
        parse_args(["dest-nix-hdd-cutover", "format-blank"])
            .unwrap()
            .phase,
        Phase::FormatBlank
    );
    let sync = parse_args(["dest-nix-hdd-cutover", "sync-onto"]).unwrap();
    assert_eq!(sync.phase, Phase::SyncOnto);
    assert_eq!(sync.mount, PathBuf::from("/mnt/nix-provision"));
    assert_eq!(
        parse_args(["dest-nix-hdd-cutover", "cutover-direct"])
            .unwrap()
            .phase,
        Phase::CutoverDirect
    );
    assert_eq!(
        parse_args(["dest-nix-hdd-cutover", "cleanup-hdd-nix"])
            .unwrap()
            .phase,
        Phase::CleanupHddNix
    );
    assert_eq!(
        parse_args(["dest-nix-hdd-cutover", "--help"])
            .unwrap()
            .phase,
        Phase::Help
    );
    assert!(parse_args(["dest-nix-hdd-cutover", "nope"]).is_err());
    assert!(parse_args(["dest-nix-hdd-cutover"]).is_err());
    assert!(parse_args(["dest-nix-hdd-cutover", "pre-sync"]).is_err());
    assert!(parse_args(["dest-nix-hdd-cutover", "cutover"]).is_err());
    assert!(parse_args(["dest-nix-hdd-cutover", "cleanup"]).is_err());
}

#[test]
fn help_exits_0_and_names_subcommands() {
    let out = Command::new(bin()).arg("--help").output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("inspect"), "{text}");
    assert!(text.contains("format-blank"), "{text}");
    assert!(text.contains("sync-onto"), "{text}");
    assert!(text.contains("cutover-direct"), "{text}");
    assert!(text.contains("cleanup-hdd-nix"), "{text}");
    assert!(text.contains("Hunter writes UUID"), "{text}");
}

#[test]
fn cutover_direct_prints_operator_next_step() {
    let out = Command::new(bin()).arg("cutover-direct").output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains(CUTOVER_DIRECT_LINE), "{text}");
    assert!(!text.contains("/mnt/hdd"), "{text}");
}

#[test]
fn preflight_builders_and_proc_refuse() {
    assert!(!is_refused_builder_comm("nix-daemon"));
    assert!(is_refused_builder_comm("nix"));
    assert!(is_refused_builder_comm("rustc"));
    assert!(is_refused_builder_comm("cargo"));
    assert!(is_refused_builder_comm("nix-build"));

    let root = scratch();
    fs::create_dir_all(root.join("1")).unwrap();
    fs::write(root.join("1/comm"), "nix-daemon\n").unwrap();
    fs::create_dir_all(root.join("2")).unwrap();
    fs::write(root.join("2/comm"), "rustc\n").unwrap();
    fs::create_dir_all(root.join("3")).unwrap();
    fs::write(root.join("3/comm"), "cargo\n").unwrap();
    fs::create_dir_all(root.join("4")).unwrap();
    fs::write(root.join("4/comm"), "nix\n").unwrap();
    let comms = builder_comms(&root).unwrap();
    assert!(comms.contains(&"rustc".into()), "{comms:?}");
    assert!(comms.contains(&"cargo".into()), "{comms:?}");
    assert!(comms.contains(&"nix".into()), "{comms:?}");
    assert!(!comms.iter().any(|c| c == "nix-daemon"), "{comms:?}");

    preflight_builders(Phase::Inspect, &comms).unwrap();
    preflight_builders(Phase::SyncOnto, &comms).unwrap();
    preflight_builders(Phase::CutoverDirect, &comms).unwrap();
    assert!(preflight_builders(Phase::FormatBlank, &comms).is_err());
    assert!(preflight_builders(Phase::CleanupHddNix, &comms).is_err());
    preflight_builders(Phase::FormatBlank, &[]).unwrap();
    preflight_builders(Phase::CleanupHddNix, &[]).unwrap();
}

#[test]
fn rsync_onto_argv_ahax_numeric_ids_not_under_hdd_nix() {
    let argv = rsync_onto_argv(Path::new("/mnt/nix-provision")).unwrap();
    assert_eq!(argv[0], "rsync");
    assert!(argv.contains(&"-aHAX".into()));
    assert!(argv.contains(&"--numeric-ids".into()));
    assert!(argv.contains(&"/nix/".into()));
    assert!(argv.contains(&"/mnt/nix-provision/".into()));
    assert!(!argv.contains(&"/mnt/hdd/nix/".into()));
    assert!(!argv_has_rbind(&argv));
    assert!(sync_mount_allowed(Path::new("/mnt/hdd/nix")).is_err());
    assert!(rsync_onto_argv(Path::new("/mnt/hdd/nix")).is_err());
    assert!(rsync_onto_argv(Path::new("/mnt/hdd/nix/store")).is_err());
    assert!(
        parse_args([
            "dest-nix-hdd-cutover",
            "sync-onto",
            "--mount",
            "/mnt/hdd/nix"
        ])
        .is_err()
    );
}

#[test]
fn cleanup_mount_bind_never_rbind_tmp_under_hdd() {
    let tmp = Path::new("/mnt/hdd/nix-hdd-cutover-root-bind");
    assert!(cleanup_tmp_under_hdd(tmp));
    assert!(!cleanup_tmp_under_hdd(Path::new("/")));
    assert!(!cleanup_tmp_under_hdd(Path::new("/tmp/nix-hdd-cutover")));
    assert!(!cleanup_tmp_under_hdd(Path::new("/mnt/hdd")));
    let argv = cleanup_bind_argv(tmp).unwrap();
    assert_eq!(argv[0], "mount");
    assert_eq!(argv[1], "--bind");
    assert_eq!(argv[2], "/");
    assert_eq!(argv[3], tmp.to_string_lossy());
    assert!(!argv.contains(&"--rbind".into()));
    assert!(!argv_has_rbind(&argv));
    assert!(cleanup_bind_argv(Path::new("/tmp/x")).is_err());
}

#[test]
fn st_dev_guard_same_as_tmp_root_differs_from_live_nix() {
    let tmp = scratch();
    let tmp_nix = tmp.join("nix");
    fs::create_dir_all(&tmp_nix).unwrap();
    let tmp_dev = st_dev_of(&tmp).unwrap();
    let tmp_nix_dev = st_dev_of(&tmp_nix).unwrap();
    let live_nix_dev = st_dev_of(Path::new("/proc")).unwrap();
    assert_eq!(tmp_nix_dev, tmp_dev);
    assert_ne!(tmp_nix_dev, live_nix_dev);
    st_dev_guard(tmp_nix_dev, tmp_dev, live_nix_dev).unwrap();
    assert!(st_dev_guard(tmp_nix_dev, tmp_dev, tmp_nix_dev).is_err());
    assert!(st_dev_guard(live_nix_dev, tmp_dev, live_nix_dev).is_err());
}

#[test]
fn cleanup_hdd_nix_guard_refuses_hdd_or_root_source() {
    cleanup_hdd_nix_guard(CleanupHddNixGuard {
        live_nix_uuid: "ssd-uuid",
        root_uuid: "root-uuid",
        hdd_uuid: "hdd-uuid",
        hdd_nix_dev: 1,
        hdd_dev: 1,
        live_nix_dev: 2,
        live_nix_source: "/dev/sda1",
        live_nix_fstype: "ext4",
        live_nix_options: "rw,relatime",
        mountinfo_root: "/",
    })
    .unwrap();
    assert!(
        cleanup_hdd_nix_guard(CleanupHddNixGuard {
            live_nix_uuid: "hdd-uuid",
            root_uuid: "root-uuid",
            hdd_uuid: "hdd-uuid",
            hdd_nix_dev: 1,
            hdd_dev: 1,
            live_nix_dev: 2,
            live_nix_source: "/dev/sda1",
            live_nix_fstype: "ext4",
            live_nix_options: "rw",
            mountinfo_root: "/",
        })
        .is_err()
    );
    assert!(
        cleanup_hdd_nix_guard(CleanupHddNixGuard {
            live_nix_uuid: "root-uuid",
            root_uuid: "root-uuid",
            hdd_uuid: "hdd-uuid",
            hdd_nix_dev: 1,
            hdd_dev: 1,
            live_nix_dev: 2,
            live_nix_source: "/dev/sda1",
            live_nix_fstype: "ext4",
            live_nix_options: "rw",
            mountinfo_root: "/",
        })
        .is_err()
    );
    assert!(
        cleanup_hdd_nix_guard(CleanupHddNixGuard {
            live_nix_uuid: "ssd-uuid",
            root_uuid: "root-uuid",
            hdd_uuid: "hdd-uuid",
            hdd_nix_dev: 1,
            hdd_dev: 2,
            live_nix_dev: 3,
            live_nix_source: "/dev/sda1",
            live_nix_fstype: "ext4",
            live_nix_options: "rw",
            mountinfo_root: "/",
        })
        .is_err()
    );
    assert!(
        cleanup_hdd_nix_guard(CleanupHddNixGuard {
            live_nix_uuid: "ssd-uuid",
            root_uuid: "root-uuid",
            hdd_uuid: "hdd-uuid",
            hdd_nix_dev: 1,
            hdd_dev: 1,
            live_nix_dev: 1,
            live_nix_source: "/dev/sda1",
            live_nix_fstype: "ext4",
            live_nix_options: "rw",
            mountinfo_root: "/",
        })
        .is_err()
    );
}

#[test]
fn cleanup_hdd_nix_guard_refuses_bind_alias() {
    let mounts = "/dev/sde1 /mnt/hdd ext4 rw 0 0\n/mnt/hdd/nix /nix none rw,bind 0 0\n";
    let (src, fs, opt) = mounts_fields(mounts, "/nix").unwrap();
    assert_eq!(src, "/mnt/hdd/nix");
    assert_eq!(fs, "none");
    assert!(opt.contains("bind"), "{opt}");
    let info = "50 24 8:17 /nix /nix rw,relatime - ext4 /dev/sde1 rw\n";
    assert_eq!(mountinfo_root_for(info, "/nix").as_deref(), Some("/nix"));

    let err = cleanup_hdd_nix_guard(CleanupHddNixGuard {
        live_nix_uuid: "ssd-uuid",
        root_uuid: "root-uuid",
        hdd_uuid: "hdd-uuid",
        hdd_nix_dev: 1,
        hdd_dev: 1,
        live_nix_dev: 2,
        live_nix_source: "/mnt/hdd/nix",
        live_nix_fstype: "none",
        live_nix_options: "bind",
        mountinfo_root: "/",
    })
    .unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("bind alias") && msg.contains("/mnt/hdd/nix"),
        "{msg}"
    );

    let err = cleanup_hdd_nix_guard(CleanupHddNixGuard {
        live_nix_uuid: "ssd-uuid",
        root_uuid: "root-uuid",
        hdd_uuid: "hdd-uuid",
        hdd_nix_dev: 1,
        hdd_dev: 1,
        live_nix_dev: 2,
        live_nix_source: "/dev/sde1",
        live_nix_fstype: "ext4",
        live_nix_options: "rw,bind",
        mountinfo_root: "/",
    })
    .unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("bind alias"), "{msg}");

    let err = cleanup_hdd_nix_guard(CleanupHddNixGuard {
        live_nix_uuid: "ssd-uuid",
        root_uuid: "root-uuid",
        hdd_uuid: "hdd-uuid",
        hdd_nix_dev: 1,
        hdd_dev: 1,
        live_nix_dev: 2,
        live_nix_source: "/dev/sde1",
        live_nix_fstype: "ext4",
        live_nix_options: "rw",
        mountinfo_root: "/nix",
    })
    .unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("direct mount") || msg.contains("bind alias"),
        "{msg}"
    );
}

#[test]
fn mount_uuid_and_current_system_copy() {
    let mounts = "/dev/sde1 /mnt/hdd ext4 rw 0 0\n/dev/sdf2 / ext4 rw 0 0\n";
    assert_eq!(
        device_for_mount(mounts, "/mnt/hdd").as_deref(),
        Some("/dev/sde1")
    );
    let root = scratch();
    let by_uuid = root.join("by-uuid");
    fs::create_dir_all(&by_uuid).unwrap();
    let dev = root.join("sde1");
    fs::write(&dev, b"").unwrap();
    symlink(&dev, by_uuid.join(FIXTURE_UUID)).unwrap();
    assert_eq!(uuid_for_device(&by_uuid, &dev).unwrap(), FIXTURE_UUID);

    let hdd_nix = root.join("hdd-nix");
    let store_name = "store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-nixos-system";
    fs::create_dir_all(hdd_nix.join(store_name)).unwrap();
    fs::create_dir_all(db_sqlite_path(&hdd_nix).parent().unwrap()).unwrap();
    fs::write(db_sqlite_path(&hdd_nix), b"sqlite").unwrap();
    let current = root.join("current-system");
    symlink(Path::new("/nix").join(store_name), &current).unwrap();
    current_system_copied(&current, &hdd_nix).unwrap();
}
