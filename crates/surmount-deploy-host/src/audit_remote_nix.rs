//! Nix argv for `just audit-remote` on surmount-1.
//!
//! `--option max-jobs 0` disables local builds. That is the laptop
//! ssh-ng client gate. On surmount-1 it cannot build
//! `cargo-vendor-dir.drv`. A working scan used `--option max-jobs 32
//! --option cores 32` against `.#checks.x86_64-linux.cargo-audit`.
//! Cap is 32. Do not raise it. Do not drop it.

use std::path::Path;
use std::process::Command;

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

/// `nice -n 19 nix <args...>`. Builder work stays idle-class.
pub fn nix_build_command(root: &Path, nix_args: &[String]) -> Command {
    let mut cmd = Command::new("nice");
    cmd.args(["-n", "19", "nix"]);
    cmd.args(nix_args);
    apply_job_env(&mut cmd);
    cmd.current_dir(root);
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn nix_build_command_emits_nice_19_and_jobs_32() {
        let args = nix_build_args(".#checks.x86_64-linux.cargo-audit");
        let cmd = nix_build_command(Path::new("/tmp"), &args);
        assert_eq!(cmd.get_program(), "nice");
        let cmd_args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(&cmd_args[..3], ["-n", "19", "nix"]);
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
