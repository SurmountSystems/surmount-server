//! Vendor helper and vendor branch of
//! `nix/deploy-dry-run-horizon.nix` exec `run .#deploy-rs-switch` with
//! `-- --dry-run` on the dry-run path. Nested `run .#deploy-dry-run` stays
//! forbidden. Laptop `nix run .#deploy` stays the old miss.
//!
//! Unique remaining this dest-contract would have caught (quoted vendor
//! helper `nix --store vendor run .#surmount-deploy-host -- --dry-run`
//! WITHOUT `--target` and WITHOUT `--host-local`, CWD
//! `/mnt/hdd/projects/server`, flake `.`, NIX_STORE unset, User=root):
//!
//! EXIT=1 START=`2026-12-08T06:33:50Z` END=`2026-12-08T06:34:26Z`
//!
//! ```text
//! deploy-host: target required: pass --target HOST or set SURMOUNT_DEPLOY_TARGET (never a committed real box default)
//! ```
//!
//! Current recipe law vendor inner is `run .#deploy-rs-switch`, not
//! `run .#surmount-deploy-host`. Wrap nodeArg is `.#mail-vps`. Vendor
//! exec of deploy-rs-switch must not require `--target` or `--host-local`
//! (those flags belong to `just deploy-host` / the crate CLI). Horizon
//! rsync still uses vendor facts `--target root@surmount-1` and
//! `--host-local /root/surmount-server/host-local` as Nix lets. The Rust
//! crate still refuses a committed real-box default. Do not set
//! `require-sigs` false. Do not wrap `pkgs.openssh`. Do not nest vendor
//! `--store`. Do not use flake ref `path:/mnt/hdd/projects/server`. Do not
//! exec nested `run .#deploy-dry-run`.
//!
//! File-level `include_str` of the in-tree vendor driver and crate
//! CLI. Vendor helper lives at
//! `/mnt/hdd/projects/server/.grok-scratch/vendor-deploy-dry-run-systemd.sh`
//! (not crane src). Vendor dest-contract cargo reads that helper.
//! Compile-time `include_str` of that helper is the justfile class:
//! vendor crane would unique-remain `couldn't read` helper.

const UNIQUE_REMAINING: &str = concat!(
    "deploy-host: target required: pass --target HOST or set ",
    "SURMOUNT_DEPLOY_TARGET (never a committed real box default)"
);

const VENDOR_HELPER: &str =
    "/mnt/hdd/projects/server/.grok-scratch/vendor-deploy-dry-run-systemd.sh";
const VENDOR_BRANCH_IF: &str = "if [ -d \"$store/nix/store\" ]; then";
const VENDOR_TARGET: &str = "root@surmount-1";
const VENDOR_HOST_LOCAL: &str = "/root/surmount-server/host-local";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";
const RUN_SWITCH: &str = "run .#deploy-rs-switch";
const NESTED_DEPLOY_DRY_RUN: &str = "run .#deploy-dry-run";

fn driver_text() -> &'static str {
    include_str!("../../../nix/deploy-dry-run-horizon.nix")
}

fn crate_args_text() -> &'static str {
    include_str!("../src/args.rs")
}

fn vendor_local_branch(driver: &str) -> &str {
    let start = driver.find(VENDOR_BRANCH_IF).unwrap_or_else(|| {
        panic!(
            "vendor branch `{VENDOR_BRANCH_IF}` missing; unique remaining {UNIQUE_REMAINING}"
        )
    });
    let after = &driver[start..];
    let rsync = after.find("rsync -a --delete").unwrap_or_else(|| {
        panic!("rsync after vendor branch missing; unique remaining {UNIQUE_REMAINING}")
    });
    &after[..rsync]
}

fn non_comment_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| !line.trim().starts_with('#'))
        .collect()
}

fn run_switch_lines(text: &str) -> Vec<&str> {
    non_comment_lines(text)
        .into_iter()
        .filter(|line| {
            let t = line.trim();
            t.contains(RUN_SWITCH) && !t.contains("FAIL_CLOSED") && !t.starts_with("echo ")
        })
        .collect()
}

