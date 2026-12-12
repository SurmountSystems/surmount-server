//! Vendor / horizon `nix run .#deploy-dry-run` wrap must exec pinned
//! Nix 2.36.0 that can load `libnixutil.so.2.36.0`.
//!
//! Unique remaining this dest-contract would have caught (quoted vendor
//! `nix run .#deploy-dry-run`, store `/mnt/hdd/projects/server/vendor/nix-store`,
//! CWD `/mnt/hdd/projects/server`, flake `.`):
//!
//! 1. EXIT=127 START=`2026-12-08T05:10:29Z` END=`05:10:36Z`
//!    interpolating vendor nix-2.36.0 ELF without its lib dir:
//!    `error while loading shared libraries: libnixutil.so.2.36.0`
//! 2. EXIT=126 START=`2026-12-08T05:13:35Z` END=`05:13:42Z`
//!    `exec: nix: cannot execute: Is a directory` (checkout `nix/`)
//! 3. EXIT=2 START=`2026-12-08T05:14:42Z` END=`05:14:49Z`
//!    `deploy-dry-run: /run/current-system/sw/bin/nix missing or not executable`
//!    (live generation is 26.05). Wrap PATH is pinned Nix 2.36, not that path.
//!
//! Do not set `require-sigs` false. Do not wrap `pkgs.openssh`. Do not add
//! git to wrap `makeBinPath`. Do not use flake ref `path:/mnt/hdd/projects/server`.

const UNIQUE_REMAINING_EXIT2: &str =
    "deploy-dry-run: /run/current-system/sw/bin/nix missing or not executable";
const LIBNIXUTIL: &str = "libnixutil.so.2.36.0";
const CURRENT_SYSTEM_NIX: &str = "/run/current-system/sw/bin/nix";
const VENDOR_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";
const CHECKOUT_NIX_DIR_EXEC: &str = "exec: nix: cannot execute: Is a directory";

fn driver_text() -> &'static str {
    include_str!("../../../nix/deploy-dry-run-horizon.nix")
}

fn exec_lines(driver: &str) -> Vec<&str> {
    driver
        .lines()
        .filter(|line| {
            let trimmed = line.trim();
            trimmed.contains("exec ") && !trimmed.starts_with('#')
        })
        .collect()
}

fn make_bin_path_slice(driver: &str) -> Option<&str> {
    let start = driver.find("makeBinPath")?;
    let rest = &driver[start..];
    let end = rest.find(']').unwrap_or(rest.len());
    Some(&rest[..=end.min(rest.len().saturating_sub(1))])
}

#[test]
fn horizon_deploy_dry_run_must_wrap_pinned_nix_lib_not_exec_checkout_nix_dir_or_require_current_system()
 {
    let driver = driver_text();
    let flake = include_str!("../../../flake.nix");

    assert!(
        flake.contains("./nix/deploy-dry-run-horizon.nix"),
        "flake apps.deploy-dry-run must still import the horizon driver"
    );

    let body = driver
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");

    // EXIT=126: exec of PATH `nix` that is checkout nix/ directory.
    for line in exec_lines(driver) {
        assert!(
            !line.contains("exec ./nix") && !line.contains("exec nix/"),
            "driver must not exec checkout nix/ directory ({CHECKOUT_NIX_DIR_EXEC}): {line}"
        );
    }
    assert!(
        !driver.contains("PATH=\".:") && !driver.contains("PATH=.:"),
        "wrap PATH must not put checkout `.` first (that makes `nix` the nix/ directory): {driver}"
    );
    assert!(
        body.contains("export PATH=\"${wrapPath}:$PATH\""),
        "horizon wrap PATH is the Nix-built coreutils bin dir ahead of the caller PATH, so `nix` is the caller's nix ELF, not checkout nix/ ({CHECKOUT_NIX_DIR_EXEC}): {driver}"
    );

    // EXIT=2: no local fail-closed on a missing live current-system nix.
    // The remote vendor --store clients run the live host nix on
    // surmount-1 through PATH=/run/current-system/sw/bin.
    assert!(
        !driver.contains(UNIQUE_REMAINING_EXIT2),
        "driver must not fail closed with unique remaining {UNIQUE_REMAINING_EXIT2}"
    );
    assert!(
        !driver.contains(CURRENT_SYSTEM_NIX),
        "driver must not require the file {CURRENT_SYSTEM_NIX} (PATH dir only): {driver}"
    );
    assert!(
        body.contains("export PATH=/run/current-system/sw/bin:"),
        "remote vendor --store clients must find the live host nix through PATH=/run/current-system/sw/bin: {driver}"
    );

    // EXIT=127: never interpolate or exec a store nix ELF whose
    // libnixutil.so.2.36.0 lib dir is not on the loader path.
    assert!(
        !body.contains("nix-2.36.0")
            && !body.contains("LD_LIBRARY_PATH")
            && !body.contains(LIBNIXUTIL)
            && !driver.contains("${pkgs.nix}")
            && !driver.contains("${pkgs.nix.outPath}"),
        "driver must not interpolate or exec a store nix ELF ({LIBNIXUTIL} EXIT=127): {driver}"
    );

    // Adjacent unsigned-cargo dest-contract must stay green.
    assert!(
        driver.contains(&format!("--store {VENDOR_STORE}")),
        "horizon driver must pass vendor --store on surmount-1: {driver}"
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
        !driver.contains("packages.surmount-deploy-host")
            && !driver.contains("surmount-just-recipe-apps"),
        "horizon driver must not realize the crane farm (unsigned vendor cargo): {driver}"
    );
    let forbidden_checkout_ref = format!("{FORBIDDEN_PATH_FLAKE}\"");
    assert!(
        !driver.contains(&forbidden_checkout_ref)
            && !driver.contains(&format!("{FORBIDDEN_PATH_FLAKE}#")),
        "forbidden vendor checkout flake ref {FORBIDDEN_PATH_FLAKE}: {driver}"
    );
    if let Some(bin_path) = make_bin_path_slice(driver) {
        assert!(
            !bin_path.contains("git") && !bin_path.contains("pkgs.git"),
            "do not add git to wrap makeBinPath: {bin_path}"
        );
        assert!(
            !bin_path.contains("openssh") && !bin_path.contains("pkgs.openssh"),
            "do not wrap pkgs.openssh in makeBinPath: {bin_path}"
        );
    }
    assert!(
        !driver.contains("pkgs.git"),
        "do not add git to wrap makeBinPath: {driver}"
    );
    assert!(
        !body.contains("run .#deploy-rs-switch") && !body.contains("run .#deploy-dry-run"),
        "driver must not call the retired vendor .#deploy-rs-switch activator and must not nest .#deploy-dry-run: {driver}"
    );
    assert!(
        driver.contains("max-jobs 32") && driver.contains("cores 32"),
        "vendor dry-run stays 32 jobs: {driver}"
    );
    assert!(
        driver.contains("program = \"${program}\""),
        "flake apps.deploy-dry-run.program must interpolate the writeTextFile derivation to a string: {driver}"
    );
}
