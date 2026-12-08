//! Extra-disk inner nix has no nix.conf. `nix eval builtins.currentSystem`
//! needs `--extra-experimental-features` with one token `nix-command flakes`.
//! Program is `resolve_tool("nix")`. Argv reuses `extra_disk_store_nix_argv`
//! including `--store` extra-disk `vendor/nix-store` and empty
//! `build-users-group`. Wrap PATH-only `nix` dangles after NVMe GC.

use std::env;
use std::process::Command;

use crate::error::ToolError;

/// Extra-disk chroot store the eval spawn must pass to `--store`.
/// `outer_vendor_store_uri` wins when this process already runs under
/// that store. Fallback is the extra-disk checkout path, not NVMe
/// `/nix/store`.
const EXTRA_DISK_VENDOR_NIX_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";

/// `nix eval --impure --raw --expr builtins.currentSystem` using the
/// 2.36.0 pin, not PATH `nix`. Extra-disk inner nix has no nix.conf.
/// Argv reuses `extra_disk_store_nix_argv` including `--store`, then
/// `--extra-experimental-features` with one token `nix-command flakes`
/// before `eval`.
pub fn flake_system_command() -> Command {
    let program = crate::tool_path::resolve_tool("nix");
    let mut cmd = Command::new(&program);
    let store = crate::paths::outer_vendor_store_uri()
        .unwrap_or_else(|| EXTRA_DISK_VENDOR_NIX_STORE.to_string());
    cmd.args(crate::nix_store_flags::extra_disk_store_nix_argv(&store));
    cmd.args([
        "--extra-experimental-features",
        crate::nix_store_flags::NIX_COMMAND_FLAKES,
        "eval",
        "--impure",
        "--raw",
        "--expr",
        "builtins.currentSystem",
    ]);
    cmd.env("PATH", crate::tool_path::child_path());
    crate::tool_path::apply_nix_library_path(&mut cmd, &program);
    cmd
}

/// Host `builtins.currentSystem` for `.#checks.<system>.*` installables.
/// `CI_SYSTEM` wins when set. Spawn uses [`flake_system_command`].
pub(crate) fn flake_system() -> Result<String, ToolError> {
    if let Ok(sys) = env::var("CI_SYSTEM") {
        if !sys.is_empty() {
            return Ok(sys);
        }
    }
    let mut cmd = flake_system_command();
    let out = crate::audit_remote_nix::command_output(&mut cmd)?;
    if !out.status.success() {
        return Err(ToolError::fail("nix eval builtins.currentSystem failed"));
    }
    let sys = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if sys.is_empty() {
        return Err(ToolError::fail("nix eval builtins.currentSystem was empty"));
    }
    Ok(sys)
}
