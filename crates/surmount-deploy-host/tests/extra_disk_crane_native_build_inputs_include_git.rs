//! Extra-disk `--store` crane cargo-test PATH of `surmount-deploy-host`
//! must include a live git so named test
//! `update_one_flake_lock_spawn_uses_resolve_tool_not_bare_nix` does not
//! panic `flake-lock spawn PATH must contain a live git`.
//!
//! Unique remaining extra-disk drv
//! `hzcdx5gm3ccpnchxiglrqbyr68fbd3n7-surmount-deploy-host-0.1.0.drv`
//! builder exit 101. Spawn PATH in that sandbox was pkg-config, the
//! crane ssh stub, rustc, gcc, coreutils, bash, and
//! `/run/current-system/sw/bin`. No git. Extra-disk crate **build**
//! `nativeBuildInputs` (crane) may include git. That is the crate
//! builder, not wrap PATH of the installed binary.
//!
//! Do not add `pkgs.git` to wrap `makeBinPath`. Do not wrap openssh.
//! Named tests are contracts. Do not weaken
//! `update_one_flake_lock_spawn_uses_resolve_tool_not_bare_nix`.

const NAMED_MISS: &str = "flake-lock spawn PATH must contain a live git";

fn crane_common_args(wrap: &str) -> &str {
    let marker = "commonArgs = {";
    let start = wrap
        .find(marker)
        .expect("surmount-deploy-host.nix must have commonArgs");
    let after = &wrap[start..];
    let end = after
        .find("cargoArtifacts")
        .expect("cargoArtifacts follows commonArgs");
    &after[..end]
}

fn crane_native_build_inputs(wrap: &str) -> &str {
    let common = crane_common_args(wrap);
    let marker = "nativeBuildInputs = [";
    let start = common
        .find(marker)
        .expect("crane commonArgs must have nativeBuildInputs");
    let rest = &common[start..];
    let end = rest
        .find(']')
        .expect("crane nativeBuildInputs list must close");
    &rest[..=end]
}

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

fn list_has_ident(list: &str, ident: &str) -> bool {
    list.lines().any(|line| {
        let t = line.trim().trim_end_matches(',');
        t == ident
    })
}

#[test]
fn extra_disk_store_crane_native_build_inputs_include_git_not_wrap_path() {
    let wrap = include_str!("../../../nix/packages/surmount-deploy-host.nix");
    let crane = crane_native_build_inputs(wrap);
    let path = deploy_host_wrap_make_bin_path(wrap);
    let spawn = include_str!("update_flakes_uses_resolve_tool_for_nix.rs");

    assert_eq!(NAMED_MISS, "flake-lock spawn PATH must contain a live git");
    assert!(
        spawn.contains(NAMED_MISS),
        "do not weaken {NAMED_MISS}: named spawn test must keep that panic"
    );
    assert!(
        spawn.contains("update_one_flake_lock_spawn_uses_resolve_tool_not_bare_nix"),
        "named spawn test must stay"
    );
    assert!(
        spawn.contains("!wrap.contains(\"pkgs.git\")"),
        "named spawn test must still forbid wrap pkgs.git"
    );

    assert!(
        list_has_ident(crane, "git"),
        "extra-disk --store crane cargo-test nativeBuildInputs must include git so flake-lock spawn PATH contains a live git: {crane}"
    );
    assert!(
        crane.contains("surmount-deploy-host-crane-ssh.nix"),
        "crane cargo-test PATH must still include the ssh stub, not OpenSSH: {crane}"
    );
    assert!(
        !list_has_ident(crane, "pkgs.git"),
        "crane nativeBuildInputs must take callPackage git, not pkgs.git, so wrap source stays free of pkgs.git: {crane}"
    );

    assert!(
        !list_has_ident(path, "git")
            && !list_has_ident(path, "pkgs.git")
            && !list_has_ident(path, "pkgs.gitMinimal"),
        "do not add git to wrap makeBinPath of the deployed binary: {path}"
    );
    assert!(
        !wrap.contains("pkgs.git"),
        "do not wrap pkgs.git as the extra-disk GC fix: wrap PATH NVMe git dangles"
    );
    assert!(!wrap.contains("pkgs.openssh"), "do not wrap pkgs.openssh");
    assert!(
        !path.contains("pkgs.openssh"),
        "do not wrap openssh: {path}"
    );
    assert!(
        !wrap.contains("determinate-nix"),
        "inner nix must not be Determinate"
    );
}
