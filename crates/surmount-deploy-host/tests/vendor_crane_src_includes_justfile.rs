//! Vendor `--store` crane src of `surmount-deploy-host` must keep the
//! repo `justfile`. `filterCargoSources` drops files with no suffix.
//! Dest-contract `unsigned_vendor_cargo_not_imported.rs` still
//! `include_str!("../../../justfile")`. Do not weaken that dest-contract.
//!
//! Unique remaining vendor drv
//! `4rky6ch5cc4pyh333jnsn10m7l889p8g-surmount-deploy-host-0.1.0.drv`
//! builder exit 101, START=`2026-12-08T06:24:21Z` END=`2026-12-08T06:24:41Z`
//! EXIT=1:
//!
//! ```text
//! error: couldn't read `crates/surmount-deploy-host/tests/../../../justfile`: No such file or directory (os error 2)
//!   --> crates/surmount-deploy-host/tests/unsigned_vendor_cargo_not_imported.rs:20:20
//!    |
//! 20 |     let justfile = include_str!("../../../justfile");
//! ```
//!
//! Dependents `xy9skwakfa3vjdzr8bap29400ia12l36-surmount-deploy-host.drv`
//! were 1 dependency failed, not extra unique remaining. Do not wrap
//! `pkgs.openssh`. Do not set `require-sigs` false. Do not use flake ref
//! `path:/mnt/hdd/projects/server`.

const UNIQUE_REMAINING: &str = concat!(
    "couldn't read `crates/surmount-deploy-host/tests/../../../justfile`: ",
    "No such file or directory (os error 2)"
);

const UNSIGNED_INCLUDE: &str = "include_str!(\"../../../justfile\")";
const JUSTFILE_FILTER: &str = "baseNameOf path == \"justfile\"";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";

fn crane_src_filter(wrap: &str) -> &str {
    let marker = "src = lib.cleanSourceWith {";
    let start = wrap
        .find(marker)
        .expect("surmount-deploy-host.nix must have cleanSourceWith src");
    let after = &wrap[start..];
    let end = after
        .find("commonArgs = {")
        .expect("commonArgs follows crane src");
    &after[..end]
}

fn non_comment_text(text: &str) -> String {
    text.lines()
        .filter(|line| !line.trim().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn vendor_crane_src_filter_includes_repo_justfile() {
    let wrap = include_str!("../../../nix/packages/surmount-deploy-host.nix");
    let unsigned = include_str!("deploy_pipeline_contract.rs");
    let filter = non_comment_text(crane_src_filter(wrap));

    assert_eq!(
        UNIQUE_REMAINING,
        concat!(
            "couldn't read `crates/surmount-deploy-host/tests/../../../justfile`: ",
            "No such file or directory (os error 2)"
        )
    );
    assert!(
        unsigned.contains(UNSIGNED_INCLUDE),
        "do not weaken unsigned dest-contract {UNSIGNED_INCLUDE}; unique remaining was {UNIQUE_REMAINING}"
    );
    assert!(
        unsigned.contains("fn just_deploy_recipes_are_one_nix_run_builders_empty_line()")
            && unsigned.contains("UNIQUE_UNSIGNED_CARGO"),
        "unsigned vendor cargo dest-contract (deploy_pipeline_contract.rs) named test must stay"
    );
    assert!(
        filter.contains("filterCargoSources"),
        "crane src must still start from filterCargoSources: {filter}"
    );
    assert!(
        filter.contains(JUSTFILE_FILTER),
        "vendor crane src filter must keep repo justfile ({JUSTFILE_FILTER}); unique remaining {UNIQUE_REMAINING}: {filter}"
    );
    assert!(!wrap.contains("pkgs.openssh"), "do not wrap pkgs.openssh");
    assert!(
        !wrap.contains("require-sigs"),
        "do not set require-sigs false"
    );
    assert!(
        !wrap.contains(&format!("{FORBIDDEN_PATH_FLAKE}\"")),
        "forbidden vendor checkout flake ref {FORBIDDEN_PATH_FLAKE}"
    );
}
