//! Extra-disk `--store` wrap must resolve a real nix.conf so
//! gccarch-x86-64-v3 can start. Extra-disk `--store` overlays `/nix/store`,
//! so host `/etc/nix/nix.conf` may dangle into the live NVMe store.
//! Extra-disk store already has nix.conf at three paths. Prefer those
//! files, or `NIX_CONF_DIR`, over skipping gccarch. Do not wrap openssh.

const EXTRA_DISK_NIX_CONF_PATHS: [&str; 3] = [
    "/mnt/hdd/projects/server/vendor/nix-store/nix.conf",
    "/mnt/hdd/projects/server/vendor/nix-store/etc/nix/nix.conf",
    "/mnt/hdd/projects/server/vendor/nix-store/nix/etc/nix/nix.conf",
];

fn deploy_host_wrap_make_bin_path(wrap: &str) -> &str {
    let marker = "wrapProgram $out/bin/surmount-deploy-host \\";
    let start = wrap.find(marker).expect("surmount-deploy-host wrapProgram");
    let after = &wrap[start..];
    let smoke = after.find("wrapProgram $out/bin/surmount-deploy-host-post-switch-smoke");
    let deploy_wrap = match smoke {
        Some(i) => &after[..i],
        None => after,
    };
    let list_start = deploy_wrap
        .find("lib.makeBinPath [")
        .expect("deploy-host makeBinPath");
    let rest = &deploy_wrap[list_start..];
    let list_end = rest.find(']').expect("deploy-host makeBinPath close");
    &rest[..=list_end]
}

#[test]
fn extra_disk_store_wrap_resolves_nix_conf_so_gccarch_can_start() {
    let wrap = include_str!("../../../nix/packages/surmount-deploy-host.nix");
    let path = deploy_host_wrap_make_bin_path(wrap);
    assert!(
        !path.contains("pkgs.openssh"),
        "do not wrap openssh: {path}"
    );
    assert!(
        !wrap.contains("pkgs.openssh"),
        "surmount-deploy-host wrap must not add pkgs.openssh"
    );

    let nix_conf = include_str!("../src/nix_conf.rs");
    assert!(
        nix_conf.contains("gccarch-x86-64-v3"),
        "do not skip gccarch resolve"
    );
    assert!(
        nix_conf.contains("cannot resolve /etc/nix/nix.conf"),
        "gccarch still fail-closes when no readable nix.conf exists"
    );
    assert!(
        nix_conf.contains("deploy_host_resolve_nix_conf"),
        "extra-disk --store wrap must resolve nix.conf with deploy_host_resolve_nix_conf, not only readlink -f /etc/nix/nix.conf"
    );
    assert!(
        nix_conf.contains("store_conf=$(deploy_host_resolve_nix_conf)"),
        "gccarch driver must call deploy_host_resolve_nix_conf so extra-disk --store wrap can start gccarch"
    );
    assert!(
        nix_conf.contains("NIX_CONF_DIR"),
        "extra-disk --store wrap must try NIX_CONF_DIR when host /etc/nix/nix.conf cannot be resolved"
    );
    for extra in EXTRA_DISK_NIX_CONF_PATHS {
        assert!(
            nix_conf.contains(extra),
            "extra-disk --store wrap must try extra-disk nix.conf already on disk: {extra}"
        );
    }
    assert!(
        nix_conf.contains("deploy_host_rewrite_conf"),
        "gccarch still rewrites a real nix.conf; do not skip that resolve"
    );
    assert!(
        nix_conf.contains("mount --bind"),
        "gccarch still bind-mounts the rewritten conf"
    );
    assert!(
        nix_conf.contains("systemctl restart nix-daemon"),
        "gccarch still restarts the daemon after a rewrite"
    );
}
