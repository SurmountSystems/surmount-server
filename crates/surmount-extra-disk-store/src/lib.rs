//! Preflight for extra-disk Nix clients.
//!
//! This pass refuses the NVMe default store `/nix/store`. The allowed store
//! is `/mnt/hdd/projects/server/vendor/nix-store`. A `path:` flake of the
//! extra-disk checkout copies `vendor/nix-store` onto NVMe (WIDTH_EVAL).
//! Occupancy COUNT over argv text matches `--store` extra-disk as a path or
//! as `local://`.

mod occupancy;

pub use occupancy::{argv_is_extra_disk_store_client, extra_disk_store_occupancy_count};

/// Extra-disk vendored Nix store for this pass.
pub const EXTRA_DISK_NIX_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";

/// Extra-disk vendored Nix store as a `local://` URI. Same store as [`EXTRA_DISK_NIX_STORE`].
pub const EXTRA_DISK_NIX_STORE_URI: &str = "local:///mnt/hdd/projects/server/vendor/nix-store";

/// NVMe default store. Refused for this pass.
pub const NVME_DEFAULT_NIX_STORE: &str = "/nix/store";

/// Extra-disk checkout. A `path:` flake of this tree copies vendor/nix-store onto NVMe.
pub const EXTRA_DISK_CHECKOUT: &str = "/mnt/hdd/projects/server";

/// rustc pin named by [`maintenance_checklist`]. Pure string. Not a rustc invoke.
pub const RUSTC_PIN: &str = "1.100.1";

/// Inner nix pin named by [`maintenance_checklist`]. Pure string. Not a nix invoke.
pub const INNER_NIX_PIN: &str = "2.36.0";

/// nixpkgs-rust rev that prints rustc 1.100.1.
pub const NIXPKGS_RUST_REV: &str = "90fcc98f209dfeaaa598e945beb07f767fb5a383";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtraDiskStoreError {
    EmptyStore,
    NixStoreUnset,
    NvmeDefaultStore,
    NotExtraDiskStore,
    ExtraDiskPathFlakeCopiesOntoNvme,
}

impl std::fmt::Display for ExtraDiskStoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyStore => f.write_str("extra-disk store path is empty"),
            Self::NixStoreUnset => f.write_str("NIX_STORE is unset"),
            Self::NvmeDefaultStore => {
                f.write_str("NVMe default store /nix/store is refused for this pass")
            }
            Self::NotExtraDiskStore => f.write_str(
                "store is not /mnt/hdd/projects/server/vendor/nix-store",
            ),
            Self::ExtraDiskPathFlakeCopiesOntoNvme => f.write_str(
                "path flake of /mnt/hdd/projects/server copies extra-disk vendor/nix-store onto NVMe",
            ),
        }
    }
}

impl std::error::Error for ExtraDiskStoreError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaintenancePins {
    pub rustc: &'static str,
    pub inner_nix: &'static str,
    pub nixpkgs_rust_rev: &'static str,
}

/// rustc `1.100.1` and inner nix `2.36.0` as named strings. No rustc on horizon.
pub fn maintenance_checklist() -> MaintenancePins {
    MaintenancePins {
        rustc: RUSTC_PIN,
        inner_nix: INNER_NIX_PIN,
        nixpkgs_rust_rev: NIXPKGS_RUST_REV,
    }
}

fn normalize_store_path(store: &str) -> &str {
    let trimmed = store.trim();
    let rest = if let Some(after) = trimmed.strip_prefix("--store") {
        let after = after.trim_start();
        after.strip_prefix('=').unwrap_or(after).trim()
    } else {
        trimmed
    };
    // Live extra-disk nix uses `local:///mnt/hdd/.../vendor/nix-store`.
    let rest = rest.strip_prefix("local://").unwrap_or(rest).trim();
    rest.trim_end_matches('/')
}

/// Allow only the extra-disk vendor store. Refuse NVMe `/nix/store` and empty.
pub fn extra_disk_store_ok(store: &str) -> Result<(), ExtraDiskStoreError> {
    let normalized = normalize_store_path(store);
    if normalized.is_empty() {
        return Err(ExtraDiskStoreError::EmptyStore);
    }
    if normalized == NVME_DEFAULT_NIX_STORE {
        return Err(ExtraDiskStoreError::NvmeDefaultStore);
    }
    if normalized == EXTRA_DISK_NIX_STORE {
        return Ok(());
    }
    Err(ExtraDiskStoreError::NotExtraDiskStore)
}

/// `NIX_STORE` unset is `None`. Tests pass `Some`/`None`; they do not read process env.
pub fn extra_disk_store_from_env(nix_store: Option<&str>) -> Result<(), ExtraDiskStoreError> {
    match nix_store {
        None => Err(ExtraDiskStoreError::NixStoreUnset),
        Some(store) => extra_disk_store_ok(store),
    }
}

fn extra_disk_checkout_path_flake(flake_ref: &str) -> bool {
    let trimmed = flake_ref.trim();
    let rest = trimmed.strip_prefix("path:").unwrap_or(trimmed);
    let dir = rest.split_once('#').map(|(dir, _)| dir).unwrap_or(rest);
    dir.trim().trim_end_matches('/') == EXTRA_DISK_CHECKOUT
}

/// Refuse `path:` of the extra-disk checkout. WIDTH_EVAL copies vendor/nix-store onto NVMe.
pub fn path_flake_ref_ok(flake_ref: &str) -> Result<(), ExtraDiskStoreError> {
    if extra_disk_checkout_path_flake(flake_ref) {
        return Err(ExtraDiskStoreError::ExtraDiskPathFlakeCopiesOntoNvme);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
