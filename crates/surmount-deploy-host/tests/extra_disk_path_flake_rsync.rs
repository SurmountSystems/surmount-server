//! Extra-disk same-host dry-run must not rsync `--chown` into
//! `/root/surmount-path-flake`, must not copy `.grok-scratch`, and must
//! not use `path:/mnt/hdd/projects/server`.
//!
//! Unique remaining from extra-disk `--store` dry-run START=2026-12-06T05:55:32Z
//! END=05:56:07Z EXIT:1:
//! - rsync: [generator] chown "/root/surmount-path-flake/." failed: Operation not permitted (1)
//! - mkstemp Permission denied under `/root/surmount-path-flake`
//! - opening '/root/surmount-path-flake/.grok-scratch/hash-src/docs/SECURITY.md': Permission denied

use surmount_deploy_host::{
    extra_disk_path_flake_dest, extra_disk_path_flake_ref, extra_disk_rsync_chown_args,
    extra_disk_rsync_exclude_args, extra_disk_source_tree_for_inner_nix,
};

const FORBIDDEN_ROOT_PATH_FLAKE_DEST: &str = "/root/surmount-path-flake";
const FORBIDDEN_HDD_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";
const GROK_SCRATCH_DIR: &str = ".grok-scratch";
const SECURITY_MD_LEFTOVER: &str = ".grok-scratch/hash-src/docs/SECURITY.md";

/// extra-disk `--store` same-host dry-run must not rsync `--chown` into
/// `/root/surmount-path-flake` from a sandbox that cannot chown, must not
/// copy `.grok-scratch` (SECURITY.md mode 0600 leftover) into that dest,
/// must fetch a readable vendor-free source tree for inner nix, and must
/// not use `path:/mnt/hdd/projects/server` (WIDTH_EVAL copies extra-disk
/// `vendor/nix-store` onto NVMe `/nix/store`).
#[test]
fn extra_disk_store_same_host_path_flake_skips_root_chown_and_grok_scratch() {
    let dest = extra_disk_path_flake_dest();
    assert_ne!(
        dest.as_os_str(),
        FORBIDDEN_ROOT_PATH_FLAKE_DEST,
        "extra-disk --store same-host dry-run must NOT rsync into {FORBIDDEN_ROOT_PATH_FLAKE_DEST} from a sandbox that cannot chown (rsync chown failed: Operation not permitted)"
    );
    assert!(
        dest.starts_with("/mnt/hdd/"),
        "path-flake dest must stay on extra-disk, got {}",
        dest.display()
    );
    let dest_s = dest.to_string_lossy();
    assert!(
        !dest_s.contains("/vendor/"),
        "path-flake dest must be vendor-free, got {dest_s}"
    );

    let chown = extra_disk_rsync_chown_args();
    assert!(
        chown.is_empty(),
        "same-host extra-disk dry-run must NOT pass rsync --chown (sandbox cannot chown {FORBIDDEN_ROOT_PATH_FLAKE_DEST}): {chown:?}"
    );

    let excludes = extra_disk_rsync_exclude_args();
    let exclude_joined = excludes.join("\n");
    assert!(
        excludes.iter().any(|e| e.contains(GROK_SCRATCH_DIR)),
        "rsync must exclude {GROK_SCRATCH_DIR} so {SECURITY_MD_LEFTOVER} is not copied (mode 0600 leftover): {exclude_joined}"
    );
    assert!(
        excludes.iter().any(|e| e.contains("vendor")),
        "rsync must exclude vendor/ so extra-disk vendor/nix-store is not copied into the path-flake dest: {exclude_joined}"
    );

    let flake_ref = extra_disk_path_flake_ref();
    assert_ne!(
        flake_ref.as_str(),
        FORBIDDEN_HDD_PATH_FLAKE,
        "{FORBIDDEN_HDD_PATH_FLAKE} is FORBIDDEN because WIDTH_EVAL copies extra-disk vendor/nix-store onto NVMe /nix/store"
    );
    assert!(
        !flake_ref.contains(FORBIDDEN_ROOT_PATH_FLAKE_DEST),
        "flake ref must not use {FORBIDDEN_ROOT_PATH_FLAKE_DEST} (mkstemp Permission denied / SECURITY.md Permission denied): {flake_ref}"
    );
    assert!(
        !flake_ref.starts_with("path:/mnt/hdd/projects/server")
            || flake_ref.contains(".grok-scratch/path-flake")
            || !flake_ref.contains("path:"),
        "flake ref must not be a bare extra-disk checkout path: {flake_ref}"
    );

    let source = extra_disk_source_tree_for_inner_nix();
    let source_s = source.to_string_lossy();
    assert!(
        !source_s.contains(FORBIDDEN_ROOT_PATH_FLAKE_DEST),
        "inner nix must fetch a readable vendor-free source tree, not {FORBIDDEN_ROOT_PATH_FLAKE_DEST}: {source_s}"
    );
    assert!(
        !source_s.ends_with("/projects/server") && !source_s.ends_with("/projects/server/"),
        "inner nix source tree must not be the extra-disk checkout that contains vendor/nix-store: {source_s}"
    );
    assert!(
        source_s.contains("path-flake") || source_s.contains(".grok-scratch/path-flake"),
        "inner nix source tree should be a vendor-free dest such as extra-disk .grok-scratch/path-flake, got {source_s}"
    );
}
