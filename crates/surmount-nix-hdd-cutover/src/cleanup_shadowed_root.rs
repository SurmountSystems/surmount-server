//! Delete leftover `/nix` `/home` `/srv` `/var` `/tmp` on dest root sdf2.
//!
//! Bind the live `/` UUID at a tmp mount. Do not steal `st_dev_guard`
//! (cleanup-hdd-nix still owns tmp/nix vs tmp root vs live `/nix`).
//! Tests never bind-mount dest live `/` and never delete dest `/nix`
//! or dest `/home`.

use std::fs;
use std::os::unix::fs::symlink_metadata;
use std::path::Path;

use super::{Error, HDD_ROOT, LIVE_NIX, mounts_fields, st_dev_of};

/// Live dest `/` UUID (sdf2). Not dest `/mnt/hdd`. Not dest `/nix`.
pub const LIVE_ROOT_UUID: &str = "f45380d0-1df1-4f67-beb6-0e92411f24a3";
pub const SHADOWED_ROOT_BIND: &str = "/mnt/hdd/shadowed-root-bind";

const SHADOWED_DIRS: [&str; 5] = ["nix", "home", "srv", "var", "tmp"];

/// Refuse unless live `/nix` differs from root, live `/home` (when mounted
/// from the pool) differs from root, and live `/var` differs from root.
pub fn shadowed_root_st_dev_guard(
    live_nix_dev: u64,
    live_home_dev: Option<u64>,
    live_var_dev: u64,
    root_dev: u64,
) -> Result<(), Error> {
    if live_nix_dev == root_dev {
        return Err(Error::msg(
            "refuse cleanup-shadowed-root: live /nix st_dev must differ from root",
        ));
    }
    if let Some(home_dev) = live_home_dev
        && home_dev == root_dev
    {
        return Err(Error::msg(
            "refuse cleanup-shadowed-root: live /home st_dev must differ from root",
        ));
    }
    if live_var_dev == root_dev {
        return Err(Error::msg(
            "refuse cleanup-shadowed-root: live /var st_dev must differ from root",
        ));
    }
    Ok(())
}

/// Mount the live `/` UUID at `tmp`. Never `--rbind`. Never bind `/`.
pub fn shadowed_root_bind_argv(uuid: &str, tmp: &Path) -> Result<Vec<String>, Error> {
    if uuid.is_empty() || uuid.contains('\0') {
        return Err(Error::msg("cleanup-shadowed-root UUID missing"));
    }
    if tmp == Path::new("/") || tmp == Path::new(LIVE_NIX) {
        return Err(Error::msg(
            "cleanup-shadowed-root bind tmp must not be / or /nix",
        ));
    }
    let tmp_s = tmp.to_string_lossy();
    if tmp_s == HDD_ROOT || !tmp.starts_with(HDD_ROOT) {
        return Err(Error::msg(format!(
            "cleanup-shadowed-root bind tmp must be under {HDD_ROOT} and not {HDD_ROOT}: {}",
            tmp.display()
        )));
    }
    Ok(vec![
        "mount".into(),
        format!("/dev/disk/by-uuid/{uuid}"),
        tmp.to_string_lossy().into_owned(),
    ])
}

/// Delete leftover contents of `/nix` `/home` `/srv` `/var` `/tmp` on the
/// sdf2 bind. Keep the empty mountpoint directories.
pub fn delete_shadowed_contents(bind: &Path) -> Result<(), Error> {
    for name in SHADOWED_DIRS {
        let dir = bind.join(name);
        if !dir.exists() {
            fs::create_dir_all(&dir)
                .map_err(|e| Error::msg(format!("mkdir {}: {e}", dir.display())))?;
            continue;
        }
        let st = symlink_metadata(&dir)
            .map_err(|e| Error::msg(format!("lstat {}: {e}", dir.display())))?;
        if !st.file_type().is_dir() {
            return Err(Error::msg(format!(
                "cleanup-shadowed-root: {} is not a directory",
                dir.display()
            )));
        }
        let rd =
            fs::read_dir(&dir).map_err(|e| Error::msg(format!("read {}: {e}", dir.display())))?;
        for ent in rd {
            let ent = ent.map_err(|e| Error::msg(format!("read {}: {e}", dir.display())))?;
            let p = ent.path();
            let child = symlink_metadata(&p)
                .map_err(|e| Error::msg(format!("lstat {}: {e}", p.display())))?;
            if child.file_type().is_dir() {
                fs::remove_dir_all(&p)
                    .map_err(|e| Error::msg(format!("rm -r {}: {e}", p.display())))?;
            } else {
                fs::remove_file(&p).map_err(|e| Error::msg(format!("rm {}: {e}", p.display())))?;
            }
        }
    }
    Ok(())
}

fn live_home_dev_if_mounted(mounts: &str) -> Result<Option<u64>, Error> {
    if mounts_fields(mounts, "/home").is_none() {
        return Ok(None);
    }
    let dev = st_dev_of(Path::new("/home")).map_err(|e| Error::msg(format!("stat /home: {e}")))?;
    Ok(Some(dev))
}

/// Live `cleanup-shadowed-root`. Tests never call this.
pub fn run_cleanup_shadowed_root() -> Result<(), Error> {
    let mounts = fs::read_to_string("/proc/self/mounts")
        .map_err(|e| Error::msg(format!("/proc/self/mounts: {e}")))?;
    let live_nix_dev =
        st_dev_of(Path::new(LIVE_NIX)).map_err(|e| Error::msg(format!("stat {LIVE_NIX}: {e}")))?;
    let live_var_dev =
        st_dev_of(Path::new("/var")).map_err(|e| Error::msg(format!("stat /var: {e}")))?;
    let root_dev = st_dev_of(Path::new("/")).map_err(|e| Error::msg(format!("stat /: {e}")))?;
    let live_home_dev = live_home_dev_if_mounted(&mounts)?;
    shadowed_root_st_dev_guard(live_nix_dev, live_home_dev, live_var_dev, root_dev)?;
    let tmp = Path::new(SHADOWED_ROOT_BIND);
    fs::create_dir_all(tmp).map_err(|e| Error::msg(format!("mkdir {}: {e}", tmp.display())))?;
    let argv = shadowed_root_bind_argv(LIVE_ROOT_UUID, tmp)?;
    super::run_argv(&argv)?;
    let delete = delete_shadowed_contents(tmp);
    let umount = super::run_argv(&["umount".into(), tmp.to_string_lossy().into_owned()]);
    delete.and(umount)
}
