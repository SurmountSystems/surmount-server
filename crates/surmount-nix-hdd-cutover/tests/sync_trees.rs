//! sync-trees home/var rsync argv, var excludes, tmp mode 01777, secrets modes.
//!
//! Fixtures only. Never rsync dest live `/home`, `/var`, `/nix`.

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use surmount_nix_hdd_cutover::{
    HOME_PROVISION_MOUNT, Phase, PoolKind, VAR_PROVISION_MOUNT, argv_has_rbind, harden_secrets,
    parse_args, set_tmp_mode, sync_trees_mount_allowed, sync_trees_rsync_argv,
};

fn scratch() -> PathBuf {
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let p = std::env::temp_dir().join(format!(
        "surmount-ssd-pool-sync-trees-{}-{}",
        std::process::id(),
        n
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

fn assert_rsync_flags(argv: &[String]) {
    assert_eq!(argv[0], "rsync");
    assert!(argv.contains(&"-aHAX".into()), "{argv:?}");
    assert!(argv.contains(&"--numeric-ids".into()), "{argv:?}");
    assert!(argv.contains(&"--one-file-system".into()), "{argv:?}");
    assert!(!argv_has_rbind(argv));
}

#[test]
fn sync_trees_home_rsync_args_and_paths() {
    let batches = sync_trees_rsync_argv(PoolKind::Home, Path::new(HOME_PROVISION_MOUNT)).unwrap();
    assert_eq!(batches.len(), 2, "{batches:?}");
    assert_rsync_flags(&batches[0]);
    assert!(batches[0].contains(&"/home/".into()), "{:?}", batches[0]);
    assert!(
        batches[0].contains(&format!("{HOME_PROVISION_MOUNT}/home/")),
        "{:?}",
        batches[0]
    );
    assert_rsync_flags(&batches[1]);
    assert!(batches[1].contains(&"/srv/".into()), "{:?}", batches[1]);
    assert!(
        batches[1].contains(&format!("{HOME_PROVISION_MOUNT}/srv/")),
        "{:?}",
        batches[1]
    );
}

#[test]
fn sync_trees_var_excludes_run_and_lock() {
    let batches = sync_trees_rsync_argv(PoolKind::Var, Path::new(VAR_PROVISION_MOUNT)).unwrap();
    assert_eq!(batches.len(), 2, "{batches:?}");
    let var_argv = &batches[0];
    assert_rsync_flags(var_argv);
    assert!(var_argv.contains(&"/var/".into()), "{var_argv:?}");
    assert!(
        var_argv.contains(&format!("{VAR_PROVISION_MOUNT}/var/")),
        "{var_argv:?}"
    );
    assert!(var_argv.contains(&"--exclude".into()), "{var_argv:?}");
    assert!(var_argv.contains(&"/run".into()), "{var_argv:?}");
    assert!(var_argv.contains(&"/lock".into()), "{var_argv:?}");
    let tmp_argv = &batches[1];
    assert_rsync_flags(tmp_argv);
    assert!(tmp_argv.contains(&"/tmp/".into()), "{tmp_argv:?}");
    assert!(
        tmp_argv.contains(&format!("{VAR_PROVISION_MOUNT}/tmp/")),
        "{tmp_argv:?}"
    );
}

#[test]
fn sync_trees_tmp_mode_01777() {
    let root = scratch();
    let tmp = root.join("tmp");
    fs::create_dir_all(&tmp).unwrap();
    set_tmp_mode(&root).unwrap();
    let mode = fs::metadata(&tmp).unwrap().permissions().mode() & 0o7777;
    assert_eq!(mode, 0o1777, "tmp mode {mode:o}");
}

#[test]
fn sync_trees_secrets_dir_0700_files_0400_if_present() {
    let root = scratch();
    let secrets = root.join("var/lib/surmount/secrets");
    fs::create_dir_all(&secrets).unwrap();
    let key = secrets.join("builder.sec");
    fs::write(&key, b"not-a-real-secret").unwrap();
    symlink("/nowhere", secrets.join("link")).unwrap();
    harden_secrets(&root).unwrap();
    let dir_mode = fs::metadata(&secrets).unwrap().permissions().mode() & 0o777;
    assert_eq!(dir_mode, 0o700, "secrets dir {dir_mode:o}");
    let file_mode = fs::metadata(&key).unwrap().permissions().mode() & 0o777;
    assert_eq!(file_mode, 0o400, "secrets file {file_mode:o}");
}

#[test]
fn sync_trees_mount_not_root_or_hdd_nix() {
    assert!(sync_trees_mount_allowed(Path::new("/")).is_err());
    assert!(sync_trees_mount_allowed(Path::new("/mnt/hdd/nix")).is_err());
    assert!(sync_trees_mount_allowed(Path::new("/mnt/hdd/nix/store")).is_err());
    sync_trees_mount_allowed(Path::new(HOME_PROVISION_MOUNT)).unwrap();
    sync_trees_mount_allowed(Path::new(VAR_PROVISION_MOUNT)).unwrap();
}

#[test]
fn parse_sync_trees_pool_and_default_mount() {
    let home = parse_args(["dest-nix-hdd-cutover", "sync-trees", "--pool", "home"]).unwrap();
    assert_eq!(home.phase, Phase::SyncTrees);
    assert_eq!(home.pool, Some(PoolKind::Home));
    assert_eq!(home.mount, PathBuf::from(HOME_PROVISION_MOUNT));
    let var = parse_args(["dest-nix-hdd-cutover", "sync-trees", "--pool", "var"]).unwrap();
    assert_eq!(var.phase, Phase::SyncTrees);
    assert_eq!(var.pool, Some(PoolKind::Var));
    assert_eq!(var.mount, PathBuf::from(VAR_PROVISION_MOUNT));
    assert!(parse_args(["dest-nix-hdd-cutover", "sync-trees"]).is_err());
    assert!(
        parse_args([
            "dest-nix-hdd-cutover",
            "sync-trees",
            "--pool",
            "home",
            "--mount",
            "/mnt/hdd/nix"
        ])
        .is_err()
    );
}
