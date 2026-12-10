//! Vendor `--store` inner nix must skip setgroups.
//!
//! Vendor/nix-store has no nix.conf that sets
//! `require-drop-supplementary-groups = false`. Inner nix must pass
//! `--option require-drop-supplementary-groups false` on the argv, same
//! class as `--extra-experimental-features 'nix-command flakes'`.

use surmount_deploy_host::{
    build_line_in_store, vendor_store_nix_argv, vendor_store_nix_options,
    nix_store_on_config_show, vendor_chroot_store_nix_args,
};

const VENDOR_STORE: &str = "local:///mnt/hdd/projects/server/vendor/nix-store";
const VENDOR_CHROOT: &str = "/mnt/hdd/projects/server/vendor/nix-store";

fn argv_skips_setgroups(args: &[String]) -> bool {
    args.windows(3).any(|w| {
        w[0] == "--option" && w[1] == "require-drop-supplementary-groups" && w[2] == "false"
    })
}

fn shell_skips_setgroups(cmd: &str) -> bool {
    cmd.contains("--option require-drop-supplementary-groups false")
}

#[test]
fn vendor_store_inner_nix_skips_setgroups() {
    let script = concat!(
        r#"deploy_host_show_jobs=$(nix config show max-jobs 2>/dev/null || true)"#,
        "\n",
        r#"deploy_host_show_cores=$(nix config show cores 2>/dev/null || true)"#,
        "\n",
        r#"deploy_host_show_daemon_features=$(nix config show system-features 2>/dev/null || true)"#,
    );
    let got = nix_store_on_config_show(script, Some(VENDOR_STORE));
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
                "vendor --store nix config show must skip setgroups: {line}"
            );
        }
    }
    assert_eq!(store_lines, 3, "{got}");
    assert!(
        got.contains(&format!("--store {VENDOR_STORE}")),
        "{got}"
    );
    let unchanged = nix_store_on_config_show(script, None);
    assert_eq!(unchanged, script);

    let args = vendor_store_nix_argv(VENDOR_STORE);
    assert!(
        args.windows(2)
            .any(|w| w[0] == "--store" && w[1] == VENDOR_STORE),
        "{args:?}"
    );
    assert!(
        argv_skips_setgroups(&args),
        "vendor --store argv must include --option require-drop-supplementary-groups false: {args:?}"
    );
    assert!(
        shell_skips_setgroups(&vendor_store_nix_options(VENDOR_STORE)),
        "vendor --store shell options must skip setgroups: {}",
        vendor_store_nix_options(VENDOR_STORE)
    );

    let with_store = build_line_in_store("path:/tmp/repo#mail-vps", Some(VENDOR_STORE));
    assert!(
        with_store.contains(&format!("--store {VENDOR_STORE}")),
        "{with_store}"
    );
    assert!(
        shell_skips_setgroups(&with_store),
        "vendor --store nix build must skip setgroups: {with_store}"
    );
    assert!(
        !with_store.contains("switch-to-configuration"),
        "{with_store}"
    );

    let vendor = vendor_chroot_store_nix_args(VENDOR_CHROOT);
    assert!(
        vendor
            .windows(2)
            .any(|w| w[0] == "--store" && w[1] == VENDOR_CHROOT),
        "{vendor:?}"
    );
    assert!(
        argv_skips_setgroups(&vendor),
        "vendor --store must include --option require-drop-supplementary-groups false: {vendor:?}"
    );
}
