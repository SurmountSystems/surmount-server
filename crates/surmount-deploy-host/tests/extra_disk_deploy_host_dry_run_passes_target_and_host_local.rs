//! Extra-disk helper and extra-disk branch of
//! `nix/deploy-dry-run-horizon.nix` must pass `--target` and `--host-local`
//! after `--dry-run` when they exec `run .#surmount-deploy-host`.
//!
//! Unique remaining this dest-contract would have caught (quoted extra-disk
//! helper `nix --store extra-disk run .#surmount-deploy-host -- --dry-run`
//! WITHOUT `--target` and WITHOUT `--host-local`, CWD
//! `/mnt/hdd/projects/server`, flake `.`, NIX_STORE unset, User=root):
//!
//! EXIT=1 START=`2026-12-08T06:33:50Z` END=`2026-12-08T06:34:26Z`
//!
//! ```text
//! deploy-host: target required: pass --target HOST or set SURMOUNT_DEPLOY_TARGET (never a committed real box default)
//! ```
//!
//! Extra-disk facts: `--target root@surmount-1` and
//! `--host-local /root/surmount-server/host-local`. The Rust crate still
//! refuses a committed real-box default. Do not set `require-sigs` false.
//! Do not wrap `pkgs.openssh`. Do not nest extra-disk `--store`. Do not use
//! flake ref `path:/mnt/hdd/projects/server`. Do not exec nested
//! `run .#deploy-dry-run`.
//!
//! File-level `include_str` of the in-tree extra-disk driver and crate
//! CLI. Extra-disk helper lives at
//! `/mnt/hdd/projects/server/.grok-scratch/extra-disk-deploy-dry-run-systemd.sh`
//! (not crane src). Extra-disk dest-contract cargo reads that helper.
//! Compile-time `include_str` of that helper is the justfile class:
//! extra-disk crane would unique-remain `couldn't read` helper.

const UNIQUE_REMAINING: &str = concat!(
    "deploy-host: target required: pass --target HOST or set ",
    "SURMOUNT_DEPLOY_TARGET (never a committed real box default)"
);

const EXTRA_DISK_HELPER: &str =
    "/mnt/hdd/projects/server/.grok-scratch/extra-disk-deploy-dry-run-systemd.sh";
const EXTRA_DISK_BRANCH_IF: &str = "if [ -d \"$store/nix/store\" ]; then";
const EXTRA_DISK_TARGET: &str = "root@surmount-1";
const EXTRA_DISK_HOST_LOCAL: &str = "/root/surmount-server/host-local";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";
const RUN_DEPLOY_HOST: &str = "run .#surmount-deploy-host";

fn driver_text() -> &'static str {
    include_str!("../../../nix/deploy-dry-run-horizon.nix")
}

fn crate_args_text() -> &'static str {
    include_str!("../src/args.rs")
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

fn run_deploy_host_lines(text: &str) -> Vec<&str> {
    non_comment_lines(text)
        .into_iter()
        .filter(|line| {
            let t = line.trim();
            t.contains(RUN_DEPLOY_HOST) && !t.contains("FAIL_CLOSED") && !t.starts_with("echo ")
        })
        .collect()
}

fn argv_after_dry_run(line: &str) -> &str {
    let run_at = line.find(RUN_DEPLOY_HOST).unwrap_or_else(|| {
        panic!("missing {RUN_DEPLOY_HOST}; unique remaining {UNIQUE_REMAINING}: {line}")
    });
    let after_run = &line[run_at..];
    let dry_at = after_run.find("--dry-run").unwrap_or_else(|| {
        panic!("{RUN_DEPLOY_HOST} must pass --dry-run; unique remaining {UNIQUE_REMAINING}: {line}")
    });
    &after_run[dry_at..]
}

fn after_dry_run_has_target_and_host_local(after_dry: &str) -> bool {
    after_dry.contains("--target") && after_dry.contains("--host-local")
}

