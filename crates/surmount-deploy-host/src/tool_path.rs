//! Resolve programs the recipes spawn.
//!
//! `nix run` replaces PATH before the recipe starts, so `Command::new("nix")`
//! returns "No such file or directory (os error 2)". The lookup uses the
//! parent PATH, not a PATH set on the child. Inner `nix` is the upstream
//! 2.36.0 tarball pin (`SURMOUNT_NIX` / vendor `hash-nix-2.36.0`).
//! Determinate Nix is not the builder. `/run/current-system/sw/bin` is
//! where git, nice, and ionice live.

use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::paths::{discover_repo_root, shell_quote};

pub const SYSTEM_BIN: &str = "/run/current-system/sw/bin";

const LD_LIBRARY_PATH_FILE: &str = "mail-vps-no-go-ld-library-path.txt";

/// `ssh` from PATH or `/run/current-system/sw/bin/ssh`. Extra-disk
/// `--store` wrap PATH has no `ssh`; local-exec must apply there. Horizon
/// still needs a real binary.
pub fn default_ssh_binary() -> PathBuf {
    resolve_tool("ssh")
}

/// `bash` for local-exec. Extra-disk `--store` hides `/nix/store` of the
/// live generation, so `/run/current-system/sw/bin/bash` can dangle.
/// Prefer that path when it exists (remote ssh argv stays NixOS bash).
/// Otherwise PATH, including the wrap `pkgs.bash`.
pub fn default_bash_binary() -> PathBuf {
    let system = Path::new(SYSTEM_BIN).join("bash");
    if is_exec_file(&system) {
        return system;
    }
    resolve_tool("bash")
}

pub fn resolve_tool(name: &str) -> PathBuf {
    if name.contains('/') {
        return PathBuf::from(name);
    }
    if name == "nix" {
        if let Some(nix) = crate::pinned_nix::pinned_nix_executable() {
            return nix;
        }
    }
    if name == "git" {
        return resolve_git();
    }
    if let Some(found) = which_on_path(name) {
        if name != "nix" || !crate::nix_236_pin::is_determinate_nix_path(&found) {
            return found;
        }
    }
    let system = Path::new(SYSTEM_BIN).join(name);
    if is_exec_file(&system) {
        return system;
    }
    PathBuf::from(name)
}

/// Live `git` for inner nix. Wrap PATH git is NVMe-absolute and dangles
/// after GC. Extra-disk `--store` remounts `/nix/store`, so
/// `/run/current-system/sw/bin/git` dangles too. Prefer wrap PATH only
/// when that file survives the remount. Otherwise scan extra-disk
/// vendor store the same way [`crate::pinned_nix::pinned_nix_executable`]
/// finds extra-disk nix.
fn resolve_git() -> PathBuf {
    if let Some(found) = which_on_path("git") {
        if git_survives_extra_disk_overlay(&found) {
            return found;
        }
    }
    if let Some(git) = git_from_vendor_store() {
        return git;
    }
    let system = Path::new(SYSTEM_BIN).join("git");
    if is_exec_file(&system) && git_survives_extra_disk_overlay(&system) {
        return system;
    }
    if is_exec_file(&system) {
        return system;
    }
    PathBuf::from("git")
}

/// Extra-disk vendor store `bin/git`. Same store root as extra-disk nix.
pub(crate) fn git_from_vendor_store() -> Option<PathBuf> {
    git_in_store(&crate::pinned_nix::vendor_store())
}

fn git_in_store(store: &Path) -> Option<PathBuf> {
    let rd = fs::read_dir(store).ok()?;
    let mut best: Option<PathBuf> = None;
    for ent in rd.flatten() {
        let name = ent.file_name();
        let name = name.to_string_lossy();
        if !is_git_pkg_dir(&name) {
            continue;
        }
        let git = ent.path().join("bin").join("git");
        if !is_exec_file(&git) {
            continue;
        }
        best = Some(git);
        break;
    }
    best
}

fn is_git_pkg_dir(dir_name: &str) -> bool {
    let Some(dash) = dir_name.find('-') else {
        return false;
    };
    let rest = &dir_name[dash + 1..];
    let lower = rest.to_ascii_lowercase();
    if lower.contains("lfs")
        || lower.contains("crypt")
        || lower.contains("annex")
        || lower.contains("debug")
        || lower.contains("doc")
        || lower.contains("info")
    {
        return false;
    }
    rest.starts_with("git-") || rest.starts_with("gitMinimal") || rest.starts_with("git-minimal")
}

fn git_survives_extra_disk_overlay(path: &Path) -> bool {
    if !is_exec_file(path) {
        return false;
    }
    git_path_survives_extra_disk_overlay(path)
}

