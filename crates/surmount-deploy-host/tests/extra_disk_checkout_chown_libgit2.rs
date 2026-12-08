//! Extra-disk helper and extra-disk branch of
//! `nix/deploy-dry-run-horizon.nix` must chown the extra-disk checkout
//! (not `vendor/`) to the extra-disk Nix user (root) before they fetch
//! the checkout as a Git flake. `nix run .#` from that checkout is
//! internally `git+file:///mnt/hdd/projects/server`. rsync `-a` leaves
//! uid 1000. libgit2 refuses a checkout the current user does not own.
//!
//! Unique remaining this dest-contract would have caught (quoted extra-disk
//! helper `nix --store extra-disk run .#surmount-deploy-host -- --dry-run`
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
//! Prior same class START=`2026-12-08T06:33:04Z` EXIT=1. Do not set
//! `require-sigs` false. Do not wrap `pkgs.openssh`. Do not nest extra-disk
//! `--store`. Do not use flake ref `path:/mnt/hdd/projects/server`. Do not
//! exec nested `run .#deploy-dry-run`. Do not chown `vendor/`.
//!
//! File-level `include_str` of the in-tree extra-disk driver. Extra-disk
//! helper lives at
//! `/mnt/hdd/projects/server/.grok-scratch/extra-disk-deploy-dry-run-systemd.sh`
//! (not crane src). Extra-disk dest-contract cargo reads that helper.
//! Compile-time `include_str` of that helper is the justfile class:
//! extra-disk crane would unique-remain `couldn't read` helper.

const UNIQUE_REMAINING: &str = concat!(
    "opening Git repository \"/mnt/hdd/projects/server\": ",
    "repository path '/mnt/hdd/projects/server' is not owned by current user ",
    "(libgit2 error code = 7)"
);

const EXTRA_DISK_HELPER: &str =
    "/mnt/hdd/projects/server/.grok-scratch/extra-disk-deploy-dry-run-systemd.sh";
const EXTRA_DISK_BRANCH_IF: &str = "if [ -d \"$store/nix/store\" ]; then";
const CHECKOUT: &str = "/mnt/hdd/projects/server";
const GIT_FILE_CHECKOUT: &str = "git+file:///mnt/hdd/projects/server";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";
const RUN_DEPLOY_HOST: &str = "run .#surmount-deploy-host";
const EXTRA_DISK_NIX_USER: &str = "root";
const VENDOR_DIR: &str = "/mnt/hdd/projects/server/vendor";

fn driver_text() -> &'static str {
    include_str!("../../../nix/deploy-dry-run-horizon.nix")
}

fn extra_disk_local_branch(driver: &str) -> &str {
    let start = driver.find(EXTRA_DISK_BRANCH_IF).unwrap_or_else(|| {
        panic!(
            "extra-disk branch `{EXTRA_DISK_BRANCH_IF}` missing; unique remaining {UNIQUE_REMAINING}"
        )
    });
    let after = &driver[start..];
    let rsync = after.find("rsync -a --delete").unwrap_or_else(|| {
        panic!("rsync after extra-disk branch missing; unique remaining {UNIQUE_REMAINING}")
    });
    &after[..rsync]
}

fn non_comment_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| !line.trim().starts_with('#'))
        .collect()
}

fn non_comment_text(text: &str) -> String {
    non_comment_lines(text).join("\n")
}

fn extra_disk_helper_text() -> Option<String> {
    std::fs::read_to_string(EXTRA_DISK_HELPER).ok()
}

fn first_run_deploy_host_line(text: &str) -> &str {
    non_comment_lines(text)
        .into_iter()
        .find(|line| {
            let t = line.trim();
            t.contains(RUN_DEPLOY_HOST) && !t.contains("FAIL_CLOSED") && !t.starts_with("echo ")
        })
        .unwrap_or_else(|| {
            panic!("missing {RUN_DEPLOY_HOST}; unique remaining {UNIQUE_REMAINING}: {text}")
        })
}

