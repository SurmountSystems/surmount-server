//! Extra-disk `--store` wrap PATH must include gnused so wrap bash
//! can run `sed` on the gccarch / `/etc/nix/nix.conf` resolve path.
//! Extra-disk `--store` hides `/run/current-system`. `pkgs.coreutils`
//! does not provide `sed`. Do not wrap openssh. Prefer wrapping
//! gnused over skipping that resolve.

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
fn extra_disk_store_wrap_path_includes_gnused_so_sed_runs() {
    let wrap = include_str!("../../../nix/packages/surmount-deploy-host.nix");
    let path = deploy_host_wrap_make_bin_path(wrap);
    assert!(
        path.contains("pkgs.gnused"),
        "extra-disk --store wrap PATH must include pkgs.gnused so wrap bash can run sed: {path}"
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
        !path.contains("pkgs.openssh"),
        "do not wrap openssh: {path}"
    );
    assert!(
        !wrap.contains("pkgs.openssh"),
        "surmount-deploy-host wrap must not add pkgs.openssh"
    );

    let nix_conf = include_str!("../src/nix_conf.rs");
    assert!(
        nix_conf.contains("| sed 's/"),
        "gccarch bootstrap still uses sed; wrap PATH must supply it"
    );
    assert!(
        nix_conf.contains("cannot resolve /etc/nix/nix.conf"),
        "gccarch still resolves /etc/nix/nix.conf; wrap PATH must supply sed on that path"
    );
    assert!(
        nix_conf.contains("deploy_host_blob_has_token"),
        "gccarch still calls deploy_host_blob_has_token which pipes through sed"
    );
}
