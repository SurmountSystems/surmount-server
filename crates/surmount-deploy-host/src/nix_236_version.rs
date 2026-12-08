//! Probe whether a nix binary prints upstream 2.36.0.
//!
//! Extra-disk `--store` inner nix has no nix.conf. `--version` must pass
//! `extra_disk_store_nix_argv` (nix-command flakes as one token,
//! `require-drop-supplementary-groups false`, extra-disk ssl-cert-file).
//! A wrap script may need PATH `sh` when `/bin/sh` dangles under that overlay.

use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::nix_store_flags::extra_disk_store_nix_argv;

pub(crate) const PINNED_VERSION: &str = "2.36.0";

const EXTRA_DISK_STORE_URI: &str = "local:///mnt/hdd/projects/server/vendor/nix-store";

pub(crate) fn nix_236_version_ok(nix: &Path) -> bool {
    if direct_version_ok(nix, false) {
        return true;
    }
    if direct_version_ok(nix, true) {
        return true;
    }
    if !has_shebang(nix) {
        return false;
    }
    let sh = sh_program();
    if sh_version_ok(&sh, nix, false) {
        return true;
    }
    sh_version_ok(&sh, nix, true)
}

fn extra_disk_store_uri() -> String {
    crate::paths::outer_vendor_store_uri().unwrap_or_else(|| EXTRA_DISK_STORE_URI.to_string())
}

fn direct_version_ok(nix: &Path, extra_disk_flags: bool) -> bool {
    let mut cmd = Command::new(nix);
    cmd.env_remove("NIX_LOG_FD");
    if extra_disk_flags {
        cmd.args(extra_disk_store_nix_argv(&extra_disk_store_uri()));
    }
    cmd.arg("--version");
    output_is_236(&mut cmd)
}

fn sh_version_ok(sh: &Path, nix: &Path, extra_disk_flags: bool) -> bool {
    let mut cmd = Command::new(sh);
    cmd.env_remove("NIX_LOG_FD");
    cmd.arg(nix);
    if extra_disk_flags {
        cmd.args(extra_disk_store_nix_argv(&extra_disk_store_uri()));
    }
    cmd.arg("--version");
    output_is_236(&mut cmd)
}

fn output_is_236(cmd: &mut Command) -> bool {
    let Ok(out) = cmd.output() else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    text.contains(PINNED_VERSION) && !text.contains("Determinate")
}

fn has_shebang(path: &Path) -> bool {
    let Ok(mut file) = fs::File::open(path) else {
        return false;
    };
    let mut buf = [0u8; 2];
    matches!(file.read(&mut buf), Ok(2) if buf == *b"#!")
}

fn sh_program() -> PathBuf {
    let bin_sh = Path::new("/bin/sh");
    if is_exec_file(bin_sh) {
        return bin_sh.to_path_buf();
    }
    PathBuf::from("sh")
}

fn is_exec_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    meta.is_file() && meta.permissions().mode() & 0o111 != 0
}
