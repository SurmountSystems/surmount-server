//! Inner Nix client: upstream 2.36.0 tarball pin.
//!
//! `SURMOUNT_NIX` is the wrapped binary from `nix/packages/deploy-host-nix.nix`.
//! A vendor `hash-nix-2.36.0` is used only when that file prints `2.36.0`.
//! Determinate Nix is not selected. Vendor 3.24.2 is missing `libsentry.so`
//! and bundles Nix 2.35.

use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::paths::discover_repo_root;
use crate::pinned_nix_version::pinned_nix_version_ok;

const SURMOUNT_NIX: &str = "SURMOUNT_NIX";
const PINNED_DIR_SUFFIX: &str = "nix-2.36.0";

pub fn pinned_nix_executable() -> Option<PathBuf> {
    pinned_nix_from(
        env::var_os(SURMOUNT_NIX).map(PathBuf::from),
        &crate::mail_host_nix_pin::pinned_store_nix(),
        &[vendor_store(), PathBuf::from("/nix/store")],
    )
}

/// Vendor physical store. Same root `pinned_nix_executable` scans.
/// Do not invent a second store root for git or other wrap PATH tools.
pub(crate) fn vendor_store() -> PathBuf {
    discover_repo_root()
        .join("vendor")
        .join("nix-store")
        .join("nix")
        .join("store")
}

/// Selection order: `SURMOUNT_NIX`, then the known pinned store path,
/// then the first store in `stores` holding a runnable 2.36.0 pin.
/// Each candidate must print `2.36.0`. Later stores are not read once
/// an earlier one matches.
pub(crate) fn pinned_nix_from(
    env_nix: Option<PathBuf>,
    known: &Path,
    stores: &[PathBuf],
) -> Option<PathBuf> {
    if let Some(path) = env_nix
        && path.is_file()
        && pinned_nix_version_ok(&path)
    {
        return Some(path);
    }
    if is_exec_file(known) && pinned_nix_version_ok(known) {
        return Some(known.to_path_buf());
    }
    stores.iter().find_map(|store| pinned_nix_in_store(store))
}

pub(crate) fn pinned_nix_in_store(store: &Path) -> Option<PathBuf> {
    let rd = fs::read_dir(store).ok()?;
    let mut best: Option<PathBuf> = None;
    for ent in rd.flatten() {
        let name = ent.file_name();
        let name = name.to_string_lossy();
        if !is_pinned_nix_dir(&name) {
            continue;
        }
        let nix = ent.path().join("bin").join("nix");
        if !is_exec_file(&nix) {
            continue;
        }
        if !pinned_nix_version_ok(&nix) {
            continue;
        }
        best = Some(nix);
        break;
    }
    best
}

fn is_pinned_nix_dir(dir_name: &str) -> bool {
    let Some(dash) = dir_name.find('-') else {
        return false;
    };
    let rest = &dir_name[dash + 1..];
    rest == PINNED_DIR_SUFFIX
}

fn is_exec_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    meta.is_file() && meta.permissions().mode() & 0o111 != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Write an executable fixture from a child sh, not from this process.
    /// Tests run in parallel threads: if this process held the write fd, a
    /// sibling test's fork could inherit it and the exec of the fixture would
    /// fail with ETXTBSY (Text file busy). The child sh exits before this
    /// returns, so no fd to the fixture is left in any process that forks.
    fn write_exec_via_child_sh(path: impl AsRef<std::path::Path>, body: impl AsRef<str>) {
        let path = path.as_ref();
        let status = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(r#"printf '%s' "$2" > "$1" && chmod 0755 "$1""#)
            .arg("sh")
            .arg(path)
            .arg(body.as_ref())
            .status()
            .unwrap();
        assert!(
            status.success(),
            "writing {} failed: {status}",
            path.display()
        );
    }

    fn write_version_nix(dir: &Path, line: &str) {
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let nix = bin.join("nix");
        let body = format!("#!/bin/sh\nprintf '%s\\n' '{line}'\n");
        write_exec_via_child_sh(&nix, body);
    }

    fn write_fail_nix(dir: &Path) {
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let nix = bin.join("nix");
        write_exec_via_child_sh(&nix, "#!/bin/sh\nexit 1\n");
    }

    #[test]
    fn env_pin_wins_when_it_prints_2_36_0() {
        let root = env::temp_dir().join(format!(
            "surmount-pinned-nix-env-{}-{}",
            std::process::id(),
            "ok"
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        write_version_nix(&root, "nix (Nix) 2.36.0");
        let nix = root.join("bin").join("nix");
        let empty = root.join("empty-store");
        fs::create_dir_all(&empty).unwrap();
        let missing_known = root.join("missing-known").join("bin").join("nix");
        let got = pinned_nix_from(
            Some(nix.clone()),
            &missing_known,
            std::slice::from_ref(&empty),
        )
        .unwrap();
        assert_eq!(got, nix);
        // A non-2.36.0 env pin falls through to the stores.
        let wrong = root.join("wrong");
        write_version_nix(&wrong, "nix (Determinate Nix 3.24.2) 2.35.3");
        let good = empty.join("4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0");
        write_version_nix(&good, "nix (Nix) 2.36.0");
        let got = pinned_nix_from(
            Some(wrong.join("bin").join("nix")),
            &missing_known,
            &[root.join("no-such-store"), empty.clone()],
        )
        .unwrap();
        assert_eq!(got, good.join("bin").join("nix"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn vendor_picks_runnable_pinned_nix_not_determinate() {
        let root =
            env::temp_dir().join(format!("surmount-pinned-nix-store-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let determinate = root.join("8aks5953ia2xq173x9mbplnahbzlmxdn-determinate-nix-3.24.2");
        let broken = root.join("08ysi4hnvbx2v52vhhdhyq4gjscwn1xj-nix-2.36.0");
        let good = root.join("4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0");
        write_version_nix(&determinate, "nix (Determinate Nix 3.24.2) 2.35.3");
        write_fail_nix(&broken);
        write_version_nix(&good, "nix (Nix) 2.36.0");
        let got = pinned_nix_in_store(&root).unwrap();
        assert_eq!(got, good.join("bin").join("nix"), "{got:?}");
        let missing_known = root.join("missing-known").join("bin").join("nix");
        assert_eq!(
            pinned_nix_from(None, &missing_known, std::slice::from_ref(&root)).unwrap(),
            good.join("bin").join("nix")
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn determinate_dir_name_is_not_the_2_36_pin() {
        assert!(!is_pinned_nix_dir(
            "8aks5953ia2xq173x9mbplnahbzlmxdn-determinate-nix-3.24.2"
        ));
        assert!(is_pinned_nix_dir(
            "4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0"
        ));
        assert!(!is_pinned_nix_dir("aaaaaaaa-nix-2.36.0-debug"));
        assert!(!is_pinned_nix_dir("aaaaaaaa-nix-2.35.6"));
    }
}
