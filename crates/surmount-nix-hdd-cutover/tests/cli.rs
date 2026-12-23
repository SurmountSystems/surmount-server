//! CLI, preflight, rsync, systemctl, bind, and st_dev guard contracts.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_nix_hdd_cutover::{
    DEST_HDD_UUID, Phase, argv_has_rbind, builder_comms, cleanup_bind_argv, cleanup_tmp_under_hdd,
    current_system_copied, db_sqlite_path, device_for_mount, is_refused_builder_comm, parse_args,
    preflight_builders, preflight_nix_source_uuid, preflight_space, preflight_uuid, rsync_argv,
    st_dev_guard, st_dev_of, systemctl_stop_argv, uuid_for_device,
};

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
fn cli_parse_pre_sync_cutover_cleanup() {
    assert_eq!(
        parse_args(["dest-nix-hdd-cutover", "pre-sync"])
            .unwrap()
            .phase,
        Phase::PreSync
    );
    assert_eq!(
        parse_args(["dest-nix-hdd-cutover", "cutover"])
            .unwrap()
            .phase,
        Phase::Cutover
    );
    assert_eq!(
        parse_args(["dest-nix-hdd-cutover", "cleanup"])
            .unwrap()
            .phase,
        Phase::Cleanup
    );
    assert_eq!(
        parse_args(["dest-nix-hdd-cutover", "--help"])
            .unwrap()
            .phase,
        Phase::Help
    );
    assert!(parse_args(["dest-nix-hdd-cutover", "nope"]).is_err());
    assert!(parse_args(["dest-nix-hdd-cutover"]).is_err());
}

#[test]
fn help_exits_0_and_names_subcommands() {
    let out = Command::new(bin()).arg("--help").output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("pre-sync"), "{text}");
    assert!(text.contains("cutover"), "{text}");
    assert!(text.contains("cleanup"), "{text}");
}

#[test]
fn preflight_uuid_and_proc_refuse() {
    preflight_uuid(DEST_HDD_UUID).unwrap();
    assert!(preflight_uuid("00000000-0000-0000-0000-000000000000").is_err());
    preflight_nix_source_uuid(DEST_HDD_UUID).unwrap();
    assert!(preflight_nix_source_uuid("not-the-hdd").is_err());
    preflight_space(100, 40).unwrap();
    assert!(preflight_space(10, 40).is_err());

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

    preflight_builders(Phase::PreSync, &comms).unwrap();
    assert!(preflight_builders(Phase::Cutover, &comms).is_err());
    assert!(preflight_builders(Phase::Cleanup, &comms).is_err());
    preflight_builders(Phase::Cutover, &[]).unwrap();
    preflight_builders(Phase::Cleanup, &[]).unwrap();
}

#[test]
fn rsync_argv_ahax_numeric_ids() {
    let argv = rsync_argv();
    assert_eq!(argv[0], "rsync");
    assert!(argv.contains(&"-aHAX".into()));
    assert!(argv.contains(&"--numeric-ids".into()));
    assert!(argv.contains(&"/nix/".into()));
    assert!(argv.contains(&"/mnt/hdd/nix/".into()));
    assert!(!argv_has_rbind(&argv));
}

#[test]
fn cutover_systemctl_stop_nix_daemon() {
    let argv = systemctl_stop_argv();
    assert_eq!(
        argv,
        vec![
            "systemctl".to_string(),
            "stop".into(),
            "nix-daemon.socket".into(),
            "nix-daemon.service".into(),
        ]
    );
    assert!(!argv_has_rbind(&argv));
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
    symlink(&dev, by_uuid.join(DEST_HDD_UUID)).unwrap();
    assert_eq!(uuid_for_device(&by_uuid, &dev).unwrap(), DEST_HDD_UUID);

    let hdd_nix = root.join("hdd-nix");
    let store_name = "store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-nixos-system";
    fs::create_dir_all(hdd_nix.join(store_name)).unwrap();
    fs::create_dir_all(db_sqlite_path(&hdd_nix).parent().unwrap()).unwrap();
    fs::write(db_sqlite_path(&hdd_nix), b"sqlite").unwrap();
    let current = root.join("current-system");
    symlink(Path::new("/nix").join(store_name), &current).unwrap();
    current_system_copied(&current, &hdd_nix).unwrap();
}
