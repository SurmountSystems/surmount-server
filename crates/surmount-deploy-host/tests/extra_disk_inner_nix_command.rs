//! Extra-disk `--store` inner nix must enable nix-command and flakes.
//! Extra-disk vendor/nix-store has no nix.conf. Do not skip `--store`.

use surmount_deploy_host::{
    build_line_in_store, extra_disk_store_nix_argv, extra_disk_store_nix_options,
    nix_store_on_config_show, vendor_chroot_store_nix_args,
};

const EXTRA_DISK_STORE: &str = "local:///mnt/hdd/projects/server/vendor/nix-store";
const EXTRA_DISK_CHROOT: &str = "/mnt/hdd/projects/server/vendor/nix-store";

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
fn extra_disk_store_inner_nix_rewrites_enable_nix_command() {
    let script = concat!(
        r#"deploy_host_show_jobs=$(nix config show max-jobs 2>/dev/null || true)"#,
        "\n",
        r#"deploy_host_show_cores=$(nix config show cores 2>/dev/null || true)"#,
        "\n",
        r#"deploy_host_daemon_features=$(nix config show system-features 2>/dev/null || true)"#,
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
                shell_enables_nix_command(line),
                "extra-disk --store nix config show must enable nix-command under a store with no nix.conf: {line}"
            );
        }
    }
    assert_eq!(store_lines, 3, "{got}");
    assert!(
        got.contains(&format!("--store {EXTRA_DISK_STORE}")),
        "{got}"
    );
    assert!(got.contains("--option build-users-group ''"), "{got}");
    let unchanged = nix_store_on_config_show(script, None);
    assert_eq!(unchanged, script);

    let args = extra_disk_store_nix_argv(EXTRA_DISK_STORE);
    assert!(
        args.windows(2)
            .any(|w| w[0] == "--store" && w[1] == EXTRA_DISK_STORE),
        "{args:?}"
    );
    assert!(
        argv_enables_nix_command(&args),
        "extra-disk --store argv must enable nix-command under a store with no nix.conf: {args:?}"
    );
    assert!(
        shell_enables_nix_command(&extra_disk_store_nix_options(EXTRA_DISK_STORE)),
        "extra-disk --store shell options must enable nix-command: {}",
        extra_disk_store_nix_options(EXTRA_DISK_STORE)
    );

    let with_store = build_line_in_store("path:/tmp/repo#mail-vps", Some(EXTRA_DISK_STORE));
    assert!(
        with_store.contains(&format!("--store {EXTRA_DISK_STORE}")),
        "{with_store}"
    );
    assert!(
        shell_enables_nix_command(&with_store),
        "extra-disk --store nix build must enable nix-command: {with_store}"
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
        argv_enables_nix_command(&vendor),
        "vendor extra-disk --store must enable nix-command under a store with no nix.conf: {vendor:?}"
    );
}
