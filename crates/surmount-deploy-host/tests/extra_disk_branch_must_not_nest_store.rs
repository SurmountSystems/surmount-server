//! Extra-disk branch of `nix/deploy-dry-run-horizon.nix` (when
//! `$store/nix/store` exists) must not exec a nested
//! `nix --store /mnt/hdd/projects/server/vendor/nix-store`.
//!
//! Unique remaining this dest-contract would have caught (quoted extra-disk
//! `nix --store /mnt/hdd/projects/server/vendor/nix-store run .#deploy-dry-run`,
//! CWD `/mnt/hdd/projects/server`, flake `.`, NIX_STORE unset, User=root,
//! CHOWN_H_EXIT=0):
//!
//! EXIT=1 START=`2026-12-08T06:11:29Z` END=`2026-12-08T06:11:38Z` wall 9s
//!
//! ```text
//! error: changing ownership of "/mnt/hdd/projects/server/vendor/nix-store/nix/store": Invalid argument
//! ```
//!
//! Cause: extra-disk `nix --store extra-disk run .#deploy-dry-run` builds the
//! horizon writeTextFile driver, then that driver execs a second
//! `nix --store extra-disk run .#deploy-rs-switch`. Nested extra-disk
//! `--store` chowns extra-disk store and fails Invalid argument even as root.
//! Current recipe law extra-disk inner is one extra-disk `--store` client
//! running `.#deploy-rs-switch`, with `-- --dry-run` on the dry-run path, not
//! a nested second `--store` and not nested `.#deploy-dry-run`. Laptop
//! `nix run .#deploy` stays the old miss.
//!
//! Extra-disk branch dest: exec parent nix `/proc/$PPID/exe` when it is a nix
//! ELF to `run .#deploy-rs-switch -- --dry-run` WITHOUT a second
//! `--store extra-disk` if that parent already has extra-disk store. Laptop
//! `nix run .#deploy-dry-run` stays the writeTextFile: rsync source-only then
//! ssh extra-disk `--store` run .#deploy-rs-switch. Do not exec extra-disk
//! nix-2.36.0 as a host ELF. Do not exec extra-disk ld-linux. Do not glob
//! extra-disk glibc. Do not set `require-sigs` false. Do not wrap
//! `pkgs.openssh`. Do not use flake ref `path:/mnt/hdd/projects/server`.

const UNIQUE_REMAINING: &str = concat!(
    "error: changing ownership of ",
    "\"/mnt/hdd/projects/server/vendor/nix-store/nix/store\": Invalid argument"
);

const EXTRA_DISK_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const EXTRA_DISK_BRANCH_IF: &str = "if [ -d \"$store/nix/store\" ]; then";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";
const LD_LINUX: &str = "ld-linux-x86-64.so.2";
const GLIBC_GLOB: &str = "*-glibc-2.44*/lib";
const COREUTILS_ID: &str = "${pkgs.coreutils}/bin/id";
const RUN_SWITCH: &str = "run .#deploy-rs-switch";
const NESTED_DEPLOY_DRY_RUN: &str = "run .#deploy-dry-run";

fn driver_text() -> &'static str {
    include_str!("../../../nix/deploy-dry-run-horizon.nix")
}

fn non_comment_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| !line.trim().starts_with('#'))
        .collect()
}

fn extra_disk_local_branch(driver: &str) -> &str {
    let start = driver.find(EXTRA_DISK_BRANCH_IF).unwrap_or_else(|| {
        panic!("extra-disk branch `{EXTRA_DISK_BRANCH_IF}` missing; unique remaining {UNIQUE_REMAINING}")
    });
    let after = &driver[start..];
    let rsync = after.find("rsync -a --delete").unwrap_or_else(|| {
        panic!("rsync after extra-disk branch missing; unique remaining {UNIQUE_REMAINING}")
    });
    &after[..rsync]
}

fn exec_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| {
            let trimmed = line.trim();
            trimmed.contains("exec ") && !trimmed.starts_with('#')
        })
        .collect()
}

fn nested_extra_disk_store_execs(branch: &str) -> Vec<&str> {
    exec_lines(branch)
        .into_iter()
        .filter(|line| line.contains("--store") && line.contains(EXTRA_DISK_STORE))
        .collect()
}

