//! Extra-disk `--store` local-exec must not spawn ssh, even when
//! `discover_repo_root` is the Nix store copy of the tree and
//! `/etc/hostname` is missing. Local-exec argv0 is a real bash, not
//! the wrap PATH's missing `ssh`. This file does not read a private key.

use std::path::Path;

use surmount_deploy_host::{
    ExecHere, LOCAL_SHELL, already_root_on_target, default_bash_binary, extra_disk_root_local_exec,
    remote_exec_argv_for_checkout,
};

const TARGET: &str = "root@surmount-1";
const STORE_COPY: &str = "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-source";

fn here(hostname: &str, euid: u32) -> ExecHere<'_> {
    ExecHere { hostname, euid }
}

fn bash_s() -> [&'static str; 2] {
    [LOCAL_SHELL, "-s"]
}

fn assert_local_no_ssh(argv: &[String]) {
    assert!(
        argv.iter().all(|arg| {
            arg != "ssh"
                && arg != "--"
                && arg != "-i"
                && !arg.contains("id_ed25519")
                && !arg.contains('@')
        }),
        "{argv:?}"
    );
}

#[test]
fn extra_disk_chroot_store_path_checkout_still_local_execs() {
    let chroot = here("", 0);
    assert!(
        !already_root_on_target(TARGET, chroot),
        "empty hostname still refuses the generic already-root check"
    );
    assert!(
        extra_disk_root_local_exec(TARGET, chroot, STORE_COPY),
        "root with hidden hostname must local-exec even when checkout is the store copy"
    );
    assert!(
        !extra_disk_root_local_exec("nixbuilder@surmount-1", chroot, STORE_COPY),
        "nixbuilder is not a root login"
    );

    let extra = vec!["-i".to_string(), "/root/.ssh/id_ed25519".to_string()];
    let argv = remote_exec_argv_for_checkout(
        "ssh",
        &extra,
        TARGET,
        &bash_s(),
        LOCAL_SHELL,
        chroot,
        STORE_COPY,
    );
    assert_eq!(
        argv.first().map(String::as_str),
        Some(LOCAL_SHELL),
        "{argv:?}"
    );
    assert_eq!(argv.get(1).map(String::as_str), Some("-s"), "{argv:?}");
    assert_local_no_ssh(&argv);
}

#[test]
fn local_exec_bash_s_uses_the_resolved_shell_not_ssh() {
    let chroot = here("", 0);
    let extra = vec!["-i".to_string(), "/root/.ssh/id_ed25519".to_string()];
    let argv = remote_exec_argv_for_checkout(
        "ssh",
        &extra,
        TARGET,
        &bash_s(),
        "/resolved/bash",
        chroot,
        STORE_COPY,
    );
    assert_eq!(
        argv.first().map(String::as_str),
        Some("/resolved/bash"),
        "{argv:?}"
    );
    assert_eq!(argv.get(1).map(String::as_str), Some("-s"), "{argv:?}");
    assert_local_no_ssh(&argv);
}

#[test]
fn default_bash_binary_is_an_executable_named_bash() {
    let bash = default_bash_binary();
    assert!(
        bash.is_file(),
        "local-exec must resolve a real bash, not a missing ssh: {}",
        bash.display()
    );
    let name = bash.file_name().and_then(|n| n.to_str()).unwrap_or("");
    assert_eq!(name, "bash", "{}", bash.display());
    assert_ne!(name, "ssh", "{}", bash.display());
    let _ = Path::new("/run/current-system/sw/bin/bash");
}

#[test]
fn extra_disk_store_copy_without_root_euid_still_local_execs() {
    let sandbox = here("", 30001);
    assert!(
        extra_disk_root_local_exec(TARGET, sandbox, STORE_COPY),
        "extra-disk --store sandbox must local-exec even when euid is not 0"
    );
    let extra = vec!["-i".to_string(), "/root/.ssh/id_ed25519".to_string()];
    let argv = remote_exec_argv_for_checkout(
        "ssh",
        &extra,
        TARGET,
        &bash_s(),
        "/resolved/bash",
        sandbox,
        STORE_COPY,
    );
    assert_eq!(
        argv.first().map(String::as_str),
        Some("/resolved/bash"),
        "{argv:?}"
    );
    assert_local_no_ssh(&argv);
}

#[test]
fn horizon_with_a_hostname_still_spawns_ssh_for_a_store_copy() {
    let extra = vec!["-i".to_string(), "/root/.ssh/id_ed25519".to_string()];
    let argv = remote_exec_argv_for_checkout(
        "ssh",
        &extra,
        TARGET,
        &bash_s(),
        LOCAL_SHELL,
        here("horizon", 0),
        STORE_COPY,
    );
    assert_eq!(argv.first().map(String::as_str), Some("ssh"), "{argv:?}");
    assert!(argv.iter().any(|arg| arg == TARGET), "{argv:?}");
}