fn git_path_survives_extra_disk_overlay(path: &Path) -> bool {
    let vendor = crate::pinned_nix::vendor_store();
    if path.starts_with(&vendor) {
        return true;
    }
    let canon = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if canon.starts_with(&vendor) {
        return true;
    }
    let text = canon.to_string_lossy();
    if text.contains("/vendor/nix-store/") {
        return true;
    }
    !text.contains("/nix/store/")
}

/// Spawn `name` via [`resolve_tool`]. Extra-disk `--store` wrap PATH is
/// not the parent PATH `nix run` left on the child. Inner nix is the
/// 2.36.0 pin, not Determinate.
pub(crate) fn command(name: &str) -> Command {
    let program = resolve_tool(name);
    let mut cmd = Command::new(&program);
    cmd.env("PATH", child_path());
    apply_nix_library_path(&mut cmd, &program);
    cmd
}

pub(crate) fn child_path() -> std::ffi::OsString {
    child_path_with_git(&resolve_tool("git"))
}

/// PATH for inner nix. `git` is prepended when that path is a live file
/// so `nix flake lock` does not get exit 127. Extra-disk vendor store
/// git is the GC-safe lookup; wrap PATH NVMe git is not.
pub(crate) fn child_path_with_git(git: &Path) -> std::ffi::OsString {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if git.is_file() {
        if let Some(dir) = git.parent() {
            dirs.push(dir.to_path_buf());
        }
    }
    if let Some(nix) = crate::pinned_nix::pinned_nix_executable() {
        if let Some(dir) = nix.parent() {
            if !dirs.iter().any(|have| have == dir) {
                dirs.push(dir.to_path_buf());
            }
        }
    }
    if let Some(path) = env::var_os("PATH") {
        for dir in env::split_paths(&path) {
            if dir.as_os_str().is_empty() {
                continue;
            }
            if crate::nix_236_pin::is_determinate_nix_path(&dir) {
                continue;
            }
            if !dirs.iter().any(|have| have == &dir) {
                dirs.push(dir);
            }
        }
    }
    let system = PathBuf::from(SYSTEM_BIN);
    if !dirs.iter().any(|have| have == &system) {
        dirs.push(system);
    }
    env::join_paths(&dirs).unwrap_or_else(|_| std::ffi::OsString::from(SYSTEM_BIN))
}

/// PATH for the remote build script. Empty when this checkout has no
/// pinned 2.36.0 Nix binary. The 2.36.0 tarball records its loader on
/// the binary, so this string does not set a sentry library path.
pub(crate) fn remote_tool_path_prefix() -> String {
    let Some(nix) = crate::pinned_nix::pinned_nix_executable() else {
        return String::new();
    };
    let Some(bin_dir) = nix.parent() else {
        return String::new();
    };
    remote_tool_setup(bin_dir)
}

pub(crate) fn remote_tool_setup(nix_bin_dir: &Path) -> String {
    let bin_q = shell_quote(&nix_bin_dir.to_string_lossy());
    format!("export PATH={bin_q}:{SYSTEM_BIN}${{PATH:+:$PATH}}\n")
}

pub(crate) fn apply_nix_library_path(cmd: &mut Command, program: &Path) {
    if !program_needs_sentry(program) {
        return;
    }
    let Some(value) = ld_library_path_from_repo() else {
        return;
    };
    cmd.env("LD_LIBRARY_PATH", value);
}

fn program_needs_sentry(program: &Path) -> bool {
    if program.file_name().and_then(|name| name.to_str()) != Some("nix") {
        return false;
    }
    let Some(store_dir) = program.parent().and_then(|bin| bin.parent()) else {
        return false;
    };
    let Some(name) = store_dir.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    nix_cli_version(name).is_some()
}

fn ld_library_path_from_repo() -> Option<std::ffi::OsString> {
    let path = discover_repo_root().join(LD_LIBRARY_PATH_FILE);
    let text = fs::read_to_string(path).ok()?;
    let value: String = text.chars().filter(|c| *c != '\n' && *c != '\r').collect();
    if value.is_empty() {
        None
    } else {
        Some(std::ffi::OsString::from(value))
    }
}

pub(crate) fn determinate_nix_in_store(store: &Path) -> Option<PathBuf> {
    let rd = fs::read_dir(store).ok()?;
    let mut best: Option<(Vec<u64>, PathBuf)> = None;
    for ent in rd.flatten() {
        let name = ent.file_name();
        let name = name.to_string_lossy();
        let Some(version) = nix_cli_version(&name) else {
            continue;
        };
        let nix = ent.path().join("bin").join("nix");
        if !is_exec_file(&nix) {
            continue;
        }
        let key = version_key(version);
        let replace = match &best {
            None => true,
            Some((have, _)) => key > *have,
        };
        if replace {
            best = Some((key, nix));
        }
    }
    best.map(|(_, nix)| nix)
}

