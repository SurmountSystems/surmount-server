//! Fail-closed cutover backing checks and `--require-path` parse.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_nix_hdd_cutover::{
    CUTOVER_PASS_LINE, Phase, cutover_fail_closed, db_sqlite_path, parse_args,
};

const CURRENT_STORE: &str = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-nixos-system";
const ACTIVATABLE_STORE: &str = "/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-activatable";
const TOPLEVEL_STORE: &str = "/nix/store/cccccccccccccccccccccccccccccccc-toplevel";
const REQUIRE_STORE: &str = "/nix/store/dddddddddddddddddddddddddddddddd-required";
const REQUIRE_MISSING: &str = "/nix/store/deadbeef-missing";

fn scratch() -> PathBuf {
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!(
        "surmount-nix-hdd-cutover-fail-closed-{}-{}",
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

fn write_db(hdd_nix: &Path) {
    fs::create_dir_all(db_sqlite_path(hdd_nix).parent().unwrap()).unwrap();
    fs::write(db_sqlite_path(hdd_nix), b"sqlite").unwrap();
}

fn write_store(hdd_nix: &Path, store_path: &str) {
    fs::create_dir_all(hdd_nix.join(store_rel(store_path))).unwrap();
}

fn write_gcroot(path: &Path, store_path: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    symlink(store_path, path).unwrap();
}

struct Fixture {
    hdd_nix: PathBuf,
    current_system: PathBuf,
    activatable: PathBuf,
    toplevel: PathBuf,
}

fn fixture_defaults(activatable_on_backing: bool) -> Fixture {
    let root = scratch();
    let hdd_nix = root.join("hdd-nix");
    write_db(&hdd_nix);
    write_store(&hdd_nix, CURRENT_STORE);
    let current_system = root.join("current-system");
    symlink(CURRENT_STORE, &current_system).unwrap();
    let activatable = root.join("surmount-2-activatable");
    write_gcroot(&activatable, ACTIVATABLE_STORE);
    if activatable_on_backing {
        write_store(&hdd_nix, ACTIVATABLE_STORE);
    }
    let toplevel = root.join("surmount-2-toplevel");
    write_gcroot(&toplevel, TOPLEVEL_STORE);
    write_store(&hdd_nix, TOPLEVEL_STORE);
    write_store(&hdd_nix, REQUIRE_STORE);
    Fixture {
        hdd_nix,
        current_system,
        activatable,
        toplevel,
    }
}

#[test]
fn cutover_fails_closed_when_activatable_missing_in_backing_store() {
    let fx = fixture_defaults(false);
    match cutover_fail_closed(
        &fx.hdd_nix,
        &fx.current_system,
        &fx.activatable,
        &fx.toplevel,
        &[],
    ) {
        Ok(line) => panic!("{line}"),
        Err(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains("surmount-2-activatable") || msg.contains(ACTIVATABLE_STORE),
                "{msg}"
            );
            assert!(!msg.contains("deploy then reboot"), "{msg}");
        }
    }
}

#[test]
fn cutover_fails_closed_when_require_path_missing() {
    let args = parse_args([
        "dest-nix-hdd-cutover",
        "sync-onto",
        "--require-path",
        REQUIRE_MISSING,
    ])
    .unwrap_or_else(|e| panic!("parse_args rejects extra argv: {e}"));
    assert_eq!(args.phase, Phase::SyncOnto);
    let fx = fixture_defaults(true);
    let require_paths = args.require_paths;
    match cutover_fail_closed(
        &fx.hdd_nix,
        &fx.current_system,
        &fx.activatable,
        &fx.toplevel,
        &require_paths,
    ) {
        Ok(line) => panic!("{line}"),
        Err(e) => {
            let msg = e.to_string();
            assert!(msg.contains(REQUIRE_MISSING), "{msg}");
            assert!(!msg.contains("deploy then reboot"), "{msg}");
        }
    }
}

#[test]
fn cutover_passes_when_all_required_paths_present() {
    let args = parse_args([
        "dest-nix-hdd-cutover",
        "sync-onto",
        "--require-path",
        REQUIRE_STORE,
    ])
    .unwrap_or_else(|e| panic!("parse_args rejects extra argv: {e}"));
    assert_eq!(args.phase, Phase::SyncOnto);
    let fx = fixture_defaults(true);
    let require_paths = args.require_paths;
    let line = cutover_fail_closed(
        &fx.hdd_nix,
        &fx.current_system,
        &fx.activatable,
        &fx.toplevel,
        &require_paths,
    )
    .expect("cutover must pass when backing paths exist");
    assert_eq!(line, CUTOVER_PASS_LINE);
}
