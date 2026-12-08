//! `just audit-remote` `nix_build_command` spawns a live file.
//! If `resolve_tool("nice")` is a file, the program is that nice, argv
//! `-n 19`, then `resolve_tool("nix")`. If nice is not a file, the
//! program is `resolve_tool("nix")`. Extra-disk `--store` wrap PATH can
//! dangle after NVMe GC. Inner argv includes extra-disk `--store`,
//! empty `build-users-group`, and extra-experimental-features as one
//! token `nix-command flakes`. Jobs stay 32. `--ignore` stays absent.
//! A spawn os error 2 from this command must name the program path.
//! Fail closed before spawn when that path is not a file.

use std::path::{Path, PathBuf};
use std::process::Command;

use surmount_deploy_host::{
    extra_disk_store_nix_argv, missing_program_message, nix_build_args, nix_build_command,
    pinned_nix_executable, resolve_tool, spawn_failure_message, spawn_nix_build_command,
    try_nix_build_command,
};

const EXTRA_DISK_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";

#[test]
fn nix_build_command_uses_resolve_tool_for_nice_and_nix() {
    let src = include_str!("../src/audit_remote_nix.rs");
    let start = src
        .find("pub fn nix_build_command")
        .expect("nix_build_command");
    let after = &src[start..];
    let end = after[1..]
        .find("\n#[cfg(test)]")
        .or_else(|| after[1..].find("\npub fn "))
        .map(|i| i + 1)
        .unwrap_or(after.len());
    let func = &after[..end];
    assert!(
        func.contains("resolve_tool(\"nice\")"),
        "nix_build_command program must resolve nice: {func}"
    );
    assert!(
        func.contains("is_file()"),
        "nix_build_command must spawn nice only when that path is a live file: {func}"
    );
    assert!(
        func.contains("resolve_tool(\"nix\")"),
        "nix_build_command must pass resolve_tool(\"nix\"), not bare nix: {func}"
    );
    assert!(
        !func.contains("args([\"-n\", \"19\", \"nix\"])"),
        "nix_build_command must not pass bare string nix as the exec target: {func}"
    );
    assert!(
        func.contains("extra_disk_store_nix_argv"),
        "nix_build_command inner nix argv must include extra_disk_store_nix_argv: {func}"
    );
    assert!(
        func.contains("--extra-experimental-features")
            && (func.contains("NIX_COMMAND_FLAKES") || func.contains("nix-command")),
        "nix_build_command inner nix argv must enable nix-command flakes: {func}"
    );
    assert!(
        src.contains("spawn_failure_message") && src.contains("program is not a file"),
        "nix_build_command ENOENT must name the program path before or at spawn"
    );
    assert!(
        src.contains("try_nix_build_command") && src.contains("spawn_nix_build_command"),
        "nix_build_command must fail closed and map spawn os error 2 through named helpers"
    );
    let batch = include_str!("../src/recipe_batch_01.rs");
    assert!(
        batch.contains("try_nix_build_command"),
        "live audit-remote must fail closed via try_nix_build_command before spawn"
    );
    assert!(
        batch.contains("spawn_nix_build_command"),
        "live audit-remote spawn must use spawn_nix_build_command so ENOENT names the program path"
    );

    let args = nix_build_args(".#checks.x86_64-linux.cargo-audit");
    let cmd = nix_build_command(Path::new("/tmp"), &args);
    let program = cmd.get_program().to_string_lossy();
    eprintln!("QUOTE_PROGRAM={program}");
    let nice = resolve_tool("nice");
    let nix = resolve_tool("nix");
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
        assert_eq!(
            program.as_ref(),
            nice.to_string_lossy().as_ref(),
            "program must be resolve_tool(\"nice\"): {program} vs {}",
            nice.display()
        );
        assert_eq!(&cmd_args[..2], ["-n", "19"], "{cmd_args:?}");
        assert_eq!(
            cmd_args[2],
            nix.to_string_lossy(),
            "nix argv must be resolve_tool(\"nix\"): {}",
            cmd_args[2]
        );
        if pinned_nix_executable().is_some() {
            assert_ne!(
                cmd_args[2], "nix",
                "when a pin exists, nix must not be the bare string nix"
            );
        }
    } else {
        assert_eq!(
            program.as_ref(),
            nix.to_string_lossy().as_ref(),
            "when nice is not a file, program must be resolve_tool(\"nix\"): {program}"
        );
        if nix.is_file() {
            assert!(
                Path::new(program.as_ref()).is_file(),
                "no-nice branch must still spawn a live file: {program}"
            );
        }
    }
    let extra = extra_disk_store_nix_argv(EXTRA_DISK_STORE);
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
            .any(|w| w[0] == "--option" && w[1] == "build-users-group" && w[2].is_empty()),
        "inner nix argv must pass empty build-users-group: {cmd_args:?}"
    );
    assert!(
        cmd_args
            .windows(2)
            .any(|w| { w[0] == "--extra-experimental-features" && w[1] == "nix-command flakes" }),
        "inner nix argv must pass extra-experimental-features as one token nix-command flakes: {cmd_args:?}"
    );
    assert!(
        cmd_args
            .windows(3)
            .any(|w| w == ["--option", "max-jobs", "32"]),
        "{cmd_args:?}"
    );
    assert!(
        cmd_args
            .windows(3)
            .any(|w| w == ["--option", "cores", "32"]),
        "{cmd_args:?}"
    );
    assert!(
        !cmd_args
            .windows(3)
            .any(|w| w == ["--option", "max-jobs", "0"]),
        "{cmd_args:?}"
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

    let enoent = std::io::Error::from_raw_os_error(2);
    let enoent_msg = spawn_failure_message(Path::new(program.as_ref()), &enoent);
    assert!(
        enoent_msg.contains(program.as_ref()),
        "ENOENT from nix_build_command must name the program path, got {enoent_msg}"
    );
    assert!(
        enoent_msg.contains("os error 2") || enoent_msg.contains("No such file or directory"),
        "ENOENT mapping must keep the os error, got {enoent_msg}"
    );
    assert!(
        !enoent_msg.contains("--ignore"),
        "ENOENT mapping must not invent --ignore: {enoent_msg}"
    );
    match try_nix_build_command(Path::new("/tmp"), &args) {
        Ok(_) => {
            assert!(
                Path::new(program.as_ref()).is_file(),
                "try_nix_build_command Ok means the program is a file: {program}"
            );
        }
        Err(err) => {
            let closed = err.to_string();
            assert!(
                closed.contains(program.as_ref()),
                "fail closed before spawn must name the program path, got {closed}"
            );
            assert_eq!(closed, missing_program_message(Path::new(program.as_ref())));
        }
    }
    let missing = PathBuf::from("/run/surmount-audit-remote-missing-nix-build");
    assert!(!missing.is_file(), "{}", missing.display());
    let mut missing_cmd = Command::new(&missing);
    let err = spawn_nix_build_command(&mut missing_cmd)
        .expect_err("missing program must fail closed before spawn");
    let err_s = err.to_string();
    assert!(
        err_s.contains(missing.to_string_lossy().as_ref()),
        "fail-closed ENOENT must name the program path: {err_s}"
    );
    assert_eq!(err_s, missing_program_message(&missing));
}
