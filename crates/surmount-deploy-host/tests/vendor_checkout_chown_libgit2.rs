//! The horizon-driven pipeline must never make Nix fetch the vendor
//! checkout as a Git flake (`git+file:///mnt/hdd/projects/server`), so
//! libgit2 can never refuse that checkout as "not owned by current user".
//! It builds from the staged `path:/root/surmount-path-flake` instead,
//! and it must never chown `vendor/` (the vendor Nix store).
//!
//! Unique remaining this dest-contract would have caught (quoted vendor
//! helper `nix --store vendor run .#surmount-deploy-host -- --dry-run`
//! CWD `/mnt/hdd/projects/server`, flake `.`, NIX_STORE unset, User=root,
//! checkout owned by uid 1000 after rsync `-a`):
//!
//! EXIT=1 START=`2026-12-08T07:28:05Z` END=`2026-12-08T07:28:06Z`
//!
//! ```text
//! error:
//!        ... while fetching the input 'git+file:///mnt/hdd/projects/server'
//!
//!        error: opening Git repository "/mnt/hdd/projects/server": repository path '/mnt/hdd/projects/server' is not owned by current user (libgit2 error code = 7)
//! ```
//!
//! Law now: the old vendor branch that chowned the checkout and ran
//! `nix run .#` from it is retired. The staged flake is a root-owned 0700
//! directory made by `nix/deploy-rs-stage-path-flake.sh` (rsync
//! `--no-owner --no-group`, `vendor/` and `.git` excluded). Do not set
//! `require-sigs` false. Do not wrap `pkgs.openssh`. Do not use flake ref
//! `path:/mnt/hdd/projects/server`. Do not exec nested
//! `run .#deploy-dry-run`. Do not chown `vendor/`.

const UNIQUE_REMAINING: &str = concat!(
    "opening Git repository \"/mnt/hdd/projects/server\": ",
    "repository path '/mnt/hdd/projects/server' is not owned by current user ",
    "(libgit2 error code = 7)"
);

const GIT_FILE_CHECKOUT: &str = "git+file:///mnt/hdd/projects/server";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";
const STAGED_FLAKE: &str = "path:/root/surmount-path-flake#";
const STAGE_SCRIPT: &str = "nix/deploy-rs-stage-path-flake.sh";

/// Production half of deploy_pipeline.rs (the shared deploy path).
fn driver_text() -> &'static str {
    include_str!("../src/deploy_pipeline.rs")
        .split("#[cfg(test)]")
        .next()
        .unwrap_or("")
}

fn just_text() -> &'static str {
    include_str!("../../../justfile")
}

fn stage_script_text() -> &'static str {
    include_str!("../../../nix/deploy-rs-stage-path-flake.sh")
}

fn non_comment_text(text: &str) -> String {
    text.lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

fn assert_no_git_checkout_fetch(text: &str, source: &str) {
    let body = non_comment_text(text);
    assert!(
        !body.contains(GIT_FILE_CHECKOUT),
        "{source} must not fetch the vendor checkout as a Git flake ({UNIQUE_REMAINING})"
    );
    assert!(
        !body.contains(FORBIDDEN_PATH_FLAKE),
        "{source} must not use flake ref {FORBIDDEN_PATH_FLAKE} (copies vendor/nix-store into the Nix store)"
    );
    assert!(
        body.contains(&format!(
            "{STAGED_FLAKE}deploy.nodes.mail-vps.profiles.system.path"
        )),
        "{source} must build the activatable path from the staged flake {STAGED_FLAKE} (not a git+file checkout): {UNIQUE_REMAINING}"
    );
    assert!(
        body.contains(STAGE_SCRIPT),
        "{source} must stage the flake with {STAGE_SCRIPT} before it builds"
    );
    assert!(
        !body.contains("run .#deploy-dry-run") && !body.contains("run .#deploy-rs-switch"),
        "{source} must not exec nested run .#deploy-dry-run or the retired run .#deploy-rs-switch"
    );
    assert!(
        !body.contains("require-sigs") && !body.contains("pkgs.openssh"),
        "{source} must not set require-sigs false or wrap pkgs.openssh"
    );
    for line in body.lines() {
        if line.contains("chown") {
            assert!(
                !line.contains("/vendor") && !line.contains("$checkout/vendor"),
                "{source} must never chown vendor/ (the vendor Nix store): {line}"
            );
        }
    }
}

#[test]
fn vendor_helper_and_branch_chown_checkout_not_vendor_for_libgit2() {
    assert_eq!(
        UNIQUE_REMAINING,
        concat!(
            "opening Git repository \"/mnt/hdd/projects/server\": ",
            "repository path '/mnt/hdd/projects/server' is not owned by current user ",
            "(libgit2 error code = 7)"
        )
    );
    assert_no_git_checkout_fetch(driver_text(), "deploy_pipeline.rs");
    let just = non_comment_text(just_text());
    assert!(
        !just.contains(GIT_FILE_CHECKOUT) && !just.contains(FORBIDDEN_PATH_FLAKE),
        "justfile must not fetch the vendor checkout as a flake ({UNIQUE_REMAINING})"
    );

    // The staged tree is root-owned and never carries vendor/ or .git.
    let stage = stage_script_text();
    assert!(
        stage.contains("--no-owner --no-group")
            && stage.contains("--delete-excluded")
            && stage.contains("chmod 0700 -- \"$staging\""),
        "stage script must stage a root-owned 0700 tree without copying checkout ownership; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        stage.contains("for p in vendor .git target crates/target; do"),
        "stage script must still refuse a staged tree holding vendor/, .git or target/"
    );
}
