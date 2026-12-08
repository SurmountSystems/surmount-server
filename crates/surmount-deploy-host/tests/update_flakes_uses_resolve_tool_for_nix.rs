//! `update-flakes` flake-lock spawn uses `resolve_tool("nix")`, not PATH-only
//! `Command::new("nix")`. Extra-disk `--store` wrap PATH can dangle after
//! NVMe GC. Inner nix is the 2.36.0 pin. A root extra-disk client that
//! talks to default NVMe `/nix/store` chowns that directory and gets
//! Invalid argument. Argv must reuse `extra_disk_store_nix_argv`
//! including `--store` extra-disk `vendor/nix-store` and empty
//! `build-users-group`. Inner nix flake lock execs `git`. Spawn PATH
//! must contain a live git. Wrap PATH NVMe git is not that live git.
//! Adding `pkgs.git` to wrap `makeBinPath` is the same dangling class.

use std::path::Path;

use surmount_deploy_host::{
    extra_disk_store_nix_argv, flake_lock_update_input_command, resolve_tool,
};

const EXTRA_DISK_VENDOR_NIX_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";

#[test]
fn update_one_flake_lock_spawn_uses_resolve_tool_not_bare_nix() {
    let src = include_str!("../src/update_maintenance.rs");
    let start = src.find("fn update_one_flake").expect("update_one_flake");
    let after = &src[start..];
    let next = after
        .find("\nfn run_update_software")
        .expect("run_update_software follows update_one_flake");
    let func = &after[..next];
    assert!(
        func.contains("flake_lock_update_input_command")
            || func.contains("resolve_tool(\"nix\")")
            || func.contains("crate::tool_path::resolve_tool(\"nix\")"),
        "flake-lock spawn must use resolve_tool: {func}"
    );
    assert!(
        !func.contains("Command::new(\"nix\")"),
        "flake-lock spawn must not use Command::new(\"nix\"): {func}"
    );

    let helper_start = src
        .find("pub fn flake_lock_update_input_command")
        .expect("flake_lock_update_input_command");
    let helper = &src[helper_start..start];
    assert!(
        helper.contains("resolve_tool(\"nix\")")
            || helper.contains("crate::tool_path::resolve_tool(\"nix\")"),
        "flake-lock command builder must call resolve_tool: {helper}"
    );
    assert!(
        helper.contains("extra_disk_store_nix_argv"),
        "flake-lock command builder must reuse extra_disk_store_nix_argv: {helper}"
    );
    assert!(
        !helper.contains("except_store"),
        "flake-lock command builder must not skip --store: {helper}"
    );
    assert!(
        helper.contains("flake") && helper.contains("lock") && helper.contains("--update-input"),
        "{helper}"
    );
    assert!(
        helper.contains("--extra-experimental-features")
            && (helper.contains("NIX_COMMAND_FLAKES") || helper.contains("nix-command")),
        "flake-lock command builder must enable nix-command: {helper}"
    );
    assert!(
        !helper.contains("Command::new(\"nix\")"),
        "flake-lock command builder must not use Command::new(\"nix\"): {helper}"
    );
    assert!(
        helper.contains("resolve_tool(\"git\")")
            || helper.contains("crate::tool_path::resolve_tool(\"git\")"),
        "flake-lock command builder must call resolve_tool(\"git\"): {helper}"
    );
    assert!(
        helper.contains("git_from_vendor_store") || helper.contains("child_path_with_git"),
        "flake-lock command builder must look up extra-disk vendor store git onto PATH: {helper}"
    );

    let wrap = include_str!("../../../nix/packages/surmount-deploy-host.nix");
    assert!(
        !wrap.contains("pkgs.git"),
        "do not wrap pkgs.git as the extra-disk GC fix: wrap PATH NVMe git dangles"
    );
    assert!(!wrap.contains("pkgs.openssh"), "do not wrap pkgs.openssh");

    let cmd = flake_lock_update_input_command(Path::new("/tmp"), "nixpkgs");
    let program = Path::new(cmd.get_program());
    let resolved = resolve_tool("nix");
    assert_eq!(program, resolved.as_path(), "{program:?} vs {resolved:?}");
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let extra = extra_disk_store_nix_argv(EXTRA_DISK_VENDOR_NIX_STORE);
    assert!(
        args.windows(2).any(|w| {
            w[0] == "--store"
                && w[1].contains("/mnt/hdd/projects/server")
                && w[1].contains("vendor/nix-store")
        }),
        "flake-lock argv must pass --store extra-disk vendor/nix-store: {args:?}"
    );
    assert!(
        args.windows(3)
            .any(|w| w[0] == "--option" && w[1] == "build-users-group" && w[2].is_empty()),
        "flake-lock argv must pass empty build-users-group: {args:?}"
    );
    assert!(
        args.windows(2)
            .any(|w| { w[0] == "--extra-experimental-features" && w[1] == "nix-command flakes" }),
        "flake-lock argv must pass --extra-experimental-features as one token nix-command flakes: {args:?}"
    );
    assert!(
        args.windows(4).any(|w| {
            w[0] == "flake" && w[1] == "lock" && w[2] == "--update-input" && w[3] == "nixpkgs"
        }),
        "flake-lock argv must keep flake lock --update-input: {args:?}"
    );
    assert!(
        args.windows(extra.len())
            .any(|window| window == extra.as_slice()),
        "flake-lock argv must include extra_disk_store_nix_argv including --store: {args:?}"
    );

    let path = cmd
        .get_envs()
        .find_map(|(k, v)| {
            if k == "PATH" {
                Some(v?.to_string_lossy().into_owned())
            } else {
                None
            }
        })
        .expect("flake-lock spawn must set PATH");
    let git_dir = path
        .split(':')
        .find(|dir| Path::new(dir).join("git").is_file());
    let git_dir =
        git_dir.unwrap_or_else(|| panic!("flake-lock spawn PATH must contain a live git: {path}"));
    let live_git = Path::new(git_dir).join("git");
    assert!(
        live_git.is_file(),
        "flake-lock spawn PATH must contain a live git: {live_git:?} PATH={path}"
    );
    let git = resolve_tool("git");
    if git.is_file() {
        let parent = git.parent().expect("git parent");
        assert!(
            path.split(':').any(|dir| Path::new(dir) == parent),
            "flake-lock spawn PATH must contain resolve_tool(\"git\") dir {parent:?}: {path}"
        );
    }
}
