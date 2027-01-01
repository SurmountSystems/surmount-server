//! cleanup-shadowed-root st_dev guards, sdf2 bind contents, empty mountpoint dirs.
//!
//! Fixtures only. Never bind-mount dest live `/`, never delete dest `/nix`
//! or dest `/home`. Does not steal cleanup-hdd-nix `st_dev` guard.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_nix_hdd_cutover::{
    Phase, SHADOWED_DIRS, ShadowedLiveDevs, argv_has_rbind, delete_shadowed_contents, parse_args,
    shadowed_root_bind_argv, shadowed_root_st_dev_guard, st_dev_guard,
};

const ROOT_DEV: u64 = 1;
const DISTINCT: ShadowedLiveDevs = ShadowedLiveDevs {
    nix: 2,
    home: 3,
    srv: 4,
    var: 5,
    tmp: 6,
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

fn mounts_all_five() -> String {
    [
        "/dev/root / ext4 rw,relatime 0 0",
        "/dev/nix /nix ext4 rw,relatime 0 0",
        "/dev/home /home ext4 rw,relatime 0 0",
        "/dev/srv /srv ext4 rw,relatime 0 0",
        "/dev/var /var ext4 rw,relatime 0 0",
        "/dev/tmp /tmp ext4 rw,relatime 0 0",
    ]
    .join("\n")
}

fn mounts_without(mountpoint: &str) -> String {
    mounts_all_five()
        .lines()
        .filter(|line| {
            line.split_whitespace()
                .nth(1)
                .is_none_or(|dst| dst != mountpoint)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn shadowed_root_st_dev_guard_refuses_home_unmounted() {
    assert!(shadowed_root_st_dev_guard(&mounts_without("/home"), DISTINCT, ROOT_DEV).is_err());
}

#[test]
fn shadowed_root_st_dev_guard_refuses_home_same_dev_as_root() {
    let live = ShadowedLiveDevs {
        home: ROOT_DEV,
        ..DISTINCT
    };
    assert!(shadowed_root_st_dev_guard(&mounts_all_five(), live, ROOT_DEV).is_err());
}

#[test]
fn shadowed_root_st_dev_guard_refuses_srv_unmounted() {
    assert!(shadowed_root_st_dev_guard(&mounts_without("/srv"), DISTINCT, ROOT_DEV).is_err());
}

#[test]
fn shadowed_root_st_dev_guard_refuses_srv_same_dev_as_root() {
    let live = ShadowedLiveDevs {
        srv: ROOT_DEV,
        ..DISTINCT
    };
    assert!(shadowed_root_st_dev_guard(&mounts_all_five(), live, ROOT_DEV).is_err());
}

#[test]
fn shadowed_root_st_dev_guard_refuses_tmp_unmounted() {
    assert!(shadowed_root_st_dev_guard(&mounts_without("/tmp"), DISTINCT, ROOT_DEV).is_err());
}

#[test]
fn shadowed_root_st_dev_guard_refuses_tmp_same_dev_as_root() {
    let live = ShadowedLiveDevs {
        tmp: ROOT_DEV,
        ..DISTINCT
    };
    assert!(shadowed_root_st_dev_guard(&mounts_all_five(), live, ROOT_DEV).is_err());
}

#[test]
fn shadowed_root_st_dev_guard_refuses_nix_unmounted() {
    assert!(shadowed_root_st_dev_guard(&mounts_without("/nix"), DISTINCT, ROOT_DEV).is_err());
}

#[test]
fn shadowed_root_st_dev_guard_refuses_nix_same_dev_as_root() {
    let live = ShadowedLiveDevs {
        nix: ROOT_DEV,
        ..DISTINCT
    };
    assert!(shadowed_root_st_dev_guard(&mounts_all_five(), live, ROOT_DEV).is_err());
}

#[test]
fn shadowed_root_st_dev_guard_refuses_var_unmounted() {
    assert!(shadowed_root_st_dev_guard(&mounts_without("/var"), DISTINCT, ROOT_DEV).is_err());
}

#[test]
fn shadowed_root_st_dev_guard_refuses_var_same_dev_as_root() {
    let live = ShadowedLiveDevs {
        var: ROOT_DEV,
        ..DISTINCT
    };
    assert!(shadowed_root_st_dev_guard(&mounts_all_five(), live, ROOT_DEV).is_err());
}

#[test]
fn shadowed_root_st_dev_guard_accepts_all_five_mounted_distinct_from_root() {
    let verified =
        shadowed_root_st_dev_guard(&mounts_all_five(), DISTINCT, ROOT_DEV).expect("all five ok");
    assert_eq!(verified.names(), &SHADOWED_DIRS);
}

#[test]
fn shadowed_root_st_dev_guard_refuses_unless_live_devs_differ() {
    assert!(shadowed_root_st_dev_guard(&mounts_all_five(), DISTINCT, ROOT_DEV).is_ok());
    assert!(shadowed_root_st_dev_guard(&mounts_without("/home"), DISTINCT, ROOT_DEV).is_err());
    assert!(
        shadowed_root_st_dev_guard(
            &mounts_all_five(),
            ShadowedLiveDevs {
                nix: ROOT_DEV,
                ..DISTINCT
            },
            ROOT_DEV
        )
        .is_err()
    );
    assert!(
        shadowed_root_st_dev_guard(
            &mounts_all_five(),
            ShadowedLiveDevs {
                home: ROOT_DEV,
                ..DISTINCT
            },
            ROOT_DEV
        )
        .is_err()
    );
    assert!(
        shadowed_root_st_dev_guard(
            &mounts_all_five(),
            ShadowedLiveDevs {
                var: ROOT_DEV,
                ..DISTINCT
            },
            ROOT_DEV
        )
        .is_err()
    );
}

#[test]
fn shadowed_root_does_not_steal_cleanup_hdd_nix_st_dev_guard() {
    // cleanup-hdd-nix still owns tmp/nix vs tmp root vs live /nix.
    st_dev_guard(1, 1, 2).unwrap();
    assert!(st_dev_guard(1, 2, 3).is_err());
    assert!(st_dev_guard(1, 1, 1).is_err());
    // Distinct function: live dest dirs vs root, not tmp/nix vs hdd.
    assert!(
        shadowed_root_st_dev_guard(
            &mounts_all_five(),
            ShadowedLiveDevs {
                nix: ROOT_DEV,
                home: ROOT_DEV,
                ..DISTINCT
            },
            ROOT_DEV
        )
        .is_err()
    );
    shadowed_root_st_dev_guard(&mounts_all_five(), DISTINCT, ROOT_DEV).unwrap();
}

#[test]
fn delete_shadowed_contents_uses_verified_names_equal_to_shadowed_dirs() {
    let verified = shadowed_root_st_dev_guard(&mounts_all_five(), DISTINCT, ROOT_DEV).unwrap();
    assert_eq!(verified.names(), &SHADOWED_DIRS);
    assert_eq!(verified.names(), &["nix", "home", "srv", "var", "tmp"]);
}

#[test]
fn delete_shadowed_contents_keeps_empty_mountpoint_dirs() {
    let bind = scratch();
    for name in SHADOWED_DIRS {
        let dir = bind.join(name);
        fs::create_dir_all(dir.join("leftover")).unwrap();
        fs::write(dir.join("leftover/file"), b"x").unwrap();
        fs::write(dir.join("file"), b"y").unwrap();
    }
    let verified = shadowed_root_st_dev_guard(&mounts_all_five(), DISTINCT, ROOT_DEV).unwrap();
    delete_shadowed_contents(&bind, verified).unwrap();
    for name in SHADOWED_DIRS {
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
