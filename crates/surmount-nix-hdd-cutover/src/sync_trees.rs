//! Plan rsync batches for dest home+srv and var+tmp SSD pools.
//!
//! Tests never rsync dest live `/home`, `/var`, or `/nix`. Live
//! `sync-trees` refuses `--mount` of `/` and anything under `/mnt/hdd/nix`.

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink_metadata};
use std::path::Path;

use super::Error;

pub const HOME_PROVISION_MOUNT: &str = "/mnt/home-provision";
pub const VAR_PROVISION_MOUNT: &str = "/mnt/var-provision";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoolKind {
    Home,
    Var,
}

pub fn parse_pool_kind(raw: &str) -> Result<PoolKind, Error> {
    match raw {
        "home" => Ok(PoolKind::Home),
        "var" => Ok(PoolKind::Var),
        other => Err(Error::msg(format!(
            "sync-trees --pool must be home or var, got {other}"
        ))),
    }
}

pub fn default_mount_for_pool(pool: PoolKind) -> &'static str {
    match pool {
        PoolKind::Home => HOME_PROVISION_MOUNT,
        PoolKind::Var => VAR_PROVISION_MOUNT,
    }
}

/// Never `/`. Never under `/mnt/hdd/nix`.
pub fn sync_trees_mount_allowed(mount: &Path) -> Result<(), Error> {
    let s = mount.to_string_lossy();
    if s == "/mnt/hdd/nix" || s.starts_with("/mnt/hdd/nix/") {
        return Err(Error::msg(
            "sync-trees --mount must not be under /mnt/hdd/nix",
        ));
    }
    if s.is_empty() || mount == Path::new("/") {
        return Err(Error::msg(
            "sync-trees --mount is required and must not be /",
        ));
    }
    Ok(())
}

fn dest_dir(mount: &Path, rel: &str) -> String {
    let m = mount.to_string_lossy();
    let m = m.trim_end_matches('/');
    format!("{m}/{rel}/")
}

fn rsync_prefix() -> Vec<String> {
    vec![
        "rsync".into(),
        "-aHAX".into(),
        "--numeric-ids".into(),
        "--one-file-system".into(),
    ]
}

/// Home: `/home/` then `/srv/`. Var: `/var/` excluding `/run` and `/lock`,
/// then `/tmp/`. Incremental re-sync is the same argv.
pub fn sync_trees_rsync_argv(pool: PoolKind, mount: &Path) -> Result<Vec<Vec<String>>, Error> {
    sync_trees_mount_allowed(mount)?;
    match pool {
        PoolKind::Home => {
            let mut home = rsync_prefix();
            home.push("/home/".into());
            home.push(dest_dir(mount, "home"));
            let mut srv = rsync_prefix();
            srv.push("/srv/".into());
            srv.push(dest_dir(mount, "srv"));
            Ok(vec![home, srv])
        }
        PoolKind::Var => {
            let mut var = rsync_prefix();
            var.push("--exclude".into());
            var.push("/run".into());
            var.push("--exclude".into());
            var.push("/lock".into());
            var.push("/var/".into());
            var.push(dest_dir(mount, "var"));
            let mut tmp = rsync_prefix();
            tmp.push("/tmp/".into());
            tmp.push(dest_dir(mount, "tmp"));
            Ok(vec![var, tmp])
        }
    }
}

/// Sticky `01777` on `$mount/tmp`.
pub fn set_tmp_mode(mount: &Path) -> Result<(), Error> {
    let tmp = mount.join("tmp");
    let meta =
        fs::metadata(&tmp).map_err(|e| Error::msg(format!("stat {}: {e}", tmp.display())))?;
    let mut perms = meta.permissions();
    perms.set_mode(0o1777);
    fs::set_permissions(&tmp, perms)
        .map_err(|e| Error::msg(format!("chmod 01777 {}: {e}", tmp.display())))?;
    Ok(())
}

/// If `$mount/var/lib/surmount/secrets` exists, directory `0700`, files `0400`.
/// Dangling symlinks are left alone.
pub fn harden_secrets(mount: &Path) -> Result<(), Error> {
    let secrets = mount.join("var/lib/surmount/secrets");
    if !secrets.exists() {
        return Ok(());
    }
    let meta = fs::metadata(&secrets)
        .map_err(|e| Error::msg(format!("stat {}: {e}", secrets.display())))?;
    let mut dir_perms = meta.permissions();
    dir_perms.set_mode(0o700);
    fs::set_permissions(&secrets, dir_perms)
        .map_err(|e| Error::msg(format!("chmod 0700 {}: {e}", secrets.display())))?;
    let rd = fs::read_dir(&secrets)
        .map_err(|e| Error::msg(format!("read {}: {e}", secrets.display())))?;
    for ent in rd {
        let ent = ent.map_err(|e| Error::msg(format!("read {}: {e}", secrets.display())))?;
        let p = ent.path();
        let st =
            symlink_metadata(&p).map_err(|e| Error::msg(format!("lstat {}: {e}", p.display())))?;
        if !st.file_type().is_file() {
            continue;
        }
        let mut file_perms = st.permissions();
        file_perms.set_mode(0o400);
        fs::set_permissions(&p, file_perms)
            .map_err(|e| Error::msg(format!("chmod 0400 {}: {e}", p.display())))?;
    }
    Ok(())
}

pub fn run_sync_trees(pool: PoolKind, mount: &Path) -> Result<(), Error> {
    for argv in sync_trees_rsync_argv(pool, mount)? {
        super::run_argv(&argv)?;
    }
    if pool == PoolKind::Var {
        set_tmp_mode(mount)?;
    }
    harden_secrets(mount)?;
    Ok(())
}
