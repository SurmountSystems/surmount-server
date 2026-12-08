//! Nix argv for `just audit-remote` on surmount-1.
//!
//! `--option max-jobs 0` disables local builds. That is the laptop
//! ssh-ng client gate. On surmount-1 it cannot build
//! `cargo-vendor-dir.drv`. A working scan used `--option max-jobs 32
//! --option cores 32` against `.#checks.x86_64-linux.cargo-audit`.
//! Cap is 32. Do not raise it. Do not drop it.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::ToolError;

/// Parallel job count for this recipe on surmount-1.
pub const SURMOUNT_1_JOBS: &str = "32";

/// `nix build` argv for hermetic cargo-audit on surmount-1.
///
/// Starts at `build`. The caller prepends `nice -n 19 nix` when spawning.
pub fn nix_build_args(installable: &str) -> Vec<String> {
    vec![
        "build".to_string(),
        "--option".to_string(),
        "max-jobs".to_string(),
        SURMOUNT_1_JOBS.to_string(),
        "--option".to_string(),
        "cores".to_string(),
        SURMOUNT_1_JOBS.to_string(),
        "--option".to_string(),
        "warn-dirty".to_string(),
        "false".to_string(),
        "--print-build-logs".to_string(),
        "--print-out-paths".to_string(),
        "--no-link".to_string(),
        installable.to_string(),
    ]
}

/// Same argv as [`nix_build_args`] for `.#checks.<system>.cargo-audit`.
pub fn cargo_audit_nix_args(system: &str) -> Vec<String> {
    nix_build_args(&format!(".#checks.{system}.cargo-audit"))
}

/// MAKEFLAGS / NIX_BUILD_CORES / CARGO_BUILD_JOBS for this build. Cap 32.
pub fn job_env() -> [(&'static str, &'static str); 3] {
    [
        ("MAKEFLAGS", "-j32"),
        ("NIX_BUILD_CORES", SURMOUNT_1_JOBS),
        ("CARGO_BUILD_JOBS", SURMOUNT_1_JOBS),
    ]
}

pub fn apply_job_env(cmd: &mut Command) {
    for (key, value) in job_env() {
        cmd.env(key, value);
    }
}

/// Extra-disk vendor Nix store for this pass. Not NVMe `/nix/store`.
const EXTRA_DISK_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";

/// Fail-closed message when the chosen program is not a live file.
pub fn missing_program_message(program: &Path) -> String {
    format!("program is not a file: {}", program.display())
}

/// Spawn os-error mapping. `From<io::Error>` is `e.to_string()` and
/// omits the program. Extra-disk `.#audit-remote` ENOENT must name it.
pub fn spawn_failure_message(program: &Path, err: &io::Error) -> String {
    format!("{}: {err}", program.display())
}

fn require_program_file(program: &Path) -> Result<(), ToolError> {
    if program.is_file() {
        Ok(())
    } else {
        Err(ToolError::fail(missing_program_message(program)))
    }
}

/// Fail closed if the chosen program is not a file, then return the
/// same argv as [`nix_build_command`].
pub fn try_nix_build_command(root: &Path, nix_args: &[String]) -> Result<Command, ToolError> {
    let cmd = nix_build_command(root, nix_args);
    let program = PathBuf::from(cmd.get_program());
    require_program_file(&program)?;
    Ok(cmd)
}

/// Spawn `cmd` so os error 2 names the program path. Fail closed
/// before spawn when that path is not a file.
pub fn spawn_nix_build_command(cmd: &mut Command) -> Result<std::process::Child, ToolError> {
    let program = PathBuf::from(cmd.get_program());
    require_program_file(&program)?;
    cmd.spawn()
        .map_err(|err| ToolError::fail(spawn_failure_message(&program, &err)))
}