fn prefix_before_run_deploy_host<'a>(text: &'a str, run_line: &str) -> &'a str {
    text.find(run_line).map(|idx| &text[..idx]).unwrap_or_else(|| {
        panic!(
            "{RUN_DEPLOY_HOST} line not found for prefix; unique remaining {UNIQUE_REMAINING}: {run_line}"
        )
    })
}

fn has_vendor_skip(body: &str) -> bool {
    body.contains("! -name vendor")
        || body.contains("vendor -prune")
        || body.contains("/vendor -prune")
        || body.contains("*/vendor")
        || body.contains(&format!("-path \"{VENDOR_DIR}\""))
        || body.contains("-path \"$checkout/vendor\"")
}

fn is_forbidden_vendor_chown_line(line: &str) -> bool {
    let t = line.trim();
    if !t.contains("chown") {
        return false;
    }
    if t.contains("! -name vendor")
        || t.contains("vendor -prune")
        || t.contains("*/vendor")
        || t.contains("-path \"$checkout/vendor\"")
        || t.contains(&format!("-path \"{VENDOR_DIR}\""))
    {
        return false;
    }
    t.contains("/vendor") || t.contains("$checkout/vendor") || t.contains("\"$checkout/vendor\"")
}

fn is_recursive_whole_checkout_chown(line: &str) -> bool {
    let t = line.trim();
    if !t.contains("chown") || !t.contains("-R") {
        return false;
    }
    if t.contains("! -name vendor")
        || t.contains("vendor -prune")
        || t.contains("*/vendor")
        || t.contains("\"$ent\"")
        || t.contains("{}")
    {
        return false;
    }
    let targets_checkout = t.contains(&format!("chown -R root:root {CHECKOUT}"))
        || t.contains("chown -R root:root \"$checkout\"")
        || t.contains("chown -R root:root $checkout")
        || t.contains(&format!("/bin/chown -R root:root {CHECKOUT}"))
        || t.contains("/bin/chown -R root:root \"$checkout\"");
    if !targets_checkout {
        return false;
    }
    let has_subdir = t.contains(&format!("{CHECKOUT}/")) || t.contains("$checkout/");
    targets_checkout && !has_subdir
}

fn assert_chown_checkout_not_vendor_before_git_file(text: &str, source: &str) {
    let run_line = first_run_deploy_host_line(text);
    assert!(
        !run_line.contains("run .#deploy-dry-run"),
        "{source} must not exec nested .#deploy-dry-run ({UNIQUE_REMAINING}): {run_line}"
    );
    assert!(
        !run_line.contains(GIT_FILE_CHECKOUT),
        "{source} must not pass explicit {GIT_FILE_CHECKOUT} as a flake ref; nix run .# from the checkout is git+file after checkout chown (unique remaining {UNIQUE_REMAINING}): {run_line}"
    );

    let prefix = prefix_before_run_deploy_host(text, run_line);
    let body = non_comment_text(prefix);
    assert!(
        body.contains("chown"),
        "{source} must chown the extra-disk checkout (not vendor/) to extra-disk Nix user {EXTRA_DISK_NIX_USER} before {RUN_DEPLOY_HOST}; unique remaining {UNIQUE_REMAINING}: {prefix}"
    );
    assert!(
        body.contains("chown root:root") || body.contains("/bin/chown root:root"),
        "{source} must chown to extra-disk Nix user {EXTRA_DISK_NIX_USER} (root:root); unique remaining {UNIQUE_REMAINING}: {prefix}"
    );
    assert!(
        body.contains("chown -R root:root") || body.contains("/bin/chown -R root:root"),
        "{source} must chown -R checkout entries to {EXTRA_DISK_NIX_USER} so .git is owned; unique remaining {UNIQUE_REMAINING}: {prefix}"
    );
    assert!(
        body.contains(CHECKOUT) || body.contains("$checkout"),
        "{source} must name extra-disk checkout {CHECKOUT} in the chown; unique remaining {UNIQUE_REMAINING}: {prefix}"
    );
    assert!(
        has_vendor_skip(&body),
        "{source} must leave vendor/ alone (skip vendor in checkout chown); unique remaining {UNIQUE_REMAINING}: {prefix}"
    );

    for line in non_comment_lines(prefix) {
        assert!(
            !is_forbidden_vendor_chown_line(line),
            "{source} must not chown {VENDOR_DIR}; unique remaining {UNIQUE_REMAINING}: {line}"
        );
        assert!(
            !is_recursive_whole_checkout_chown(line),
            "{source} must not chown -R the whole checkout including vendor/; unique remaining {UNIQUE_REMAINING}: {line}"
        );
        let t = line.trim();
        if t.contains(GIT_FILE_CHECKOUT) && !t.contains("FAIL_CLOSED") && !t.starts_with("echo ") {
            panic!(
                "{source} would run {GIT_FILE_CHECKOUT} as a flake ref; unique remaining {UNIQUE_REMAINING}: {line}"
            );
        }
    }
}