fn assert_run_switch_not_nested(lines: &[&str], source: &str) {
    assert!(
        !lines.is_empty(),
        "{source} must exec {RUN_SWITCH} with -- --dry-run; unique remaining {UNIQUE_REMAINING}"
    );
    for line in lines {
        assert!(
            line.contains(RUN_SWITCH),
            "{source} vendor inner must {RUN_SWITCH} ({UNIQUE_REMAINING}): {line}"
        );
        assert!(
            !line.contains(NESTED_DEPLOY_DRY_RUN),
            "{source} must not exec nested {NESTED_DEPLOY_DRY_RUN} ({UNIQUE_REMAINING}): {line}"
        );
        assert!(
            line.contains("--dry-run"),
            "{source} dry-run path must interpolate -- --dry-run after {RUN_SWITCH} ({UNIQUE_REMAINING}): {line}"
        );
        assert!(
            !line.contains("--target") && !line.contains("--host-local"),
            "{source} {RUN_SWITCH} must not take --target/--host-local (those flags are just deploy-host); unique remaining {UNIQUE_REMAINING}: {line}"
        );
    }
}

fn vendor_helper_text() -> Option<String> {
    std::fs::read_to_string(VENDOR_HELPER).ok()
}

#[test]
fn vendor_surmount_deploy_host_dry_run_passes_target_and_host_local() {
    let driver = driver_text();
    let args = crate_args_text();
    let flake = include_str!("../../../flake.nix");

    assert_eq!(
        UNIQUE_REMAINING,
        concat!(
            "deploy-host: target required: pass --target HOST or set ",
            "SURMOUNT_DEPLOY_TARGET (never a committed real box default)"
        )
    );

    assert!(
        flake.contains("./nix/deploy-dry-run-horizon.nix"),
        "flake apps.deploy-dry-run must still import the horizon driver; unique remaining was {UNIQUE_REMAINING}"
    );

    assert!(
        args.contains("never a committed real box default"),
        "crate CLI must still refuse a committed real-box default; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !args.contains("root@surmount-1"),
        "crate CLI must not commit vendor target {VENDOR_TARGET} as a default: {args}"
    );
    assert!(
        !args.contains(VENDOR_HOST_LOCAL),
        "crate CLI must not commit vendor host-local {VENDOR_HOST_LOCAL} as a default: {args}"
    );

    let branch = vendor_local_branch(driver);
    // Vendor lets live at writeTextFile scope, not inside the shell
    // vendor branch. Crate CLI still has no committed real-box default.
    assert!(
        driver.contains(&format!("target = \"{VENDOR_TARGET}\""))
            && driver.contains(&format!("hostLocal = \"{VENDOR_HOST_LOCAL}\"")),
        "horizon vendor facts: --target {VENDOR_TARGET} --host-local {VENDOR_HOST_LOCAL}: {driver}"
    );

    let branch_runs = run_switch_lines(branch);
    assert_run_switch_not_nested(&branch_runs, "vendor branch");
    for line in &branch_runs {
        assert!(
            !line.contains("--store")
                || !line.contains("/mnt/hdd/projects/server/vendor/nix-store"),
            "vendor branch must not nest vendor --store (unique remaining {UNIQUE_REMAINING}): {line}"
        );
    }

    let after_rsync = driver
        .split("rsync -a --delete")
        .nth(1)
        .expect("horizon rsync+ssh path missing");
    let ssh_runs = run_switch_lines(after_rsync);
    assert_run_switch_not_nested(&ssh_runs, "laptop ssh vendor path");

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
        "forbidden vendor checkout flake ref {FORBIDDEN_PATH_FLAKE}: {driver}"
    );

    match vendor_helper_text() {
        Some(helper) => {
            assert!(
                !helper.contains("require-sigs"),
                "do not set require-sigs false in vendor helper: {helper}"
            );
            assert!(
                !helper.contains("pkgs.openssh"),
                "do not wrap pkgs.openssh in vendor helper: {helper}"
            );
            assert!(
                !helper.contains(&format!("{FORBIDDEN_PATH_FLAKE}\""))
                    && !helper.contains(&format!("{FORBIDDEN_PATH_FLAKE}#")),
                "forbidden vendor checkout flake ref in helper: {helper}"
            );
            let helper_runs = run_switch_lines(&helper);
            assert_run_switch_not_nested(&helper_runs, "vendor helper");
        }
        None => {}
    }
}
