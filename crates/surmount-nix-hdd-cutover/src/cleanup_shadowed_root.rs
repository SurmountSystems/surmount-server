//! Remove leftover dest `/nix` `/home` `/srv` `/var` `/tmp` on dest root
//! sdf2 after those live dest dirs are dedicated mounts.
//!
//! Bind dest `/` UUID at a tmp under dest `/mnt/hdd`, never `--rbind`,
//! never bind dest `/`. Keep the empty mountpoint directories. Fail
//! closed unless every dest dir in [`SHADOWED_DIRS`] is a
//! `/proc/self/mounts` mountpoint and live `st_dev != root_dev`. `None`
//! for a dest dir being wiped is refuse. The verified list is the only
//! input [`delete_shadowed_contents`] iterates.

use std::fs;
use std::path::Path;

use super::{Error, HDD_ROOT, LIVE_NIX, mounts_fields, st_dev_of};

/// Leftover dest dirs on dest root sdf2. Wipe contents, keep the dirs.
pub const SHADOWED_DIRS: [&str; 5] = ["nix", "home", "srv", "var", "tmp"];

/// Tmp bind of dest `/` UUID. Under dest `/mnt/hdd`, not dest `/`.
pub const SHADOWED_ROOT_BIND: &str = "/mnt/hdd/shadowed-root-bind";

/// Live dest `/` UUID (sdf2). Not dest `/mnt/hdd`. Not dest `/nix`.
pub const LIVE_ROOT_UUID: &str = "f45380d0-1df1-4f67-beb6-0e92411f24a3";

/// Live `st_dev` for each dest dir in [`SHADOWED_DIRS`]. `None` is not
/// representable. Unmounted dest dirs fail in
/// [`shadowed_root_st_dev_guard`], not here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShadowedLiveDevs {
    pub nix: u64,
    pub home: u64,
    pub srv: u64,
    pub var: u64,
    pub tmp: u64,
}

impl ShadowedLiveDevs {
    fn get(self, name: &str) -> Result<u64, Error> {
        match name {
            "nix" => Ok(self.nix),
            "home" => Ok(self.home),
            "srv" => Ok(self.srv),
            "var" => Ok(self.var),
            "tmp" => Ok(self.tmp),
            other => Err(Error::msg(format!(
                "refuse cleanup-shadowed-root: unknown dest dir {other}"
            ))),
        }
    }
}

/// Token proving every dest dir in [`SHADOWED_DIRS`] is mounted and
/// `st_dev != root_dev`. Only [`shadowed_root_st_dev_guard`] constructs
/// this. [`delete_shadowed_contents`] iterates [`Self::names`] only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VerifiedShadowedDirs {
    names: [&'static str; 5],
}

impl VerifiedShadowedDirs {
    pub fn names(&self) -> &[&'static str; 5] {
        &self.names
    }
}

/// Every dest dir in [`SHADOWED_DIRS`] must be a `/proc/self/mounts`
/// mountpoint and live `st_dev != root_dev`. Unmounted is refuse, never
/// `None`.
pub fn shadowed_root_st_dev_guard(
    mounts: &str,
    live: ShadowedLiveDevs,
    root_dev: u64,
) -> Result<VerifiedShadowedDirs, Error> {
    for name in SHADOWED_DIRS {
        let mp = format!("/{name}");
        if mounts_fields(mounts, &mp).is_none() {
            return Err(Error::msg(format!(
                "refuse cleanup-shadowed-root: {mp} is not mounted"
            )));
        }
        if live.get(name)? == root_dev {
            return Err(Error::msg(format!(
                "refuse cleanup-shadowed-root: live {mp} st_dev must differ from root"
            )));
        }
    }
    Ok(VerifiedShadowedDirs {
        names: SHADOWED_DIRS,
    })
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

/// Delete leftover contents of dest dirs on the sdf2 bind. Keep the
/// empty mountpoint directories. Iterates [`VerifiedShadowedDirs::names`]
/// only, so an unchecked dest dir cannot be deleted.
pub fn delete_shadowed_contents(bind: &Path, verified: VerifiedShadowedDirs) -> Result<(), Error> {
    if verified.names != SHADOWED_DIRS {
        return Err(Error::msg(
            "refuse cleanup-shadowed-root: verified dest dirs must equal SHADOWED_DIRS",
        ));
    }
    for name in verified.names {
        let dir = bind.join(name);
        if !dir.exists() {
            fs::create_dir_all(&dir)
                .map_err(|e| Error::msg(format!("mkdir {}: {e}", dir.display())))?;
            continue;
        }
        let st = fs::symlink_metadata(&dir)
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
            let child = fs::symlink_metadata(&p)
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

fn live_shadowed_devs(mounts: &str) -> Result<ShadowedLiveDevs, Error> {
    let mut live = ShadowedLiveDevs {
        nix: 0,
        home: 0,
        srv: 0,
        var: 0,
        tmp: 0,
    };
    for name in SHADOWED_DIRS {
        let mp = format!("/{name}");
        if mounts_fields(mounts, &mp).is_none() {
            return Err(Error::msg(format!(
                "refuse cleanup-shadowed-root: {mp} is not mounted"
            )));
        }
        let dev = st_dev_of(Path::new(&mp)).map_err(|e| Error::msg(format!("stat {mp}: {e}")))?;
        match name {
            "nix" => live.nix = dev,
            "home" => live.home = dev,
            "srv" => live.srv = dev,
            "var" => live.var = dev,
            "tmp" => live.tmp = dev,
            other => {
                return Err(Error::msg(format!(
                    "refuse cleanup-shadowed-root: unknown dest dir {other}"
                )));
            }
        }
    }
    Ok(live)
}

/// Bind dest `/` UUID, delete leftover contents, unmount. Fail closed
/// unless every dest dir in [`SHADOWED_DIRS`] is mounted and
/// `st_dev != root_dev`.
pub fn run_cleanup_shadowed_root() -> Result<(), Error> {
    let mounts = fs::read_to_string("/proc/self/mounts")
        .map_err(|e| Error::msg(format!("/proc/self/mounts: {e}")))?;
    let root_dev = st_dev_of(Path::new("/")).map_err(|e| Error::msg(format!("stat /: {e}")))?;
    let live = live_shadowed_devs(&mounts)?;
    let verified = shadowed_root_st_dev_guard(&mounts, live, root_dev)?;
    let tmp = Path::new(SHADOWED_ROOT_BIND);
    fs::create_dir_all(tmp).map_err(|e| Error::msg(format!("mkdir {}: {e}", tmp.display())))?;
    let argv = shadowed_root_bind_argv(LIVE_ROOT_UUID, tmp)?;
    super::run_argv(&argv)?;
    let delete = delete_shadowed_contents(tmp, verified);
    let umount = super::run_argv(&["umount".into(), tmp.to_string_lossy().into_owned()]);
    delete.and(umount)
}
