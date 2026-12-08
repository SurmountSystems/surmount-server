//! Named contracts for extra-disk Nix-client preflight.
//! Horizon must not run these. Extra-disk builder:
//! `cargo test -p surmount-extra-disk-store`

use surmount_extra_disk_store::{
    ExtraDiskStoreError, extra_disk_store_from_env, extra_disk_store_ok, maintenance_checklist,
    path_flake_ref_ok,
};

#[test]
fn extra_disk_store_ok_refuses_nvme_default_nix_store() {
    assert_eq!(
        extra_disk_store_ok("/nix/store"),
        Err(ExtraDiskStoreError::NvmeDefaultStore)
    );
}

#[test]
fn extra_disk_store_ok_accepts_extra_disk_vendor_nix_store() {
    assert_eq!(
        extra_disk_store_ok("/mnt/hdd/projects/server/vendor/nix-store"),
        Ok(())
    );
}

#[test]
fn path_flake_ref_ok_refuses_extra_disk_checkout_path_flake() {
    assert_eq!(
        path_flake_ref_ok("path:/mnt/hdd/projects/server"),
        Err(ExtraDiskStoreError::ExtraDiskPathFlakeCopiesOntoNvme)
    );
}

#[test]
fn path_flake_ref_ok_accepts_github_flake_ref() {
    assert_eq!(path_flake_ref_ok("github:NixOS/nixpkgs"), Ok(()));
}

#[test]
fn extra_disk_store_ok_accepts_extra_disk_store_flag_form() {
    assert_eq!(
        extra_disk_store_ok("--store /mnt/hdd/projects/server/vendor/nix-store"),
        Ok(())
    );
}

#[test]
fn maintenance_checklist_names_rustc_1_100_1_and_inner_nix_2_36_0() {
    let pins = maintenance_checklist();
    assert_eq!(pins.rustc, "1.100.1");
    assert_eq!(pins.inner_nix, "2.36.0");
    assert_eq!(
        pins.nixpkgs_rust_rev,
        "90fcc98f209dfeaaa598e945beb07f767fb5a383"
    );
}

#[test]
fn extra_disk_store_ok_refuses_empty_store() {
    assert_eq!(
        extra_disk_store_ok(""),
        Err(ExtraDiskStoreError::EmptyStore)
    );
    assert_eq!(
        extra_disk_store_ok("   "),
        Err(ExtraDiskStoreError::EmptyStore)
    );
}

#[test]
fn extra_disk_store_from_env_refuses_none() {
    assert_eq!(
        extra_disk_store_from_env(None),
        Err(ExtraDiskStoreError::NixStoreUnset)
    );
}

#[test]
fn extra_disk_store_from_env_accepts_some_extra_disk_store() {
    assert_eq!(
        extra_disk_store_from_env(Some("/mnt/hdd/projects/server/vendor/nix-store")),
        Ok(())
    );
}

#[test]
fn extra_disk_store_ok_accepts_trailing_slash() {
    assert_eq!(
        extra_disk_store_ok("/mnt/hdd/projects/server/vendor/nix-store/"),
        Ok(())
    );
}

#[test]
fn extra_disk_store_ok_refuses_nvme_default_with_trailing_slash() {
    assert_eq!(
        extra_disk_store_ok("/nix/store/"),
        Err(ExtraDiskStoreError::NvmeDefaultStore)
    );
}

#[test]
fn path_flake_ref_ok_refuses_extra_disk_checkout_trailing_slash() {
    assert_eq!(
        path_flake_ref_ok("path:/mnt/hdd/projects/server/"),
        Err(ExtraDiskStoreError::ExtraDiskPathFlakeCopiesOntoNvme)
    );
}

#[test]
fn path_flake_ref_ok_refuses_extra_disk_checkout_without_path_prefix() {
    assert_eq!(
        path_flake_ref_ok("/mnt/hdd/projects/server"),
        Err(ExtraDiskStoreError::ExtraDiskPathFlakeCopiesOntoNvme)
    );
}

#[test]
fn path_flake_ref_ok_accepts_extra_disk_store_flag_form() {
    assert_eq!(
        path_flake_ref_ok("--store /mnt/hdd/projects/server/vendor/nix-store"),
        Ok(())
    );
}
