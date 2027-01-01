//! Fail-closed checks after rsync onto a dedicated `/nix` provision mount.
//!
//! Tests use fixture trees. Tests never rsync dest live `/nix`.

use std::fs;
use std::path::{Path, PathBuf};

use super::Error;
use super::fail_closed::cutover_fail_closed;

pub const PROVISION_MOUNT: &str = "/mnt/nix-provision";
pub const ROLLBACK_NIX_REL: &str = "var/nix/profiles/system/sw/bin/nix";
pub const NIX_ENV_REL: &str = "var/nix/profiles/system/sw/bin/nix-env";
pub const PREVIOUS_PROFILE_REL: &str = "var/nix/profiles";

pub fn sync_mount_allowed(mount: &Path) -> Result<(), Error> {
    let s = mount.to_string_lossy();
    if s == "/mnt/hdd/nix" || s.starts_with("/mnt/hdd/nix/") {
        return Err(Error::msg(
            "sync-onto --mount must not be under /mnt/hdd/nix",
        ));
    }
    if s.is_empty() || mount == Path::new("/") {
        return Err(Error::msg(
            "sync-onto --mount is required and must not be /",
        ));
    }
    Ok(())
}

pub fn rsync_onto_argv(mount: &Path) -> Result<Vec<String>, Error> {
    sync_mount_allowed(mount)?;
    let dst = {
        let d = mount.to_string_lossy();
        if d.ends_with('/') {
            d.into_owned()
        } else {
            format!("{d}/")
        }
    };
    Ok(vec![
        "rsync".into(),
        "-aHAX".into(),
        "--numeric-ids".into(),
        "/nix/".into(),
        dst,
    ])
}

/// Refuse sync unless activatable, toplevel, current-system, `db.sqlite`,
/// rollback `nix`, `nix-env`, and a previous profile exist on `new_nix`.
pub fn sync_onto_fail_closed(
    new_nix: &Path,
    current_system: &Path,
    activatable: &Path,
    toplevel: &Path,
    require_paths: &[PathBuf],
) -> Result<(), Error> {
    let _ = cutover_fail_closed(
        new_nix,
        current_system,
        activatable,
        toplevel,
        require_paths,
    )?;
    if toplevel.symlink_metadata().is_err() {
        return Err(Error::msg(format!(
            "missing surmount-2-toplevel {}",
            toplevel.display()
        )));
    }
    require_rel_file(new_nix, ROLLBACK_NIX_REL, "rollback nix")?;
    require_rel_file(new_nix, NIX_ENV_REL, "nix-env")?;
    require_previous_system_generation_link(new_nix)?;
    Ok(())
}

fn require_rel_file(tree: &Path, rel: &str, what: &str) -> Result<(), Error> {
    let p = tree.join(rel);
    if p.is_file() {
        Ok(())
    } else {
        Err(Error::msg(format!("missing {what} {}", p.display())))
    }
}

/// `system-<N>-link` with non-empty ASCII digits. `system` and
/// `system-foo-link` do not count.
fn is_system_generation_link_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("system-") else {
        return false;
    };
    let Some(digits) = rest.strip_suffix("-link") else {
        return false;
    };
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

fn require_previous_system_generation_link(new_nix: &Path) -> Result<(), Error> {
    let profiles = new_nix.join(PREVIOUS_PROFILE_REL);
    let dir = match fs::read_dir(&profiles) {
        Ok(d) => d,
        Err(_) => {
            return Err(Error::msg(format!(
                "missing previous profile {}",
                profiles.display()
            )));
        }
    };
    for entry in dir {
        let Ok(entry) = entry else {
            return Err(Error::msg(format!(
                "missing previous profile {}",
                profiles.display()
            )));
        };
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if is_system_generation_link_name(name) && entry.path().symlink_metadata().is_ok() {
            return Ok(());
        }
    }
    Err(Error::msg(format!(
        "missing previous profile {}",
        profiles.display()
    )))
}
