//! Extra-disk `path:` must not copy `vendor/nix-store` into `/nix/store`.
//!
//! Live hang 2026-12-06: `nix build path:/mnt/hdd/projects/server#...`
//! copied `m2w2i291qbfp6x8ba6dp0g5ikb4csdhi-rustc-1.100.0-doc` from the
//! extra-disk vendor store into `/nix/store/tmp-PID/.../x/vendor/nix-store/`.

use surmount_deploy_host::{
    PATH_FLAKE_STAGING_DIR, has_vendor_nix_store, path_colon_parts, vendor_guard_bash,
};

#[test]
fn extra_disk_path_flake_is_split() {
    assert_eq!(
        path_colon_parts("path:/mnt/hdd/projects/server#mail-vps"),
        Some(("/mnt/hdd/projects/server", "mail-vps"))
    );
}

#[test]
fn staging_dir_is_not_extra_disk_or_root_checkout() {
    assert_eq!(PATH_FLAKE_STAGING_DIR, "/root/surmount-path-flake");
    assert_ne!(PATH_FLAKE_STAGING_DIR, "/mnt/hdd/projects/server");
    assert_ne!(PATH_FLAKE_STAGING_DIR, "/root/surmount-server");
}

#[test]
fn guard_excludes_vendor_and_keeps_host_local() {
    let bash = vendor_guard_bash("/mnt/hdd/projects/server");
    assert!(bash.contains("--exclude vendor/"), "{bash}");
    assert!(
        !bash.contains("--exclude host-local"),
        "host-local must stay in the path flake: {bash}"
    );
    assert!(
        bash.contains("rm -rf -- /mnt/hdd/projects/server/.grok-scratch/path-flake/vendor"),
        "strip leftover vendor only under extra-disk dest: {bash}"
    );
    assert!(
        !bash.contains("rm -rf -- /mnt/hdd/projects/server/vendor"),
        "must not delete extra-disk vendor store: {bash}"
    );
    assert!(
        !bash.contains("rm -rf -- /root/surmount-server/vendor"),
        "{bash}"
    );
}

#[test]
fn missing_dir_is_not_a_vendor_store() {
    assert!(!has_vendor_nix_store(
        "/no-such-surmount-path-flake-vendor-store"
    ));
}
