//! Extra-disk `--store` wrap PATH must include systemd so wrap bash
//! can run `systemctl` for the gccarch nix-daemon restart.
//! Extra-disk `--store` hides `/run/current-system`. Live NVMe
//! systemd is not visible under extra-disk `--store`. Do not wrap
//! openssh. Prefer wrapping systemd over skipping gccarch.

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
fn extra_disk_store_wrap_path_includes_systemd_so_systemctl_runs() {
    let wrap = include_str!("../../../nix/packages/surmount-deploy-host.nix");
    let path = deploy_host_wrap_make_bin_path(wrap);
    assert!(
        path.contains("pkgs.systemd"),
        "extra-disk --store wrap PATH must include pkgs.systemd so wrap bash can run systemctl: {path}"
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
        path.contains("pkgs.gnugrep"),
        "wrap PATH must still include pkgs.gnugrep: {path}"
    );
    assert!(
        path.contains("pkgs.util-linux"),
        "wrap PATH must still include pkgs.util-linux: {path}"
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
        nix_conf.contains("systemctl"),
        "gccarch still restarts nix-daemon with systemctl; wrap PATH must supply it"
    );
    assert!(
        nix_conf.contains("nix-daemon restart failed"),
        "gccarch still fail-closes when systemctl restart fails; wrap PATH must supply systemctl on that path"
    );
}
