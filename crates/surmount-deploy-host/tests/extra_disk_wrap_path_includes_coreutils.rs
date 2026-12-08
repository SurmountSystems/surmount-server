//! Extra-disk `--store` wrap PATH must include coreutils so wrap bash
//! can run `mkdir` for host-local. Extra-disk `--store` hides
//! `/run/current-system`. Do not wrap openssh. Prefer wrapping
//! coreutils over skipping `ssh_run` of `mkdir -p`.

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
fn extra_disk_store_wrap_path_includes_coreutils_so_mkdir_runs() {
    let wrap = include_str!("../../../nix/packages/surmount-deploy-host.nix");
    let path = deploy_host_wrap_make_bin_path(wrap);
    assert!(
        path.contains("pkgs.coreutils"),
        "extra-disk --store wrap PATH must include pkgs.coreutils so wrap bash can run mkdir: {path}"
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

    let run = include_str!("../src/run.rs");
    assert!(
        run.contains("mkdir -p {}"),
        "ssh_run host-local still uses mkdir; wrap PATH must supply it"
    );
    assert!(
        run.contains("ssh_run("),
        "host-local mkdir still goes through ssh_run"
    );
}
