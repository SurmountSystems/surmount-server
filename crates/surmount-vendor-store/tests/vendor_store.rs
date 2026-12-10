//! Named contracts for vendor Nix-client preflight.
//! Horizon must not run these. Vendor builder:
//! `cargo test -p surmount-vendor-store`

use surmount_vendor_store::{
    VendorStoreError, vendor_store_from_env, vendor_store_ok, maintenance_checklist,
    path_flake_ref_ok,
};

#[test]
fn vendor_store_ok_refuses_nvme_default_nix_store() {
    assert_eq!(
        vendor_store_ok("/nix/store"),
        Err(VendorStoreError::NvmeDefaultStore)
    );
}

#[test]
fn vendor_store_ok_accepts_vendor_nix_store() {
    assert_eq!(
        vendor_store_ok("/mnt/hdd/projects/server/vendor/nix-store"),
        Ok(())
    );
}

#[test]
fn path_flake_ref_ok_refuses_vendor_checkout_path_flake() {
    assert_eq!(
        path_flake_ref_ok("path:/mnt/hdd/projects/server"),
        Err(VendorStoreError::VendorPathFlakeCopiesOntoNvme)
    );
}

#[test]
fn path_flake_ref_ok_accepts_github_flake_ref() {
    assert_eq!(path_flake_ref_ok("github:NixOS/nixpkgs"), Ok(()));
}

#[test]
fn vendor_store_ok_accepts_vendor_store_flag_form() {
    assert_eq!(
        vendor_store_ok("--store /mnt/hdd/projects/server/vendor/nix-store"),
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
fn vendor_store_ok_refuses_empty_store() {
    assert_eq!(
        vendor_store_ok(""),
        Err(VendorStoreError::EmptyStore)
    );
    assert_eq!(
        vendor_store_ok("   "),
        Err(VendorStoreError::EmptyStore)
    );
}

#[test]
fn vendor_store_from_env_refuses_none() {
    assert_eq!(
        vendor_store_from_env(None),
        Err(VendorStoreError::NixStoreUnset)
    );
}

#[test]
fn vendor_store_from_env_accepts_some_vendor_store() {
    assert_eq!(
        vendor_store_from_env(Some("/mnt/hdd/projects/server/vendor/nix-store")),
        Ok(())
    );
}

#[test]
fn vendor_store_ok_accepts_trailing_slash() {
    assert_eq!(
        vendor_store_ok("/mnt/hdd/projects/server/vendor/nix-store/"),
        Ok(())
    );
}

#[test]
fn vendor_store_ok_refuses_nvme_default_with_trailing_slash() {
    assert_eq!(
        vendor_store_ok("/nix/store/"),
        Err(VendorStoreError::NvmeDefaultStore)
    );
}

#[test]
fn path_flake_ref_ok_refuses_vendor_checkout_trailing_slash() {
    assert_eq!(
        path_flake_ref_ok("path:/mnt/hdd/projects/server/"),
        Err(VendorStoreError::VendorPathFlakeCopiesOntoNvme)
    );
}

#[test]
fn path_flake_ref_ok_refuses_vendor_checkout_without_path_prefix() {
    assert_eq!(
        path_flake_ref_ok("/mnt/hdd/projects/server"),
        Err(VendorStoreError::VendorPathFlakeCopiesOntoNvme)
    );
}

#[test]
fn path_flake_ref_ok_accepts_vendor_store_flag_form() {
    assert_eq!(
        path_flake_ref_ok("--store /mnt/hdd/projects/server/vendor/nix-store"),
        Ok(())
    );
}