/// Same mapping as [`spawn_nix_build_command`] for `output()`.
pub fn command_output(cmd: &mut Command) -> Result<std::process::Output, ToolError> {
    let program = PathBuf::from(cmd.get_program());
    require_program_file(&program)?;
    cmd.output()
        .map_err(|err| ToolError::fail(spawn_failure_message(&program, &err)))
}

/// Spawn inner `nix build` for `just audit-remote` on surmount-1.
///
/// If `resolve_tool("nice")` is a live file, the program is that nice,
/// argv `-n 19`, then `resolve_tool("nix")`. If nice is not a file, the
/// program is `resolve_tool("nix")` because the unit is already nice 19.
/// Extra-disk `--store` wrap PATH can dangle after NVMe GC. Inner nix
/// is the 2.36.0 pin. Inner argv includes extra-experimental-features
/// as one token `nix-command flakes` and `extra_disk_store_nix_argv`
/// (`--store` extra-disk vendor/nix-store, empty `build-users-group`).
/// Jobs 32. `--ignore` stays absent.
///
/// Callers must use [`try_nix_build_command`] and
/// [`spawn_nix_build_command`] so a missing file or spawn os error 2
/// names that program path. `Command::spawn` mapped through
/// `ToolError` from `e.to_string()` does not.
pub fn nix_build_command(root: &Path, nix_args: &[String]) -> Command {
    let nice = crate::tool_path::resolve_tool("nice");
    let nix = crate::tool_path::resolve_tool("nix");
    let mut cmd = if nice.is_file() {
        let mut cmd = Command::new(&nice);
        cmd.env("PATH", crate::tool_path::child_path());
        cmd.args(["-n", "19"]);
        cmd.arg(&nix);
        cmd
    } else {
        let mut cmd = Command::new(&nix);
        cmd.env("PATH", crate::tool_path::child_path());
        cmd
    };
    crate::tool_path::apply_nix_library_path(&mut cmd, &nix);
    cmd.arg("--extra-experimental-features");
    cmd.arg(crate::nix_store_flags::NIX_COMMAND_FLAKES);
    cmd.args(crate::nix_store_flags::extra_disk_store_nix_argv(
        EXTRA_DISK_STORE,
    ));
    cmd.args(nix_args);
    apply_job_env(&mut cmd);
    cmd.current_dir(root);
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn option_value<'a>(args: &'a [String], key: &str) -> Option<&'a str> {
        args.windows(3).find_map(|w| {
            if w[0] == "--option" && w[1] == key {
                Some(w[2].as_str())
            } else {
                None
            }
        })
    }

    #[test]
    fn cargo_audit_args_are_max_jobs_32_and_cores_32() {
        let args = cargo_audit_nix_args("x86_64-linux");
        assert_eq!(option_value(&args, "max-jobs"), Some("32"));
        assert_eq!(option_value(&args, "cores"), Some("32"));
        assert!(
            args.iter()
                .any(|a| a == ".#checks.x86_64-linux.cargo-audit")
        );
        assert!(!args.iter().any(|a| a == "--ignore"));
        assert_ne!(option_value(&args, "max-jobs"), Some("0"));
        let joined = args.join(" ");
        assert!(joined.contains("--option max-jobs 32"));
        assert!(joined.contains("--option cores 32"));
        assert!(!joined.contains("--option max-jobs 0"));
    }

    #[test]
    fn job_env_is_32() {
        let env = job_env();
        assert_eq!(env[0], ("MAKEFLAGS", "-j32"));
        assert_eq!(env[1], ("NIX_BUILD_CORES", "32"));
        assert_eq!(env[2], ("CARGO_BUILD_JOBS", "32"));
    }

    #[test]
    fn spawn_failure_message_names_program_on_os_error_2() {
        let program = Path::new(
            "/mnt/hdd/projects/server/vendor/nix-store/nix/store/wz7l0s9y9j9dnj3dx3lvslh01abpg8m8-nix-2.36.0/bin/nix",
        );
        let err = io::Error::from_raw_os_error(2);
        let msg = spawn_failure_message(program, &err);
        assert!(msg.contains(program.to_string_lossy().as_ref()), "{msg}");
        assert!(
            msg.contains("os error 2") || msg.contains("No such file or directory"),
            "{msg}"
        );
        assert!(!msg.contains("--ignore"), "{msg}");
        let missing = Path::new("/run/surmount-audit-remote-missing-nix-build");
        assert_eq!(
            missing_program_message(missing),
            "program is not a file: /run/surmount-audit-remote-missing-nix-build"
        );
    }

    #[test]
    fn nix_build_command_emits_nice_19_and_jobs_32() {
        let args = nix_build_args(".#checks.x86_64-linux.cargo-audit");
        let cmd = nix_build_command(Path::new("/tmp"), &args);
        let program = cmd.get_program().to_string_lossy();
        let nice = crate::tool_path::resolve_tool("nice");
        let nix = crate::tool_path::resolve_tool("nix");
        let cmd_args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        if nice.is_file() {
            assert_ne!(
                program.as_ref(),
                "nice",
                "nix_build_command must not exec a PATH-only dangling nice: {program}"
            );
            assert!(
                Path::new(program.as_ref()).is_file(),
                "nix_build_command must spawn a live file, not PATH-only nice: {program}"
            );
            assert_eq!(program.as_ref(), nice.to_string_lossy().as_ref());
            assert_eq!(&cmd_args[..2], ["-n", "19"]);
            assert_eq!(cmd_args[2], nix.to_string_lossy().as_ref());
        } else {
            assert_eq!(
                program.as_ref(),
                nix.to_string_lossy().as_ref(),
                "when nice is not a file, program must be resolve_tool(\"nix\"): {program}"
            );
        }
        let extra = crate::nix_store_flags::extra_disk_store_nix_argv(EXTRA_DISK_STORE);
        assert!(
            cmd_args.windows(extra.len()).any(|w| w == extra.as_slice()),
            "inner nix argv must include extra_disk_store_nix_argv: {cmd_args:?}"
        );
        assert!(
            cmd_args
                .windows(2)
                .any(|w| w[0] == "--store" && w[1] == EXTRA_DISK_STORE),
            "inner nix argv must pass extra-disk --store: {cmd_args:?}"
        );
        assert!(
            cmd_args
                .windows(3)
                .any(|w| { w[0] == "--option" && w[1] == "build-users-group" && w[2].is_empty() }),
            "inner nix argv must pass empty build-users-group: {cmd_args:?}"
        );
        assert!(
            cmd_args.windows(2).any(|w| {
                w[0] == "--extra-experimental-features"
                    && w[1] == crate::nix_store_flags::NIX_COMMAND_FLAKES
            }),
            "inner nix argv must enable nix-command flakes as one token: {cmd_args:?}"
        );
        assert!(
            cmd_args
                .windows(3)
                .any(|w| w == ["--option", "max-jobs", "32"])
        );
        assert!(
            cmd_args
                .windows(3)
                .any(|w| w == ["--option", "cores", "32"])
        );
        assert!(
            !cmd_args
                .windows(3)
                .any(|w| w == ["--option", "max-jobs", "0"])
        );
        assert!(!cmd_args.iter().any(|a| a == "--ignore"), "{cmd_args:?}");
        let envs: Vec<(String, String)> = cmd
            .get_envs()
            .filter_map(|(k, v)| {
                Some((
                    k.to_string_lossy().into_owned(),
                    v?.to_string_lossy().into_owned(),
                ))
            })
            .collect();
        assert!(envs.iter().any(|(k, v)| k == "MAKEFLAGS" && v == "-j32"));
        assert!(
            envs.iter()
                .any(|(k, v)| k == "NIX_BUILD_CORES" && v == "32")
        );
        assert!(
            envs.iter()
                .any(|(k, v)| k == "CARGO_BUILD_JOBS" && v == "32")
        );
    }
}