fn assert_run_lines_pass_target_and_host_local(lines: &[&str], source: &str) {
    assert!(
        !lines.is_empty(),
        "{source} must exec {RUN_DEPLOY_HOST} -- --dry-run with --target and --host-local; unique remaining {UNIQUE_REMAINING}"
    );
    for line in lines {
        assert!(
            !line.contains("run .#deploy-dry-run"),
            "{source} must not exec nested .#deploy-dry-run ({UNIQUE_REMAINING}): {line}"
        );
        let after_dry = argv_after_dry_run(line);
        assert!(
            after_dry_run_has_target_and_host_local(after_dry),
            "{source} argv after --dry-run must include --target and --host-local (unique remaining {UNIQUE_REMAINING}): {line}"
        );
    }
}

fn extra_disk_helper_text() -> Option<String> {
    std::fs::read_to_string(EXTRA_DISK_HELPER).ok()
}

#[test]
fn extra_disk_surmount_deploy_host_dry_run_passes_target_and_host_local() {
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
        "crate CLI must not commit extra-disk target {EXTRA_DISK_TARGET} as a default: {args}"
    );
    assert!(
        !args.contains(EXTRA_DISK_HOST_LOCAL),
        "crate CLI must not commit extra-disk host-local {EXTRA_DISK_HOST_LOCAL} as a default: {args}"
    );

    let branch = extra_disk_local_branch(driver);
    // Extra-disk lets live at writeTextFile scope, not inside the shell
    // extra-disk branch. Crate CLI still has no committed real-box default.
    assert!(
        driver.contains(&format!("target = \"{EXTRA_DISK_TARGET}\""))
            && driver.contains(&format!("hostLocal = \"{EXTRA_DISK_HOST_LOCAL}\"")),
        "horizon extra-disk facts: --target {EXTRA_DISK_TARGET} --host-local {EXTRA_DISK_HOST_LOCAL}: {driver}"
    );

    let branch_runs = run_deploy_host_lines(branch);
    assert_run_lines_pass_target_and_host_local(&branch_runs, "extra-disk branch");
    for line in &branch_runs {
        let after_dry = argv_after_dry_run(line);
        assert!(
            after_dry.contains("--target ${target}")
                || after_dry.contains(&format!("--target {EXTRA_DISK_TARGET}")),
            "extra-disk branch must pass extra-disk --target (unique remaining {UNIQUE_REMAINING}): {line}"
        );
        assert!(
            after_dry.contains("--host-local ${hostLocal}")
                || after_dry.contains(&format!("--host-local {EXTRA_DISK_HOST_LOCAL}")),
            "extra-disk branch must pass extra-disk --host-local (unique remaining {UNIQUE_REMAINING}): {line}"
        );
        assert!(
            !line.contains("--store")
                || !line.contains("/mnt/hdd/projects/server/vendor/nix-store"),
            "extra-disk branch must not nest extra-disk --store (unique remaining {UNIQUE_REMAINING}): {line}"
        );
    }

    let after_rsync = driver
        .split("rsync -a --delete")
        .nth(1)
        .expect("horizon rsync+ssh path missing");
    let ssh_runs = run_deploy_host_lines(after_rsync);
    assert_run_lines_pass_target_and_host_local(&ssh_runs, "laptop ssh extra-disk path");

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
            let helper_runs = run_deploy_host_lines(&helper);
            assert_run_lines_pass_target_and_host_local(&helper_runs, "extra-disk helper");
            for line in &helper_runs {
                let after_dry = argv_after_dry_run(line);
                assert!(
                    after_dry.contains(&format!("--target {EXTRA_DISK_TARGET}")),
                    "extra-disk helper must pass --target {EXTRA_DISK_TARGET} (unique remaining {UNIQUE_REMAINING}): {line}"
                );
                assert!(
                    after_dry.contains(&format!("--host-local {EXTRA_DISK_HOST_LOCAL}")),
                    "extra-disk helper must pass --host-local {EXTRA_DISK_HOST_LOCAL} (unique remaining {UNIQUE_REMAINING}): {line}"
                );
            }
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