/// `hash-determinate-nix-3.24.2` only. Debug, dev, and split outputs
/// (`determinate-nix-flake-3.24.2`, `determinate-nix-3.24.2-debug`) are
/// not the client.
fn nix_cli_version(dir_name: &str) -> Option<&str> {
    let dash = dir_name.find('-')?;
    let rest = &dir_name[dash + 1..];
    let version = rest.strip_prefix("determinate-nix-")?;
    if version.is_empty() {
        return None;
    }
    if !version.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    if version.starts_with('.') || version.ends_with('.') || version.contains("..") {
        return None;
    }
    Some(version)
}

fn version_key(version: &str) -> Vec<u64> {
    version
        .split('.')
        .map(|part| part.parse::<u64>().unwrap_or(0))
        .collect()
}

fn which_on_path(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    for dir in env::split_paths(&path) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        let cand = dir.join(name);
        if is_exec_file(&cand) {
            if name == "nix" && crate::nix_236_pin::is_determinate_nix_path(&cand) {
                continue;
            }
            return Some(cand);
        }
    }
    None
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

    fn write_exec(dir: &Path) {
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let nix = bin.join("nix");
        fs::write(&nix, b"nix").unwrap();
        let mut perms = fs::metadata(&nix).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&nix, perms).unwrap();
    }

    #[test]
    fn cli_package_wins_over_debug_and_split_outputs() {
        let root = env::temp_dir().join(format!(
            "surmount-tool-path-{}-{}",
            std::process::id(),
            "cli"
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let older = root.join("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-determinate-nix-3.11.1");
        let debug = root.join("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-determinate-nix-3.24.2-debug");
        let flake = root.join("cccccccccccccccccccccccccccccccc-determinate-nix-flake-3.24.2");
        let cli = root.join("8aks5953ia2xq173x9mbplnahbzlmxdn-determinate-nix-3.24.2");
        for dir in [&older, &debug, &flake, &cli] {
            write_exec(dir);
        }
        let got = determinate_nix_in_store(&root).unwrap();
        assert_eq!(got, cli.join("bin").join("nix"), "{got:?}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_store_is_none() {
        let root =
            env::temp_dir().join(format!("surmount-tool-path-missing-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        assert!(determinate_nix_in_store(&root).is_none());
    }

    #[test]
    fn slash_path_is_not_rewritten() {
        let path = "/tmp/does-not-need-to-exist/nix";
        assert_eq!(resolve_tool(path), PathBuf::from(path));
    }

    #[test]
    fn remote_setup_puts_pinned_bin_before_system_bin() {
        let text = remote_tool_setup(Path::new(
            "/nix/store/4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0/bin",
        ));
        let pin = text.find("nix-2.36.0/bin").expect("pinned bin");
        let system = text.find(SYSTEM_BIN).expect("system bin");
        assert!(pin < system, "{text}");
        assert!(!text.contains("LD_LIBRARY_PATH"), "{text}");
        assert!(!text.contains("determinate-nix"), "{text}");
        assert!(!text.contains("nix build"), "{text}");
        assert!(!text.contains("echo "), "{text}");
        assert!(!text.contains("python"), "{text}");
    }

    #[test]
    fn system_nix_does_not_need_the_sentry_file() {
        assert!(!program_needs_sentry(Path::new(
            "/run/current-system/sw/bin/nix"
        )));
        assert!(program_needs_sentry(Path::new(
            "/mnt/hdd/projects/server/vendor/nix-store/nix/store/8aks5953ia2xq173x9mbplnahbzlmxdn-determinate-nix-3.24.2/bin/nix"
        )));
    }

    #[test]
    fn git_pkg_dir_accepts_git_and_skips_lfs() {
        assert!(is_git_pkg_dir(
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-git-2.51.2"
        ));
        assert!(is_git_pkg_dir(
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-git-minimal-2.51.2"
        ));
        assert!(is_git_pkg_dir(
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-gitMinimal-2.51.2"
        ));
        assert!(!is_git_pkg_dir(
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-git-lfs-3.6.0"
        ));
        assert!(!is_git_pkg_dir(
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-nix-2.36.0"
        ));
        assert!(!is_git_pkg_dir(
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-git-2.51.2-debug"
        ));
    }

    #[test]
    fn extra_disk_vendor_git_survives_overlay_nvme_store_does_not() {
        let vendor = Path::new(
            "/mnt/hdd/projects/server/vendor/nix-store/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-git-2.51.2/bin/git",
        );
        let nvme = Path::new("/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-git-2.51.2/bin/git");
        assert!(git_path_survives_extra_disk_overlay(vendor), "{vendor:?}");
        assert!(!git_path_survives_extra_disk_overlay(nvme), "{nvme:?}");
    }
}
