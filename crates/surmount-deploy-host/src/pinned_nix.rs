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
use std::process::Command;

use crate::paths::discover_repo_root;

const SURMOUNT_NIX: &str = "SURMOUNT_NIX";
const PINNED_VERSION: &str = "2.36.0";
const PINNED_DIR_SUFFIX: &str = "nix-2.36.0";

pub(crate) fn pinned_nix_executable() -> Option<PathBuf> {
    let env_nix = env::var_os(SURMOUNT_NIX).map(PathBuf::from);
    if let Some(path) = env_nix.as_ref() {
        if is_exec_file(path) && nix_236_version_ok(path) {
            return Some(path.clone());
        }
    }
    let known = crate::nix_236_pin::pinned_store_nix();
    if is_exec_file(&known) && nix_236_version_ok(&known) {
        return Some(known);
    }
    nix_236_in_store(&vendor_store()).or_else(|| nix_236_in_store(Path::new("/nix/store")))
}

fn vendor_store() -> PathBuf {
    discover_repo_root()
        .join("vendor")
        .join("nix-store")
        .join("nix")
        .join("store")
}

pub(crate) fn pinned_nix_from(env_nix: Option<PathBuf>, store: &Path) -> Option<PathBuf> {
    if let Some(path) = env_nix {
        if is_exec_file(&path) && nix_236_version_ok(&path) {
            return Some(path);
        }
    }
    nix_236_in_store(store)
}

pub(crate) fn nix_236_in_store(store: &Path) -> Option<PathBuf> {
    let rd = fs::read_dir(store).ok()?;
    let mut best: Option<PathBuf> = None;
    for ent in rd.flatten() {
        let name = ent.file_name();
        let name = name.to_string_lossy();
        if !is_nix_236_dir(&name) {
            continue;
        }
        let nix = ent.path().join("bin").join("nix");
        if !is_exec_file(&nix) {
            continue;
        }
        if !nix_236_version_ok(&nix) {
            continue;
        }
        best = Some(nix);
        break;
    }
    best
}

fn is_nix_236_dir(dir_name: &str) -> bool {
    let Some(dash) = dir_name.find('-') else {
        return false;
    };
    let rest = &dir_name[dash + 1..];
    rest == PINNED_DIR_SUFFIX
}

fn nix_236_version_ok(nix: &Path) -> bool {
    let Ok(out) = Command::new(nix).arg("--version").output() else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.contains(PINNED_VERSION) && !text.contains("Determinate")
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

    fn write_version_nix(dir: &Path, line: &str) {
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let nix = bin.join("nix");
        let body = format!("#!/bin/sh\nprintf '%s\\n' '{line}'\n");
        fs::write(&nix, body).unwrap();
        let mut perms = fs::metadata(&nix).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&nix, perms).unwrap();
    }

    fn write_fail_nix(dir: &Path) {
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let nix = bin.join("nix");
        fs::write(&nix, "#!/bin/sh\nexit 1\n").unwrap();
        let mut perms = fs::metadata(&nix).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&nix, perms).unwrap();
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
        let got = pinned_nix_from(Some(nix.clone()), &empty).unwrap();
        assert_eq!(got, nix);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn vendor_picks_runnable_nix_236_not_determinate() {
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
        let got = nix_236_in_store(&root).unwrap();
        assert_eq!(got, good.join("bin").join("nix"), "{got:?}");
        assert!(pinned_nix_from(None, &root).unwrap().ends_with("nix"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn determinate_dir_name_is_not_the_2_36_pin() {
        assert!(!is_nix_236_dir(
            "8aks5953ia2xq173x9mbplnahbzlmxdn-determinate-nix-3.24.2"
        ));
        assert!(is_nix_236_dir(
            "4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0"
        ));
        assert!(!is_nix_236_dir("aaaaaaaa-nix-2.36.0-debug"));
        assert!(!is_nix_236_dir("aaaaaaaa-nix-2.35.6"));
    }
}
