//! Production-disk reservation contracts from spec 5.3.
//! Compiles without lib.rs until 2b-1 adds `pub mod production_disk`.

#[path = "../src/production_disk.rs"]
mod production_disk;

use std::path::{Path, PathBuf};

use production_disk::{
    ADMISSION_MIN_FREE_PERCENT, DEFAULT_IMAGE_PATH, DEFAULT_MOUNT_PATH, FakeProductionDiskIo,
    FsFree, NIX_MIN_FREE_GIB, PRODUCTION_IMAGE_SIZE_GIB, ProductionDiskConfig, ProductionDiskIo,
    ProductionPressure, SLOT_GC_ROOTS, admit_new_build, cargo_target_is_forbidden, format_needed,
    fs_admits_builds, maybe_dispatch, nix_free_meets_floor, production_data_dirs,
    production_preflight, provision_production_disk, refuse_delete_slot_gc_root,
    retain_slot_gc_roots, should_pause_builder_admission, slot_gc_root_paths,
};

fn scaled(dir: &Path) -> ProductionDiskConfig {
    ProductionDiskConfig {
        image_path: dir.join("img"),
        mount_path: dir.join("mnt"),
        size_bytes: 4096,
        nix_path: dir.join("nix"),
        slot_gc_roots: dir.join("gc"),
        cargo_target_dir: None,
        min_nix_free_bytes: 100,
        min_free_percent: ADMISSION_MIN_FREE_PERCENT,
        enable_project_quota: true,
        dry_run: false,
    }
}

fn fake_ok(config: &ProductionDiskConfig) -> FakeProductionDiskIo {
    let io = FakeProductionDiskIo::default();
    io.nix_free.set(config.min_nix_free_bytes.saturating_mul(2));
    io.backing_free.set(config.size_bytes.saturating_mul(2));
    io.free_percent.set(50);
    io
}

#[test]
fn maybe_dispatch_ignores_other_commands() {
    assert!(maybe_dispatch(&[String::from("deploy")]).is_none());
    assert!(maybe_dispatch(&[String::from("ha-bootstrap")]).is_none());
}

#[test]
fn maybe_dispatch_production_disk_help() {
    let err = maybe_dispatch(&[
        String::from("surmount-deploy-host"),
        String::from("production-disk"),
        String::from("--help"),
    ])
    .expect("production-disk is this command")
    .expect_err("help is not a provision");
    assert!(err.message.contains("Usage:"));
}

#[test]
fn resources_surmount_2_reserves_production_capacity() {
    assert_eq!(PRODUCTION_IMAGE_SIZE_GIB, 300);
    assert_eq!(NIX_MIN_FREE_GIB, 100);
    assert_eq!(ADMISSION_MIN_FREE_PERCENT, 15);
    assert_eq!(DEFAULT_IMAGE_PATH, "/srv/surmount-production.img");
    assert_eq!(DEFAULT_MOUNT_PATH, "/srv/surmount-production");
    assert_eq!(SLOT_GC_ROOTS, "/nix/var/nix/gcroots/surmount-slots");

    let dir = PathBuf::from("/tmp/production-disk-reserve-fixture");
    let config = scaled(&dir);
    let io = fake_ok(&config);
    provision_production_disk(&config, &io).unwrap();
    assert_eq!(io.preallocate_calls.get(), 1);
    assert_eq!(
        io.allocated.borrow().get(&config.image_path).copied(),
        Some(4096)
    );
    assert_eq!(io.format_calls.get(), 1);
    assert_eq!(io.mount_calls.get(), 1);
    assert!(!format_needed(&io, &config.image_path));

    provision_production_disk(&config, &io).unwrap();
    assert_eq!(
        io.format_calls.get(),
        1,
        "format only on first initialization"
    );
    assert_eq!(io.mount_calls.get(), 2);

    let data = production_data_dirs(&config.mount_path);
    assert_eq!(data[0], config.mount_path.join("postgresql"));
    assert_eq!(data[1], config.mount_path.join("mail"));
    assert_eq!(data[2], config.mount_path.join("git"));
}

#[test]
fn dry_run_does_not_format_or_mount() {
    let dir = PathBuf::from("/tmp/production-disk-dry-fixture");
    let mut config = scaled(&dir);
    config.dry_run = true;
    let io = fake_ok(&config);
    provision_production_disk(&config, &io).unwrap();
    assert_eq!(io.preallocate_calls.get(), 0);
    assert_eq!(io.format_calls.get(), 0);
    assert_eq!(io.mount_calls.get(), 0);
}

