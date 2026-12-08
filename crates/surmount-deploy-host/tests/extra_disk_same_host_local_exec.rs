//! Extra-disk `--store` same-host dry-run must local-exec.
//!
//! `nix --store local://... run` bind-mounts the extra-disk store and can
//! hide `/etc/hostname` (that store `etc/` has no hostname file). The wrap
//! PATH has no `ssh`. Root on `/mnt/hdd/projects/server` must not spawn
//! `ssh`. Horizon still does. This file does not read a private key.

use std::path::Path;

use surmount_deploy_host::{
    ExecHere, LOCAL_SHELL, already_root_on_target, default_ssh_binary, extra_disk_root_local_exec,
    hostname_from_files, remote_exec_argv_for_checkout, same_host_checkout_skips_tree_copy,
    tree_rsync_argv,
};

const CHECKOUT: &str = "/mnt/hdd/projects/server";
const TARGET: &str = "root@surmount-1";
const REMOTE_DIR: &str = "/root/surmount-server";
const LAPTOP: &str = "/home/hunter/Projects/surmount/surmount-server";

fn here(hostname: &str, euid: u32) -> ExecHere<'_> {
    ExecHere { hostname, euid }
}

fn bash_s() -> [&'static str; 2] {
    [LOCAL_SHELL, "-s"]
}

fn plan(hostname: &str, euid: u32, checkout: &str) -> Vec<String> {
    let extra = vec!["-i".to_string(), "/root/.ssh/id_ed25519".to_string()];
    remote_exec_argv_for_checkout(
        "ssh",
        &extra,
        TARGET,
        &bash_s(),
        LOCAL_SHELL,
        here(hostname, euid),
        checkout,
    )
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
    assert_eq!(
        argv.first().map(String::as_str),
        Some(LOCAL_SHELL),
        "{argv:?}"
    );
}

#[test]
fn extra_disk_store_same_host_dry_run_does_not_spawn_ssh() {
    // Extra-disk chroot: /etc/hostname missing, kernel name still surmount-1.
    assert_eq!(hostname_from_files("", "surmount-1\n"), "surmount-1");
    assert_eq!(hostname_from_files("surmount-1\n", "ignored"), "surmount-1");
    assert_eq!(hostname_from_files("  ", "surmount-1"), "surmount-1");
    assert_eq!(hostname_from_files("", ""), "");

    let chroot = here("", 0);
    assert!(
        !already_root_on_target(TARGET, chroot),
        "empty hostname still refuses the generic already-root check"
    );
    assert!(
        extra_disk_root_local_exec(TARGET, chroot, CHECKOUT),
        "root on the extra-disk checkout must local-exec"
    );
    assert!(
        !extra_disk_root_local_exec("nixbuilder@surmount-1", chroot, CHECKOUT),
        "nixbuilder is not a root login"
    );

    let argv = plan("", 0, CHECKOUT);
    assert_eq!(argv, vec![LOCAL_SHELL.to_string(), "-s".to_string()]);
    assert_local_no_ssh(&argv);

    let rsync = tree_rsync_argv(Path::new(CHECKOUT), TARGET, REMOTE_DIR, chroot);
    assert!(
        rsync.is_none(),
        "must not rsync the extra-disk tree: {rsync:?}"
    );
    assert!(same_host_checkout_skips_tree_copy(CHECKOUT, TARGET, chroot));
}

#[test]
fn extra_disk_store_sandbox_without_root_euid_still_local_execs() {
    // extra-disk `--store` nix run can map a non-zero euid. The process is
    // still on the mail host checkout. Do not spawn ssh.
    let sandbox = here("", 30001);
    assert!(
        extra_disk_root_local_exec(TARGET, sandbox, CHECKOUT),
        "extra-disk --store sandbox must local-exec even when euid is not 0"
    );
    let argv = plan("", 30001, CHECKOUT);
    assert_eq!(argv, vec![LOCAL_SHELL.to_string(), "-s".to_string()]);
    assert_local_no_ssh(&argv);
}

#[test]
fn horizon_still_spawns_ssh_when_local_exec_cannot_apply() {
    assert!(!extra_disk_root_local_exec(
        TARGET,
        here("horizon", 0),
        LAPTOP
    ));
    let argv = plan("horizon", 0, LAPTOP);
    assert_eq!(argv.first().map(String::as_str), Some("ssh"), "{argv:?}");
    assert!(argv.iter().any(|arg| arg == TARGET), "{argv:?}");
    assert!(
        argv.iter().any(|arg| arg.contains("id_ed25519")),
        "{argv:?}"
    );
}

#[test]
fn ssh_binary_resolves_when_local_exec_cannot_apply() {
    let ssh = default_ssh_binary();
    assert!(
        ssh.is_file(),
        "ssh must resolve to a real binary when local-exec cannot apply: {}",
        ssh.display()
    );
    let name = ssh.file_name().and_then(|n| n.to_str()).unwrap_or("");
    assert_eq!(name, "ssh", "{}", ssh.display());
}
