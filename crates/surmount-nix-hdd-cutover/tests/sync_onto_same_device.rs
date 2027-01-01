//! Same-directory skip for dest `sync-onto` rsync.
//!
//! Fixtures only. Never rsync dest live `/nix`. Never format dest disks.
//! The recording `ArgvRunner` never execs rsync.

use std::fs;
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_nix_hdd_cutover::{ArgvRunner, Error, db_sqlite_path, rsync_onto_argv, run_sync_onto};

const CURRENT_STORE: &str = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-nixos-system";
const ACTIVATABLE_STORE: &str = "/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-activatable";
const TOPLEVEL_STORE: &str = "/nix/store/cccccccccccccccccccccccccccccccc-toplevel";

fn scratch() -> PathBuf {
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!(
        "surmount-nix-ssd-same-dev-{}-{}",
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

fn write_nixos_system_sw(new_nix: &Path) {
    let nix_bin = new_nix.join("var/nix/profiles/system/sw/bin/nix");
    fs::create_dir_all(nix_bin.parent().unwrap()).unwrap();
    fs::write(&nix_bin, b"nix").unwrap();
    let nix_env = new_nix.join("var/nix/profiles/system/sw/bin/nix-env");
    fs::write(&nix_env, b"nix-env").unwrap();
    let prev = new_nix.join("var/nix/profiles/system-1-link");
    fs::create_dir_all(prev.parent().unwrap()).unwrap();
    symlink(CURRENT_STORE, &prev).unwrap();
}

struct Fixture {
    root: PathBuf,
    new_nix: PathBuf,
    current_system: PathBuf,
    activatable: PathBuf,
    toplevel: PathBuf,
}

fn fixture() -> Fixture {
    let root = scratch();
    let new_nix = root.join("nix-provision");
    write_db(&new_nix);
    write_store(&new_nix, CURRENT_STORE);
    write_store(&new_nix, ACTIVATABLE_STORE);
    write_store(&new_nix, TOPLEVEL_STORE);
    write_nixos_system_sw(&new_nix);
    let current_system = root.join("current-system");
    symlink(CURRENT_STORE, &current_system).unwrap();
    let activatable = root.join("surmount-2-activatable");
    write_gcroot(&activatable, ACTIVATABLE_STORE);
    let toplevel = root.join("surmount-2-toplevel");
    write_gcroot(&toplevel, TOPLEVEL_STORE);
    Fixture {
        root,
        new_nix,
        current_system,
        activatable,
        toplevel,
    }
}

#[derive(Default)]
struct RecordingRunner {
    calls: Vec<Vec<String>>,
}

impl ArgvRunner for RecordingRunner {
    fn run_argv(&mut self, argv: &[String]) -> Result<(), Error> {
        self.calls.push(argv.to_vec());
        Ok(())
    }
}

fn run_recorded(
    runner: &mut RecordingRunner,
    src: &Path,
    mount: &Path,
    fx: &Fixture,
) -> Result<(), Error> {
    run_sync_onto(
        runner,
        src,
        mount,
        &fx.current_system,
        &fx.activatable,
        &fx.toplevel,
        &[],
    )
}

#[test]
fn sync_skips_rsync_when_source_and_destination_are_same_directory() {
    let fx = fixture();
    let mut same = RecordingRunner::default();
    run_recorded(&mut same, &fx.new_nix, &fx.new_nix, &fx)
        .expect("fail-closed fixtures must pass after skip");
    assert!(
        same.calls.is_empty(),
        "same directory must skip rsync, recorded {:?}",
        same.calls
    );

    let alias = fx.root.join("nix-provision-alias");
    symlink(&fx.new_nix, &alias).unwrap();
    let mut via_alias = RecordingRunner::default();
    run_recorded(&mut via_alias, &alias, &fx.new_nix, &fx)
        .expect("symlink alias fail-closed fixtures must pass after skip");
    assert!(
        via_alias.calls.is_empty(),
        "symlink alias must skip rsync, recorded {:?}",
        via_alias.calls
    );
}

#[test]
fn sync_runs_rsync_when_source_and_destination_differ() {
    let fx = fixture();
    let src = fx.root.join("other-src");
    fs::create_dir_all(&src).unwrap();
    let src_meta = fs::metadata(&src).unwrap();
    let mount_meta = fs::metadata(&fx.new_nix).unwrap();
    assert_eq!(
        src_meta.dev(),
        mount_meta.dev(),
        "siblings must share a device"
    );
    assert_ne!(
        src_meta.ino(),
        mount_meta.ino(),
        "siblings must be different inodes"
    );

    let mut rec = RecordingRunner::default();
    run_recorded(&mut rec, &src, &fx.new_nix, &fx)
        .expect("fail-closed fixtures must pass after rsync argv is recorded");
    let expected = rsync_onto_argv(&fx.new_nix).expect("mount is allowed");
    assert_eq!(
        rec.calls,
        vec![expected],
        "different directories must record exactly rsync_onto_argv(mount)"
    );
}