#[test]
fn refuse_cargo_target_on_dev_shm() {
    assert!(cargo_target_is_forbidden(Path::new("/dev/shm")));
    assert!(cargo_target_is_forbidden(Path::new(
        "/dev/shm/cargo-target"
    )));
    assert!(!cargo_target_is_forbidden(Path::new(
        "/home/nixbuilder/cargo-target/2b"
    )));

    let dir = PathBuf::from("/tmp/production-disk-shm-fixture");
    let mut config = scaled(&dir);
    config.cargo_target_dir = Some(PathBuf::from("/dev/shm/cargo-target"));
    let io = fake_ok(&config);
    let err = production_preflight(&config, &io).expect_err("shm is forbidden");
    assert!(err.message.contains("/dev/shm"));
}

#[test]
fn refuse_deploy_when_nix_free_below_floor() {
    assert!(nix_free_meets_floor(100, 100));
    assert!(!nix_free_meets_floor(99, 100));

    let dir = PathBuf::from("/tmp/production-disk-nix-fixture");
    let config = scaled(&dir);
    let io = fake_ok(&config);
    io.nix_free.set(config.min_nix_free_bytes.saturating_sub(1));
    let err = production_preflight(&config, &io).expect_err("low /nix free refuses deploy");
    assert!(err.message.contains("/nix"));
}

#[test]
fn refuse_when_backing_store_cannot_hold_image() {
    let dir = PathBuf::from("/tmp/production-disk-backing-fixture");
    let config = scaled(&dir);
    let io = fake_ok(&config);
    io.backing_free.set(config.size_bytes.saturating_sub(1));
    let err = production_preflight(&config, &io).expect_err("image must fit");
    assert!(err.message.contains("does not fit"));
}

#[test]
fn stop_admitting_builds_at_or_below_15_percent() {
    assert!(fs_admits_builds(16, 15));
    assert!(!fs_admits_builds(15, 15));
    assert!(!fs_admits_builds(0, 15));

    let dir = PathBuf::from("/tmp/production-disk-admit-fixture");
    let config = scaled(&dir);
    let io = fake_ok(&config);
    let pressure = ProductionPressure {
        surmount_2_is_active_writer: false,
        filesystems: vec![FsFree {
            path: config.mount_path.clone(),
            free_percent: 15,
        }],
    };
    assert!(should_pause_builder_admission(
        &pressure,
        config.min_free_percent
    ));
    assert!(!admit_new_build(&config, &io, &pressure).unwrap());
}

#[test]
fn pause_admission_when_surmount_2_is_active_writer() {
    let dir = PathBuf::from("/tmp/production-disk-writer-fixture");
    let config = scaled(&dir);
    let io = fake_ok(&config);
    let pressure = ProductionPressure {
        surmount_2_is_active_writer: true,
        filesystems: vec![FsFree {
            path: config.mount_path.clone(),
            free_percent: 90,
        }],
    };
    assert!(should_pause_builder_admission(
        &pressure,
        config.min_free_percent
    ));
    assert!(!admit_new_build(&config, &io, &pressure).unwrap());
}

#[test]
fn retain_gc_roots_for_active_and_previous_slots() {
    let dir = PathBuf::from("/tmp/production-disk-gc-fixture");
    let config = scaled(&dir);
    let io = fake_ok(&config);
    let paths = retain_slot_gc_roots(&io, &config.slot_gc_roots, "mail").unwrap();
    let expected = slot_gc_root_paths(&config.slot_gc_roots, "mail");
    assert_eq!(paths, expected);
    assert!(io.exists(&expected[0]));
    assert!(io.exists(&expected[1]));
    let err = refuse_delete_slot_gc_root(&expected[0]).expect_err("never delete slot roots");
    assert!(err.message.contains("retain GC roots"));
}

#[test]
fn admit_when_filesystems_are_above_floor_and_dest_is_not_writer() {
    let dir = PathBuf::from("/tmp/production-disk-admit-ok-fixture");
    let config = scaled(&dir);
    let io = fake_ok(&config);
    let pressure = ProductionPressure {
        surmount_2_is_active_writer: false,
        filesystems: vec![
            FsFree {
                path: config.mount_path.clone(),
                free_percent: 40,
            },
            FsFree {
                path: config.nix_path.clone(),
                free_percent: 30,
            },
        ],
    };
    assert!(!should_pause_builder_admission(
        &pressure,
        config.min_free_percent
    ));
    assert!(admit_new_build(&config, &io, &pressure).unwrap());
}
