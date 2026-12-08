//! Occupancy COUNT over argv text for extra-disk `--store` Nix clients.
//! Horizon must not run these. Extra-disk builder:
//! `cargo test -p surmount-extra-disk-store --test occupancy_count`

use surmount_extra_disk_store::{
    EXTRA_DISK_NIX_STORE, EXTRA_DISK_NIX_STORE_URI, extra_disk_store_occupancy_count,
    extra_disk_store_ok,
};

const STORE_PATH_ARGV: &str =
    "nix --store /mnt/hdd/projects/server/vendor/nix-store build --keep-going";

const STORE_LOCAL_URI_ARGV: &str = "3635829 nix --store local:///mnt/hdd/projects/server/vendor/nix-store --option build-users-group  --extra-experimental-features nix-command flakes --option require-drop-supplementary-groups false --option ssl-cert-file /mnt/hdd/projects/server/.grok-scratch/ca-bundle.crt build --extra-experimental-features nix-command flakes --keep-going --no-link --print-out-paths --option max-jobs 32 --option cores 32 path:/mnt/hdd/projects/server/.grok-scratch/path-flake#nixosConfigurations.mail-vps.config.system.build.toplevel";

const PROBE_SELF_PATH: &str = "grep -- --store /mnt/hdd/projects/server/vendor/nix-store";

const PROBE_SELF_LOCAL_URI: &str =
    "grep -- --store local:///mnt/hdd/projects/server/vendor/nix-store";

const PROBE_SELF_PGREP: &str = "pgrep -af -- --store /mnt/hdd/projects/server/vendor/nix-store";

const PATH_FLAKE_WITHOUT_STORE: &str = "nix build path:/mnt/hdd/projects/server";

const NVME_STORE_ONLY: &str = "nix --store /nix/store build foo";

const NVME_GC: &str = "2808569 nix-store --gc";

const NIX_DAEMON: &str = "3049524 nix-daemon --daemon";

#[test]
fn occupancy_count_is_at_least_one_for_extra_disk_store_path_argv() {
    assert!(
        extra_disk_store_occupancy_count(STORE_PATH_ARGV) >= 1,
        "COUNT must be >=1 for --store extra-disk path argv"
    );
}

#[test]
fn occupancy_count_is_at_least_one_for_extra_disk_store_local_uri_argv() {
    assert!(
        !STORE_LOCAL_URI_ARGV.contains("--store /mnt/hdd/projects/server/vendor/nix-store"),
        "live extra-disk argv uses local://, not the path --store substring"
    );
    assert!(
        extra_disk_store_occupancy_count(STORE_LOCAL_URI_ARGV) >= 1,
        "COUNT must be >=1 for --store local:// extra-disk argv"
    );
}

#[test]
fn occupancy_count_is_zero_for_occupancy_probe_self() {
    assert_eq!(extra_disk_store_occupancy_count(PROBE_SELF_PATH), 0);
    assert_eq!(extra_disk_store_occupancy_count(PROBE_SELF_LOCAL_URI), 0);
    assert_eq!(extra_disk_store_occupancy_count(PROBE_SELF_PGREP), 0);
}

#[test]
fn occupancy_count_is_zero_for_path_flake_without_extra_disk_store() {
    assert_eq!(
        extra_disk_store_occupancy_count(PATH_FLAKE_WITHOUT_STORE),
        0
    );
}

#[test]
fn occupancy_count_is_zero_for_nvme_default_store_only() {
    assert_eq!(extra_disk_store_occupancy_count(NVME_STORE_ONLY), 0);
    assert_eq!(extra_disk_store_occupancy_count(NVME_GC), 0);
    assert_eq!(extra_disk_store_occupancy_count(NIX_DAEMON), 0);
}

#[test]
fn occupancy_count_matches_both_store_argv_forms_in_pgrep_text() {
    let text = format!("{NVME_GC}\n{NIX_DAEMON}\n{STORE_LOCAL_URI_ARGV}\n{PROBE_SELF_PATH}\n");
    assert_eq!(extra_disk_store_occupancy_count(&text), 1);
    let both = format!("{STORE_PATH_ARGV}\n{STORE_LOCAL_URI_ARGV}\n");
    assert!(extra_disk_store_occupancy_count(&both) >= 1);
}

#[test]
fn extra_disk_store_ok_accepts_path_and_local_uri_store() {
    assert_eq!(extra_disk_store_ok(EXTRA_DISK_NIX_STORE), Ok(()));
    assert_eq!(extra_disk_store_ok(EXTRA_DISK_NIX_STORE_URI), Ok(()));
    assert_eq!(
        extra_disk_store_ok("--store /mnt/hdd/projects/server/vendor/nix-store"),
        Ok(())
    );
    assert_eq!(
        extra_disk_store_ok("--store local:///mnt/hdd/projects/server/vendor/nix-store"),
        Ok(())
    );
}
