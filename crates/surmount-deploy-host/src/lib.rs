//! Operator-driven NixOS deploy driver and post-switch smoke.
//!
//! Never logs secret values. Never embeds real host IPs or keys.

mod args;
mod audit_remote_nix;
mod error;
mod flake_system;
mod keys;
mod local_on_target;
mod machine_host_local;
mod nix_236_pin;
mod nix_236_version;
mod nix_conf;
mod nix_store_flags;
mod nixos_rebuild_bin;
mod path_flake_staging;
mod paths;
mod pinned_nix;
mod recipe_batch_01;
mod recipe_batch_02;
mod recipe_batch_03;
mod recipe_batch_04;
mod recipe_batch_05;
mod run;
mod smoke;
mod smoke_unit_wait;
mod tool_path;
mod update_flakes_leave_commit_pin;
mod update_maintenance;
mod update_pin_refresh;
mod update_software_skip_pins;
mod vendor_jq_on_path;
mod vendor_recipe;

pub use args::{ALLOWED_SECRETS_KINDS, DeployOpts, Mode, USAGE, parse_args, validate_secrets_kind};
pub use audit_remote_nix::{
    command_output, missing_program_message, nix_build_args, nix_build_command,
    spawn_failure_message, spawn_nix_build_command, try_nix_build_command,
};
pub use error::ToolError;
pub use flake_system::flake_system_command;
pub use keys::{check_host_local, count_authorized_key_lines};
pub use local_on_target::{
    ExecHere, LOCAL_SHELL, already_root_on_target, extra_disk_root_local_exec, hostname_from_files,
    nix_build_dir, remote_exec_argv, remote_exec_argv_for_checkout, rsync_dest, rsync_invokes_ssh,
    same_host_checkout_skips_tree_copy,
};
pub use nix_store_flags::{
    extra_disk_store_nix_argv, extra_disk_store_nix_options, nix_store_on_config_show,
    vendor_chroot_store_nix_args,
};
pub use nixos_rebuild_bin::build_line_in_store;
pub use path_flake_staging::{
    EXTRA_DISK_PATH_FLAKE_DEST, PATH_FLAKE_STAGING_DIR, extra_disk_path_flake_dest,
    extra_disk_path_flake_ref, extra_disk_rsync_chown_args, extra_disk_rsync_exclude_args,
    extra_disk_source_tree_for_inner_nix, has_vendor_nix_store, path_colon_parts,
    vendor_guard_bash,
};
pub use paths::{
    assert_safe_token, discover_repo_root, is_path_under_root, is_public_product_path, realpath_m,
};
pub use pinned_nix::pinned_nix_executable;
pub use run::{nix_build_exit, run, tree_rsync_argv};
pub use smoke::{SMOKE_USAGE, parse_listen_to_loopback_health, run_smoke};
pub use tool_path::{default_bash_binary, default_ssh_binary, resolve_tool};
pub use update_maintenance::flake_lock_update_input_command;
pub use vendor_jq_on_path::{first_missing_vendor_tool, vendor_required_tools};
pub use vendor_recipe::{vendor_nix_command, vendor_nix_is_present};