#[test]
fn extra_disk_horizon_driver_must_not_exec_nested_extra_disk_store() {
    let driver = driver_text();
    let flake = include_str!("../../../flake.nix");

    assert!(
        flake.contains("./nix/deploy-dry-run-horizon.nix"),
        "flake apps.deploy-dry-run must still import the horizon driver; unique remaining was {UNIQUE_REMAINING}"
    );

    let branch = extra_disk_local_branch(driver);
    let nested = nested_extra_disk_store_execs(branch);
    assert!(
        nested.is_empty(),
        "extra-disk branch must not exec nested `nix --store {EXTRA_DISK_STORE}` (unique remaining {UNIQUE_REMAINING}): {nested:?}"
    );

    let branch_execs = exec_lines(branch);
    assert!(
        !branch_execs.is_empty(),
        "extra-disk branch must still exec parent nix `{RUN_SWITCH} -- --dry-run` without a second extra-disk --store; unique remaining {UNIQUE_REMAINING}"
    );
    for line in &branch_execs {
        assert!(
            line.contains(RUN_SWITCH),
            "extra-disk branch exec must {RUN_SWITCH}, not nested {NESTED_DEPLOY_DRY_RUN} ({UNIQUE_REMAINING}): {line}"
        );
        assert!(
            !line.contains(NESTED_DEPLOY_DRY_RUN),
            "extra-disk branch must not exec nested {NESTED_DEPLOY_DRY_RUN} ({UNIQUE_REMAINING}): {line}"
        );
        assert!(
            !line.contains(LD_LINUX),
            "do not exec extra-disk {LD_LINUX}: {line}"
        );
        assert!(
            !line.contains("*-nix-2.36.0/bin/nix") && !line.contains("exec \"$nix_bin\""),
            "do not exec extra-disk nix-2.36.0 as a host ELF (GLIBC_2.43): {line}"
        );
    }

    let branch_body = non_comment_lines(branch).join("\n");
    assert!(
        branch_body.contains("/proc/")
            && (branch_body.contains("/exe")
                || branch_body.contains("PPID")
                || branch_body.contains("$PPID")),
        "extra-disk branch must exec parent nix /proc/$PPID/exe when it is a nix ELF, without a second extra-disk --store; unique remaining {UNIQUE_REMAINING}: {branch}"
    );
    assert!(
        branch.contains(COREUTILS_ID) && branch.contains("id -u"),
        "coreutils wrap and root id check stay; unique remaining {UNIQUE_REMAINING}: {branch}"
    );
    assert!(
        branch.contains(UNIQUE_REMAINING),
        "non-root extra-disk --store must still quote {UNIQUE_REMAINING}: {branch}"
    );

    let after_rsync = driver
        .split("rsync -a --delete")
        .nth(1)
        .expect("horizon rsync+ssh path missing");
    assert!(
        after_rsync.contains(&format!("--store {EXTRA_DISK_STORE}"))
            && after_rsync.contains(RUN_SWITCH),
        "laptop nix run .#deploy-dry-run stays rsync then ssh extra-disk --store {RUN_SWITCH}: {after_rsync}"
    );
    assert!(
        !after_rsync.contains(NESTED_DEPLOY_DRY_RUN),
        "laptop rsync/ssh path must not nest {NESTED_DEPLOY_DRY_RUN} ({UNIQUE_REMAINING}): {after_rsync}"
    );

    assert!(
        !driver.contains("require-sigs"),
        "do not set require-sigs false: {driver}"
    );
    assert!(
        !driver.contains("pkgs.openssh"),
        "do not wrap pkgs.openssh: {driver}"
    );
    assert!(
        !driver.contains(LD_LINUX),
        "do not exec extra-disk {LD_LINUX}: {driver}"
    );
    assert!(
        !driver.contains(GLIBC_GLOB) && !driver.contains("*-glibc-2.44"),
        "do not glob extra-disk {GLIBC_GLOB}: {driver}"
    );
    let forbidden_checkout_ref = format!("{FORBIDDEN_PATH_FLAKE}\"");
    assert!(
        !driver.contains(&forbidden_checkout_ref)
            && !driver.contains(&format!("{FORBIDDEN_PATH_FLAKE}#")),
        "forbidden extra-disk checkout flake ref {FORBIDDEN_PATH_FLAKE}: {driver}"
    );
    assert!(
        driver.contains("program = \"${program}\""),
        "flake apps.deploy-dry-run.program must interpolate the writeTextFile derivation to a string: {driver}"
    );
    assert!(
        driver.contains("max-jobs 32") && driver.contains("cores 32"),
        "extra-disk dry-run stays 32 jobs: {driver}"
    );
}
