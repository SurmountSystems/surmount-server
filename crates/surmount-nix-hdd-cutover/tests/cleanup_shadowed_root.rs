//! cleanup-shadowed-root st_dev guards, sdf2 bind contents, empty mountpoint dirs.
//!
//! Fixtures only. Never bind-mount dest live `/`, never delete dest `/nix`
//! or dest `/home`. Does not steal cleanup-hdd-nix `st_dev` guard.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_nix_hdd_cutover::{
    Phase, argv_has_rbind, delete_shadowed_contents, parse_args, shadowed_root_bind_argv,
    shadowed_root_st_dev_guard, st_dev_guard,
};

fn scratch() -> PathBuf {
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!(
        "surmount-ssd-pool-shadowed-{}-{}",
        std::process::id(),
        n
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn shadowed_root_st_dev_guard_refuses_unless_live_devs_differ() {
    shadowed_root_st_dev_guard(2, Some(3), 4, 1).unwrap();
    shadowed_root_st_dev_guard(2, None, 4, 1).unwrap();
    assert!(shadowed_root_st_dev_guard(1, Some(3), 4, 1).is_err());
    assert!(shadowed_root_st_dev_guard(2, Some(1), 4, 1).is_err());
    assert!(shadowed_root_st_dev_guard(2, Some(3), 1, 1).is_err());
}

#[test]
fn shadowed_root_does_not_steal_cleanup_hdd_nix_st_dev_guard() {
    // cleanup-hdd-nix still owns tmp/nix vs tmp root vs live /nix.
    st_dev_guard(1, 1, 2).unwrap();
    assert!(st_dev_guard(1, 2, 3).is_err());
    assert!(st_dev_guard(1, 1, 1).is_err());
    // Distinct function: live /home and /var vs root, not tmp/nix vs hdd.
    assert!(shadowed_root_st_dev_guard(1, Some(1), 2, 1).is_err());
    shadowed_root_st_dev_guard(2, Some(3), 4, 1).unwrap();
}

#[test]
fn delete_shadowed_contents_keeps_empty_mountpoint_dirs() {
    let bind = scratch();
    for name in ["nix", "home", "srv", "var", "tmp"] {
        let dir = bind.join(name);
        fs::create_dir_all(dir.join("leftover")).unwrap();
        fs::write(dir.join("leftover/file"), b"x").unwrap();
        fs::write(dir.join("file"), b"y").unwrap();
    }
    delete_shadowed_contents(&bind).unwrap();
    for name in ["nix", "home", "srv", "var", "tmp"] {
        let dir = bind.join(name);
        assert!(dir.is_dir(), "{} must remain", dir.display());
        let kids: Vec<_> = fs::read_dir(&dir).unwrap().collect();
        assert!(
            kids.is_empty(),
            "{} must be empty, got {kids:?}",
            dir.display()
        );
    }
}

#[test]
fn shadowed_root_bind_argv_mounts_root_uuid_never_rbind() {
    let uuid = "f45380d0-1df1-4f67-beb6-0e92411f24a3";
    let tmp = Path::new("/mnt/hdd/shadowed-root-bind");
    let argv = shadowed_root_bind_argv(uuid, tmp).unwrap();
    assert_eq!(argv[0], "mount");
    assert!(!argv.contains(&"--rbind".into()));
    assert!(!argv_has_rbind(&argv));
    assert!(
        argv.iter().any(|a| a.contains(uuid)),
        "bind must name live / UUID: {argv:?}"
    );
    assert!(
        argv.iter().any(|a| a == tmp.to_string_lossy().as_ref()),
        "{argv:?}"
    );
}

#[test]
fn parse_cleanup_shadowed_root() {
    let args = parse_args(["dest-nix-hdd-cutover", "cleanup-shadowed-root"]).unwrap();
    assert_eq!(args.phase, Phase::CleanupShadowedRoot);
}
