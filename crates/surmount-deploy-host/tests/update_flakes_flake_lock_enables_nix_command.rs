//! Extra-disk `--store` inner nix 2.36.0 has no nix.conf. `update-flakes`
//! `nix flake lock --update-input` must pass `--extra-experimental-features`
//! with nix-command and flakes on argv.

use std::path::Path;

use surmount_deploy_host::flake_lock_update_input_command;

fn argv_enables_nix_command(args: &[String]) -> bool {
    args.windows(2).any(|w| {
        w[0] == "--extra-experimental-features"
            && (w[1] == "nix-command flakes" || w[1] == "nix-command")
    })
}

fn argv_enables_flakes(args: &[String]) -> bool {
    args.windows(2).any(|w| {
        w[0] == "--extra-experimental-features"
            && (w[1] == "nix-command flakes"
                || w[1].split_whitespace().any(|feature| feature == "flakes"))
    })
}

#[test]
fn update_flakes_flake_lock_argv_enables_nix_command() {
    let src = include_str!("../src/update_maintenance.rs");
    let helper_start = src
        .find("pub fn flake_lock_update_input_command")
        .expect("flake_lock_update_input_command");
    let helper_end = src[helper_start..]
        .find("\nfn update_one_flake")
        .expect("update_one_flake follows flake_lock_update_input_command");
    let helper = &src[helper_start..helper_start + helper_end];
    assert!(
        helper.contains("--extra-experimental-features"),
        "flake-lock spawn must pass --extra-experimental-features: {helper}"
    );
    assert!(
        helper.contains("NIX_COMMAND_FLAKES") || helper.contains("nix-command"),
        "flake-lock spawn must enable nix-command: {helper}"
    );

    let cmd = flake_lock_update_input_command(Path::new("/tmp"), "nixpkgs");
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert!(
        argv_enables_nix_command(&args),
        "update-flakes flake-lock argv must enable nix-command: {args:?}"
    );
    assert!(
        argv_enables_flakes(&args),
        "update-flakes flake-lock argv must enable flakes: {args:?}"
    );
    assert!(
        args.windows(2)
            .any(|w| w[0] == "--update-input" && w[1] == "nixpkgs"),
        "{args:?}"
    );
    assert!(args.iter().any(|a| a == "flake"), "{args:?}");
    assert!(args.iter().any(|a| a == "lock"), "{args:?}");
}
