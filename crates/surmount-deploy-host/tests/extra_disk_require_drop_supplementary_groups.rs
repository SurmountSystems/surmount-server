//! Extra-disk `--store` inner nix must skip setgroups.
//!
//! Extra-disk vendor/nix-store has no nix.conf that sets
//! `require-drop-supplementary-groups = false`. Inner nix must pass
//! `--option require-drop-supplementary-groups false` on the argv, same
//! class as `--extra-experimental-features 'nix-command flakes'`.

use surmount_deploy_host::{
    build_line_in_store, extra_disk_store_nix_argv, extra_disk_store_nix_options,
    nix_store_on_config_show, vendor_chroot_store_nix_args,
};

const EXTRA_DISK_STORE: &str = "local:///mnt/hdd/projects/server/vendor/nix-store";
const EXTRA_DISK_CHROOT: &str = "/mnt/hdd/projects/server/vendor/nix-store";

fn argv_skips_setgroups(args: &[String]) -> bool {
    args.windows(3).any(|w| {
        w[0] == "--option" && w[1] == "require-drop-supplementary-groups" && w[2] == "false"
    })
}

fn shell_skips_setgroups(cmd: &str) -> bool {
    cmd.contains("--option require-drop-supplementary-groups false")
}

#[test]
fn extra_disk_store_inner_nix_skips_setgroups() {
    let script = concat!(
        r#"deploy_host_show_jobs=$(nix config show max-jobs 2>/dev/null || true)"#,
        "\n",
        r#"deploy_host_show_cores=$(nix config show cores 2>/dev/null || true)"#,
        "\n",
        r#"deploy_host_show_daemon_features=$(nix config show system-features 2>/dev/null || true)"#,
    );
    let got = nix_store_on_config_show(script, Some(EXTRA_DISK_STORE));
    assert!(
        !got.contains("$(nix config show"),
        "bare $(nix config show must be rewritten: {got}"
    );
    let mut store_lines = 0usize;
    for line in got.lines() {
        if line.contains("$(nix ") && line.contains("--store") {
            store_lines += 1;
            assert!(
                shell_skips_setgroups(line),
                "extra-disk --store nix config show must skip setgroups: {line}"
            );
        }
    }
    assert_eq!(store_lines, 3, "{got}");
    assert!(
        got.contains(&format!("--store {EXTRA_DISK_STORE}")),
        "{got}"
    );
    let unchanged = nix_store_on_config_show(script, None);
    assert_eq!(unchanged, script);

    let args = extra_disk_store_nix_argv(EXTRA_DISK_STORE);
    assert!(
        args.windows(2)
            .any(|w| w[0] == "--store" && w[1] == EXTRA_DISK_STORE),
        "{args:?}"
    );
    assert!(
        argv_skips_setgroups(&args),
        "extra-disk --store argv must include --option require-drop-supplementary-groups false: {args:?}"
    );
    assert!(
        shell_skips_setgroups(&extra_disk_store_nix_options(EXTRA_DISK_STORE)),
        "extra-disk --store shell options must skip setgroups: {}",
        extra_disk_store_nix_options(EXTRA_DISK_STORE)
    );

    let with_store = build_line_in_store("path:/tmp/repo#mail-vps", Some(EXTRA_DISK_STORE));
    assert!(
        with_store.contains(&format!("--store {EXTRA_DISK_STORE}")),
        "{with_store}"
    );
    assert!(
        shell_skips_setgroups(&with_store),
        "extra-disk --store nix build must skip setgroups: {with_store}"
    );
    assert!(
        !with_store.contains("switch-to-configuration"),
        "{with_store}"
    );

    let vendor = vendor_chroot_store_nix_args(EXTRA_DISK_CHROOT);
    assert!(
        vendor
            .windows(2)
            .any(|w| w[0] == "--store" && w[1] == EXTRA_DISK_CHROOT),
        "{vendor:?}"
    );
    assert!(
        argv_skips_setgroups(&vendor),
        "vendor extra-disk --store must include --option require-drop-supplementary-groups false: {vendor:?}"
    );
}
