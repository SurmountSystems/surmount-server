//! Vendor / horizon `nix run .#deploy-dry-run` must not exec vendor
//! `ld-linux-x86-64.so.2` and must not glob vendor `*-glibc-2.44*/lib`.
//!
//! Unique remaining this dest-contract would have caught (quoted vendor
//! `nix run .#deploy-dry-run`, store `/mnt/hdd/projects/server/vendor/nix-store`,
//! CWD `/mnt/hdd/projects/server`, flake `.`):
//!
//! 1. EXIT=127 START=`2026-12-08T05:32:14Z` END=`05:32:22Z`
//!    driver `exec` vendor `ld-linux-x86-64.so.2 --library-path` glob
//!    `*-glibc-2.44*/lib`. That glibc is not the one nix-2.36.0 was linked
//!    against:
//!    `undefined symbol: __pointer_chk_guard, version GLIBC_PRIVATE`
//! 2. EXIT=1 START=`2026-12-08T05:34:31Z` END=`05:34:39Z`
//!    vendor `--store` as nixbuilder:
//!    `error: changing ownership of "/mnt/hdd/projects/server/vendor/nix-store/nix/store": Invalid argument`
//!
//! Product dest: PATH wrap vendor nix-2.36.0/bin with that prefix lib
//! on `LD_LIBRARY_PATH` (libnixutil.so.2.36.0, not vendor glibc glob).
//! Vendor `--store` as root via the proven systemd helper class. Flake
//! `.`. Do not set `require-sigs` false. Do not wrap `pkgs.openssh`. Do not
//! use flake ref `path:/mnt/hdd/projects/server`.

const UNIQUE_REMAINING_GLIBC: &str = "undefined symbol: __pointer_chk_guard, version GLIBC_PRIVATE";
const UNIQUE_REMAINING_CHOWN: &str = concat!(
    "error: changing ownership of ",
    "\"/mnt/hdd/projects/server/vendor/nix-store/nix/store\": Invalid argument"
);
const LD_LINUX: &str = "ld-linux-x86-64.so.2";
const GLIBC_GLOB: &str = "*-glibc-2.44*/lib";
const VENDOR_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";
const LIBNIXUTIL: &str = "libnixutil.so.2.36.0";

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

#[test]
fn horizon_deploy_dry_run_must_not_exec_vendor_ld_linux_or_glob_vendor_glibc() {
    let driver = driver_text();
    let flake = include_str!("../../../flake.nix");

    assert!(
        flake.contains("./nix/deploy-dry-run-horizon.nix"),
        "flake apps.deploy-dry-run must still import the horizon driver"
    );

    // EXIT=127: vendor glibc glob is not the glibc nix-2.36.0 was linked against.
    assert!(
        !driver.contains(GLIBC_GLOB),
        "driver must not glob vendor {GLIBC_GLOB} ({UNIQUE_REMAINING_GLIBC}): {driver}"
    );
    assert!(
        !driver.contains(LD_LINUX),
        "driver must not exec vendor {LD_LINUX} ({UNIQUE_REMAINING_GLIBC}): {driver}"
    );
    for line in exec_lines(driver) {
        assert!(
            !line.contains(LD_LINUX) && !line.contains("--library-path"),
            "driver must not exec vendor ld-linux with --library-path ({UNIQUE_REMAINING_GLIBC}): {line}"
        );
        assert!(
            !line.contains("glibc"),
            "driver exec must not pass vendor glibc ({UNIQUE_REMAINING_GLIBC}): {line}"
        );
    }

    let body = driver
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");

    // The vendor store client is the live host nix on surmount-1
    // (/run/current-system/sw/bin), never vendor nix-2.36.0 run as a host
    // ELF, so there is no vendor glibc or LD_LIBRARY_PATH to get wrong.
    assert!(
        body.contains("export PATH=/run/current-system/sw/bin:"),
        "remote vendor --store clients must use the live host nix from /run/current-system/sw/bin ({UNIQUE_REMAINING_GLIBC}): {driver}"
    );
    assert!(
        !body.contains("nix-2.36.0")
            && !body.contains("LD_LIBRARY_PATH")
            && !body.contains(LIBNIXUTIL),
        "driver must not run vendor nix-2.36.0 as a host ELF or set LD_LIBRARY_PATH ({UNIQUE_REMAINING_GLIBC}): {driver}"
    );
    assert!(
        !driver.contains("glibc_lib"),
        "driver must not keep vendor glibc glob state ({UNIQUE_REMAINING_GLIBC}): {driver}"
    );

    // EXIT=1: vendor --store as nixbuilder chowns the vendor store.
    assert!(
        body.contains("target=root@surmount-1") && !body.contains("nixbuilder"),
        "vendor --store must run as root@surmount-1, never nixbuilder ({UNIQUE_REMAINING_CHOWN}): {driver}"
    );

    // Adjacent dest-contracts must stay green.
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
