//! Vendor `--store` inner nix must enable nix-command and flakes.
//! Vendor/nix-store has no nix.conf. Do not skip `--store`.

use surmount_deploy_host::{
    build_line_in_store, vendor_store_nix_argv, vendor_store_nix_options,
    nix_store_on_config_show, vendor_chroot_store_nix_args,
};

const VENDOR_STORE: &str = "local:///mnt/hdd/projects/server/vendor/nix-store";
const VENDOR_CHROOT: &str = "/mnt/hdd/projects/server/vendor/nix-store";

fn argv_enables_nix_command(args: &[String]) -> bool {
    args.windows(2).any(|w| {
        w[0] == "--extra-experimental-features"
            && (w[1] == "nix-command flakes" || w[1] == "nix-command")
    })
}

fn shell_enables_nix_command(cmd: &str) -> bool {
    cmd.contains("--extra-experimental-features 'nix-command flakes'")
        || cmd.contains("--extra-experimental-features nix-command")
}

#[test]
fn vendor_store_inner_nix_rewrites_enable_nix_command() {
    let script = concat!(
        r#"deploy_host_show_jobs=$(nix config show max-jobs 2>/dev/null || true)"#,
        "\n",
        r#"deploy_host_show_cores=$(nix config show cores 2>/dev/null || true)"#,
        "\n",
        r#"deploy_host_daemon_features=$(nix config show system-features 2>/dev/null || true)"#,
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
                shell_enables_nix_command(line),
                "vendor --store nix config show must enable nix-command under a store with no nix.conf: {line}"
            );
        }
    }
    assert_eq!(store_lines, 3, "{got}");
    assert!(
        got.contains(&format!("--store {VENDOR_STORE}")),
        "{got}"
    );
    assert!(got.contains("--option build-users-group ''"), "{got}");
    let unchanged = nix_store_on_config_show(script, None);
    assert_eq!(unchanged, script);

    let args = vendor_store_nix_argv(VENDOR_STORE);
    assert!(
        args.windows(2)
            .any(|w| w[0] == "--store" && w[1] == VENDOR_STORE),
        "{args:?}"
    );
    assert!(
        argv_enables_nix_command(&args),
        "vendor --store argv must enable nix-command under a store with no nix.conf: {args:?}"
    );
    assert!(
        shell_enables_nix_command(&vendor_store_nix_options(VENDOR_STORE)),
        "vendor --store shell options must enable nix-command: {}",
        vendor_store_nix_options(VENDOR_STORE)
    );

    let with_store = build_line_in_store("path:/tmp/repo#mail-vps", Some(VENDOR_STORE));
    assert!(
        with_store.contains(&format!("--store {VENDOR_STORE}")),
        "{with_store}"
    );
    assert!(
        shell_enables_nix_command(&with_store),
        "vendor --store nix build must enable nix-command: {with_store}"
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
        argv_enables_nix_command(&vendor),
        "vendor --store must enable nix-command under a store with no nix.conf: {vendor:?}"
    );
}
