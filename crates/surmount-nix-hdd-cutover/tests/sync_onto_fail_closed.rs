//! Sync-onto fail-closed contracts for the dedicated `/nix` provision tree.
//!
//! Fixtures only. Never rsync dest live `/nix`. Never format dest `/dev/sda`.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_nix_hdd_cutover::{db_sqlite_path, sync_onto_fail_closed};

const CURRENT_STORE: &str = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-nixos-system";
const ACTIVATABLE_STORE: &str = "/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-activatable";
const TOPLEVEL_STORE: &str = "/nix/store/cccccccccccccccccccccccccccccccc-toplevel";

fn scratch() -> PathBuf {
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!(
        "surmount-nix-ssd-sync-{}-{}",
        std::process::id(),
        n
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

fn store_rel(store_path: &str) -> &Path {
    Path::new(store_path)
        .strip_prefix("/nix/")
        .unwrap_or(Path::new(store_path))
}

fn write_db(new_nix: &Path) {
    fs::create_dir_all(db_sqlite_path(new_nix).parent().unwrap()).unwrap();
    fs::write(db_sqlite_path(new_nix), b"sqlite").unwrap();
}

fn write_store(new_nix: &Path, store_path: &str) {
    fs::create_dir_all(new_nix.join(store_rel(store_path))).unwrap();
}

fn write_gcroot(path: &Path, store_path: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    symlink(store_path, path).unwrap();
}

/// NixOS system profile layout: `nix` and optional `nix-env` under `system/sw/bin`.
/// Does not write `var/nix/profiles/default/bin/nix-env`.
fn write_nixos_system_sw(new_nix: &Path, with_nix_env: bool) {
    let nix_bin = new_nix.join("var/nix/profiles/system/sw/bin/nix");
    fs::create_dir_all(nix_bin.parent().unwrap()).unwrap();
    fs::write(&nix_bin, b"nix").unwrap();
    if with_nix_env {
        let nix_env = new_nix.join("var/nix/profiles/system/sw/bin/nix-env");
        fs::write(&nix_env, b"nix-env").unwrap();
    }
    let prev = new_nix.join("var/nix/profiles/system-1-link");
    fs::create_dir_all(prev.parent().unwrap()).unwrap();
    symlink(CURRENT_STORE, &prev).unwrap();
}

/// Rollback nix and optional nix-env under `system/sw/bin`. Does not write
/// `system-<N>-link`.
fn write_nixos_system_sw_bins(new_nix: &Path, with_nix_env: bool) {
    let nix_bin = new_nix.join("var/nix/profiles/system/sw/bin/nix");
    fs::create_dir_all(nix_bin.parent().unwrap()).unwrap();
    fs::write(&nix_bin, b"nix").unwrap();
    if with_nix_env {
        let nix_env = new_nix.join("var/nix/profiles/system/sw/bin/nix-env");
        fs::write(&nix_env, b"nix-env").unwrap();
    }
}

fn write_system_generation_link(new_nix: &Path, n: u32) {
    let prev = new_nix.join(format!("var/nix/profiles/system-{n}-link"));
    fs::create_dir_all(prev.parent().unwrap()).unwrap();
    symlink(CURRENT_STORE, &prev).unwrap();
}

fn write_rollback_nix(new_nix: &Path) {
    write_nixos_system_sw(new_nix, true);
}

struct Fixture {
    new_nix: PathBuf,
    current_system: PathBuf,
    activatable: PathBuf,
    toplevel: PathBuf,
}

fn fixture(activatable_on_tree: bool, rollback_nix: bool) -> Fixture {
    let root = scratch();
    let new_nix = root.join("nix-provision");
    write_db(&new_nix);
    write_store(&new_nix, CURRENT_STORE);
    let current_system = root.join("current-system");
    symlink(CURRENT_STORE, &current_system).unwrap();
    let activatable = root.join("surmount-2-activatable");
    write_gcroot(&activatable, ACTIVATABLE_STORE);
    if activatable_on_tree {
        write_store(&new_nix, ACTIVATABLE_STORE);
    }
    let toplevel = root.join("surmount-2-toplevel");
    write_gcroot(&toplevel, TOPLEVEL_STORE);
    write_store(&new_nix, TOPLEVEL_STORE);
    if rollback_nix {
        write_rollback_nix(&new_nix);
    }
    Fixture {
        new_nix,
        current_system,
        activatable,
        toplevel,
    }
}

#[test]
fn sync_fails_closed_when_activatable_missing_on_new_store() {
    let fx = fixture(false, true);
    match sync_onto_fail_closed(
        &fx.new_nix,
        &fx.current_system,
        &fx.activatable,
        &fx.toplevel,
        &[],
    ) {
        Ok(()) => panic!("sync-onto must fail closed when activatable is missing"),
        Err(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains("surmount-2-activatable") || msg.contains(ACTIVATABLE_STORE),
                "{msg}"
            );
        }
    }
}

#[test]
fn sync_fails_closed_when_rollback_nix_missing_on_new_store() {
    let fx = fixture(true, false);
    match sync_onto_fail_closed(
        &fx.new_nix,
        &fx.current_system,
        &fx.activatable,
        &fx.toplevel,
        &[],
    ) {
        Ok(()) => panic!("sync-onto must fail closed when rollback nix is missing"),
        Err(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains("rollback") && msg.contains("nix") || msg.contains("sw/bin/nix"),
                "{msg}"
            );
        }
    }
}