#[test]
fn extra_disk_helper_and_branch_chown_checkout_not_vendor_for_libgit2() {
    let driver = driver_text();

    assert_eq!(
        UNIQUE_REMAINING,
        concat!(
            "opening Git repository \"/mnt/hdd/projects/server\": ",
            "repository path '/mnt/hdd/projects/server' is not owned by current user ",
            "(libgit2 error code = 7)"
        )
    );

    let branch = extra_disk_local_branch(driver);
    assert_chown_checkout_not_vendor_before_git_file(branch, "extra-disk branch");
    assert!(
        branch.contains("id -u") && branch.contains(" -ne 0"),
        "extra-disk branch must still run extra-disk Nix as root; unique remaining {UNIQUE_REMAINING}"
    );

    assert!(
        !driver.contains("require-sigs"),
        "do not set require-sigs false: {driver}"
    );
    assert!(
        !driver.contains("pkgs.openssh"),
        "do not wrap pkgs.openssh: {driver}"
    );
    let forbidden_checkout_ref = format!("{FORBIDDEN_PATH_FLAKE}\"");
    assert!(
        !driver.contains(&forbidden_checkout_ref)
            && !driver.contains(&format!("{FORBIDDEN_PATH_FLAKE}#")),
        "forbidden extra-disk checkout flake ref {FORBIDDEN_PATH_FLAKE}: {driver}"
    );

    match extra_disk_helper_text() {
        Some(helper) => {
            assert!(
                !helper.contains("require-sigs"),
                "do not set require-sigs false in extra-disk helper: {helper}"
            );
            assert!(
                !helper.contains("pkgs.openssh"),
                "do not wrap pkgs.openssh in extra-disk helper: {helper}"
            );
            assert!(
                !helper.contains(&format!("{FORBIDDEN_PATH_FLAKE}\""))
                    && !helper.contains(&format!("{FORBIDDEN_PATH_FLAKE}#")),
                "forbidden extra-disk checkout flake ref in helper: {helper}"
            );
            assert!(
                helper.contains("User=root") || helper.contains("User=root\n"),
                "extra-disk helper extra-disk Nix user must be {EXTRA_DISK_NIX_USER}; unique remaining {UNIQUE_REMAINING}"
            );
            assert_chown_checkout_not_vendor_before_git_file(&helper, "extra-disk helper");
        }
        None => {
            let scratch = std::path::Path::new("/mnt/hdd/projects/server/.grok-scratch");
            assert!(
                !scratch.is_dir(),
                "extra-disk helper {EXTRA_DISK_HELPER} missing while extra-disk scratch exists; unique remaining {UNIQUE_REMAINING}"
            );
        }
    }
}
