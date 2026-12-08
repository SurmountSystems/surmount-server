//! Extra-disk `--store` inner nix must use an extra-disk CA bundle.
//!
//! Extra-disk `--store` overlays `/nix/store`. Host
//! `/etc/ssl/certs/ca-certificates.crt` is a symlink into NVMe nss-cacert,
//! so that path dangles inside the extra-disk store. Inner nix must pass
//! `--option ssl-cert-file` at an extra-disk-readable bundle, not the host
//! dangling path.

use surmount_deploy_host::{
    build_line_in_store, extra_disk_store_nix_argv, extra_disk_store_nix_options,
    nix_store_on_config_show, vendor_chroot_store_nix_args,
};

const EXTRA_DISK_STORE: &str = "local:///mnt/hdd/projects/server/vendor/nix-store";
const EXTRA_DISK_CHROOT: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const EXTRA_DISK_SSL_CERT_FILE: &str = "/mnt/hdd/projects/server/.grok-scratch/ca-bundle.crt";
const HOST_DANGLING_CA: &str = "/etc/ssl/certs/ca-certificates.crt";

fn argv_ssl_cert_file(args: &[String]) -> Option<&str> {
    args.windows(3).find_map(|w| {
        if w[0] == "--option" && w[1] == "ssl-cert-file" {
            Some(w[2].as_str())
        } else {
            None
        }
    })
}

fn path_is_extra_disk_readable(path: &str) -> bool {
    path.starts_with("/mnt/hdd/projects/server/")
        && path != HOST_DANGLING_CA
        && !path.contains("/etc/ssl/certs/ca-certificates.crt")
}

fn shell_ssl_cert_file(cmd: &str) -> bool {
    cmd.contains(&format!(
        "--option ssl-cert-file {EXTRA_DISK_SSL_CERT_FILE}"
    )) && !cmd.contains(&format!("--option ssl-cert-file {HOST_DANGLING_CA}"))
}

#[test]
fn extra_disk_store_inner_nix_uses_extra_disk_ssl_cert_file() {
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
                shell_ssl_cert_file(line),
                "extra-disk --store nix config show must point ssl-cert-file at extra-disk CA, not the dangling host path: {line}"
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
    let cert = argv_ssl_cert_file(&args).unwrap_or_else(|| {
        panic!(
            "extra-disk --store argv must include --option ssl-cert-file at an extra-disk-readable bundle, not {HOST_DANGLING_CA}: {args:?}"
        )
    });
    assert!(
        path_is_extra_disk_readable(cert),
        "ssl-cert-file must be extra-disk-readable and must not be the dangling host CA: {cert}"
    );
    assert_eq!(cert, EXTRA_DISK_SSL_CERT_FILE, "{args:?}");
    assert!(
        args.windows(3).any(|w| {
            w[0] == "--option" && w[1] == "require-drop-supplementary-groups" && w[2] == "false"
        }),
        "must keep require-drop-supplementary-groups false: {args:?}"
    );
    assert!(
        args.windows(2)
            .any(|w| w[0] == "--extra-experimental-features" && w[1] == "nix-command flakes"),
        "must keep quoted nix-command flakes token: {args:?}"
    );

    let opts = extra_disk_store_nix_options(EXTRA_DISK_STORE);
    assert!(
        shell_ssl_cert_file(&opts),
        "extra-disk --store shell options must point ssl-cert-file at extra-disk CA: {opts}"
    );
    assert!(
        opts.contains("--option require-drop-supplementary-groups false"),
        "{opts}"
    );
    assert!(
        opts.contains("--extra-experimental-features 'nix-command flakes'"),
        "{opts}"
    );

    let with_store = build_line_in_store("path:/tmp/repo#mail-vps", Some(EXTRA_DISK_STORE));
    assert!(
        with_store.contains(&format!("--store {EXTRA_DISK_STORE}")),
        "{with_store}"
    );
    assert!(
        shell_ssl_cert_file(&with_store),
        "extra-disk --store nix build must point ssl-cert-file at extra-disk CA: {with_store}"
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
    let vendor_cert = argv_ssl_cert_file(&vendor).unwrap_or_else(|| {
        panic!(
            "vendor extra-disk --store must include --option ssl-cert-file at an extra-disk-readable bundle: {vendor:?}"
        )
    });
    assert_eq!(vendor_cert, EXTRA_DISK_SSL_CERT_FILE, "{vendor:?}");
}