#[test]
fn sync_passes_nixos_system_sw_nix_env_without_default_profile() {
    let fx = fixture(true, false);
    write_nixos_system_sw(&fx.new_nix, true);
    assert!(
        !fx.new_nix
            .join("var/nix/profiles/default/bin/nix-env")
            .exists(),
        "fixture must not write default-profile nix-env"
    );
    sync_onto_fail_closed(
        &fx.new_nix,
        &fx.current_system,
        &fx.activatable,
        &fx.toplevel,
        &[],
    )
    .expect("NixOS system/sw nix-env must pass without default profile");
}

#[test]
fn sync_fails_closed_when_system_sw_nix_env_missing() {
    let fx = fixture(true, false);
    write_nixos_system_sw(&fx.new_nix, false);
    match sync_onto_fail_closed(
        &fx.new_nix,
        &fx.current_system,
        &fx.activatable,
        &fx.toplevel,
        &[],
    ) {
        Ok(()) => panic!("sync-onto must fail closed when system/sw nix-env is missing"),
        Err(e) => {
            let msg = e.to_string();
            assert!(msg.contains("missing nix-env"), "{msg}");
            assert!(msg.contains("system/sw/bin/nix-env"), "{msg}");
        }
    }
}

#[test]
fn sync_passes_when_system_8_through_11_links_exist_without_system_1_link() {
    let fx = fixture(true, false);
    write_nixos_system_sw_bins(&fx.new_nix, true);
    for n in 8..=11 {
        write_system_generation_link(&fx.new_nix, n);
    }
    assert!(
        fx.new_nix
            .join("var/nix/profiles/system-1-link")
            .symlink_metadata()
            .is_err(),
        "fixture must not write system-1-link"
    );
    for n in 8..=11 {
        assert!(
            fx.new_nix
                .join(format!("var/nix/profiles/system-{n}-link"))
                .symlink_metadata()
                .is_ok(),
            "fixture must write system-{n}-link"
        );
    }
    sync_onto_fail_closed(
        &fx.new_nix,
        &fx.current_system,
        &fx.activatable,
        &fx.toplevel,
        &[],
    )
    .expect("system-8 through system-11 without system-1-link must pass");
}

#[test]
fn sync_fails_closed_when_no_system_generation_link_exists() {
    let fx = fixture(true, false);
    write_nixos_system_sw_bins(&fx.new_nix, true);
    assert!(
        fx.new_nix
            .join("var/nix/profiles/system/sw/bin/nix")
            .is_file(),
        "fixture must write rollback nix"
    );
    assert!(
        fx.new_nix
            .join("var/nix/profiles/system/sw/bin/nix-env")
            .is_file(),
        "fixture must write nix-env"
    );
    assert!(
        fx.new_nix
            .join("var/nix/profiles/system-1-link")
            .symlink_metadata()
            .is_err(),
        "fixture must not write system-1-link"
    );
    match sync_onto_fail_closed(
        &fx.new_nix,
        &fx.current_system,
        &fx.activatable,
        &fx.toplevel,
        &[],
    ) {
        Ok(()) => panic!("sync-onto must fail closed when no system generation link exists"),
        Err(e) => {
            let msg = e.to_string();
            assert!(msg.contains("previous profile"), "{msg}");
        }
    }
}
