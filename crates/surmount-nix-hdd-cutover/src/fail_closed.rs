//! Post-rsync cutover fail-closed checks against the HDD backing store.
//!
//! Tests call this with fixture paths. Live `cutover` is not run from tests.

use std::fs;
use std::path::{Path, PathBuf};

use super::{Error, current_system_copied, db_sqlite_path};

pub const CUTOVER_PASS_LINE: &str = "deploy then reboot";
pub const ACTIVATABLE_GCROOT: &str = "/nix/var/nix/gcroots/per-user/root/surmount-2-activatable";
pub const TOPLEVEL_GCROOT: &str = "/nix/var/nix/gcroots/per-user/root/surmount-2-toplevel";

fn missing_with_remediation(path: &Path) -> Error {
    Error::msg(format!(
        "missing {}. Build the closure on surmount-2, then dest-nix-hdd-cutover cutover --require-path {}",
        path.display(),
        path.display()
    ))
}

fn missing_gcroot(gcroot: &Path, store_path: &Path) -> Error {
    Error::msg(format!(
        "missing {} (gcroot {}). Build the closure on surmount-2, then dest-nix-hdd-cutover cutover --require-path {}",
        store_path.display(),
        gcroot.display(),
        store_path.display()
    ))
}

fn backing_for_nix_path(nix_path: &Path, hdd_nix: &Path) -> Result<PathBuf, Error> {
    let rel = nix_path
        .strip_prefix("/nix/")
        .or_else(|_| nix_path.strip_prefix("/nix"))
        .map_err(|_| missing_with_remediation(nix_path))?;
    if rel.as_os_str().is_empty() {
        return Err(missing_with_remediation(nix_path));
    }
    Ok(hdd_nix.join(rel))
}

fn db_sqlite_nonempty(hdd_nix: &Path) -> Result<(), Error> {
    let p = db_sqlite_path(hdd_nix);
    match fs::metadata(&p) {
        Ok(m) if m.is_file() && m.len() > 0 => Ok(()),
        _ => Err(missing_with_remediation(&p)),
    }
}

fn resolve_symlink_target(path: &Path) -> Result<PathBuf, Error> {
    let target = fs::read_link(path).map_err(|_| missing_with_remediation(path))?;
    if target.is_absolute() {
        Ok(target)
    } else {
        Ok(path.parent().unwrap_or(Path::new("/")).join(target))
    }
}

fn gcroot_on_backing(gcroot: &Path, hdd_nix: &Path) -> Result<(), Error> {
    if gcroot.symlink_metadata().is_err() {
        return Err(missing_with_remediation(gcroot));
    }
    let store_path = resolve_symlink_target(gcroot)?;
    let backing = backing_for_nix_path(&store_path, hdd_nix)?;
    if backing.exists() {
        Ok(())
    } else {
        Err(missing_gcroot(gcroot, &store_path))
    }
}

fn optional_gcroot_on_backing(gcroot: &Path, hdd_nix: &Path) -> Result<(), Error> {
    if gcroot.symlink_metadata().is_err() {
        return Ok(());
    }
    gcroot_on_backing(gcroot, hdd_nix)
}

fn require_exists_on_backing(nix_path: &Path, hdd_nix: &Path) -> Result<(), Error> {
    let backing = backing_for_nix_path(nix_path, hdd_nix)?;
    let store_root = hdd_nix.join("store");
    if !backing.starts_with(&store_root) {
        return Err(missing_with_remediation(nix_path));
    }
    if backing.exists() {
        Ok(())
    } else {
        Err(missing_with_remediation(nix_path))
    }
}

/// After rsync, refuse cutover unless backing db, current-system, activatable,
/// optional toplevel, and each `--require-path` exist under `hdd_nix`.
pub fn cutover_fail_closed(
    hdd_nix: &Path,
    current_system: &Path,
    activatable: &Path,
    toplevel: &Path,
    require_paths: &[PathBuf],
) -> Result<&'static str, Error> {
    db_sqlite_nonempty(hdd_nix)?;
    current_system_copied(current_system, hdd_nix)?;
    gcroot_on_backing(activatable, hdd_nix)?;
    optional_gcroot_on_backing(toplevel, hdd_nix)?;
    for p in require_paths {
        require_exists_on_backing(p, hdd_nix)?;
    }
    Ok(CUTOVER_PASS_LINE)
}
