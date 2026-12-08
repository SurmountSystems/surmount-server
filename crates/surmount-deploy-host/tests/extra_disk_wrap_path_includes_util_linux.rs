//! Extra-disk `--store` wrap PATH must include util-linux so wrap bash
//! can run `mount` on the gccarch / nix.conf bind-mount path.
//! Extra-disk `--store` hides `/run/current-system`. `pkgs.gnused`
//! does not provide `mount`. Live NVMe util-linux is not visible
//! under extra-disk `--store`. Do not wrap openssh. Prefer wrapping
//! util-linux over skipping that bind-mount.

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
fn extra_disk_store_wrap_path_includes_util_linux_so_mount_runs() {
    let wrap = include_str!("../../../nix/packages/surmount-deploy-host.nix");
    let path = deploy_host_wrap_make_bin_path(wrap);
    assert!(
        path.contains("pkgs.util-linux"),
        "extra-disk --store wrap PATH must include pkgs.util-linux so wrap bash can run mount: {path}"
    );
    assert!(
        path.contains("pkgs.coreutils"),
        "wrap PATH must still include pkgs.coreutils: {path}"
    );
    assert!(
        path.contains("pkgs.bash"),
        "wrap PATH must still include pkgs.bash: {path}"
    );
    assert!(
        path.contains("pkgs.gnused"),
        "wrap PATH must still include pkgs.gnused: {path}"
    );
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
        nix_conf.contains("mount --bind"),
        "gccarch still bind-mounts the rewritten conf; wrap PATH must supply mount"
    );
    assert!(
        nix_conf.contains("findmnt -n -o SOURCE"),
        "gccarch still uses findmnt; wrap PATH must supply util-linux"
    );
    assert!(
        nix_conf.contains("bind-mount of nix.conf failed"),
        "gccarch still fail-closes when the bind-mount fails; wrap PATH must supply mount on that path"
    );
}
