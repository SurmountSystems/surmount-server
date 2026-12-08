//! Extra-disk / horizon `nix run .#deploy-dry-run` must not exec extra-disk
//! `ld-linux-x86-64.so.2` and must not glob extra-disk `*-glibc-2.44*/lib`.
//!
//! Unique remaining this dest-contract would have caught (quoted extra-disk
//! `nix run .#deploy-dry-run`, store `/mnt/hdd/projects/server/vendor/nix-store`,
//! CWD `/mnt/hdd/projects/server`, flake `.`):
//!
//! 1. EXIT=127 START=`2026-12-08T05:32:14Z` END=`05:32:22Z`
//!    driver `exec` extra-disk `ld-linux-x86-64.so.2 --library-path` glob
//!    `*-glibc-2.44*/lib`. That glibc is not the one nix-2.36.0 was linked
//!    against:
//!    `undefined symbol: __pointer_chk_guard, version GLIBC_PRIVATE`
//! 2. EXIT=1 START=`2026-12-08T05:34:31Z` END=`05:34:39Z`
//!    extra-disk `--store` as nixbuilder:
//!    `error: changing ownership of "/mnt/hdd/projects/server/vendor/nix-store/nix/store": Invalid argument`
//!
//! Product dest: PATH wrap extra-disk nix-2.36.0/bin with that prefix lib
//! on `LD_LIBRARY_PATH` (libnixutil.so.2.36.0, not extra-disk glibc glob).
//! Extra-disk `--store` as root via the proven systemd helper class. Flake
//! `.`. Do not set `require-sigs` false. Do not wrap `pkgs.openssh`. Do not
//! use flake ref `path:/mnt/hdd/projects/server`.

const UNIQUE_REMAINING_GLIBC: &str = "undefined symbol: __pointer_chk_guard, version GLIBC_PRIVATE";
const UNIQUE_REMAINING_CHOWN: &str = concat!(
    "error: changing ownership of ",
    "\"/mnt/hdd/projects/server/vendor/nix-store/nix/store\": Invalid argument"
);
const LD_LINUX: &str = "ld-linux-x86-64.so.2";
const GLIBC_GLOB: &str = "*-glibc-2.44*/lib";
const EXTRA_DISK_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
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

fn path_wraps_pinned_nix_bin(driver: &str) -> bool {
    driver.contains("nix-2.36.0")
        && (driver.contains("export PATH=") || driver.contains("PATH=\""))
        && (driver.contains("/bin:") || driver.contains("/bin:$PATH") || driver.contains("/bin:$"))
}

fn lib_dir_on_dynamic_loader(driver: &str) -> bool {
    driver.contains("LD_LIBRARY_PATH")
        && (driver.contains("/lib") || driver.contains("makeLibraryPath"))
        && driver.contains(LIBNIXUTIL)
}

#[test]
fn horizon_deploy_dry_run_must_not_exec_extra_disk_ld_linux_or_glob_extra_disk_glibc() {
    let driver = driver_text();
    let flake = include_str!("../../../flake.nix");

    assert!(
        flake.contains("./nix/deploy-dry-run-horizon.nix"),
        "flake apps.deploy-dry-run must still import the horizon driver"
    );

    // EXIT=127: extra-disk glibc glob is not the glibc nix-2.36.0 was linked against.
    assert!(
        !driver.contains(GLIBC_GLOB),
        "driver must not glob extra-disk {GLIBC_GLOB} ({UNIQUE_REMAINING_GLIBC}): {driver}"
    );
    assert!(
        !driver.contains(LD_LINUX),
        "driver must not exec extra-disk {LD_LINUX} ({UNIQUE_REMAINING_GLIBC}): {driver}"
    );
    for line in exec_lines(driver) {
        assert!(
            !line.contains(LD_LINUX) && !line.contains("--library-path"),
            "driver must not exec extra-disk ld-linux with --library-path ({UNIQUE_REMAINING_GLIBC}): {line}"
        );
        assert!(
            !line.contains("glibc"),
            "driver exec must not pass extra-disk glibc ({UNIQUE_REMAINING_GLIBC}): {line}"
        );
    }

    // PATH wrap + extra-disk nix lib (libnixutil), not extra-disk glibc glob.
    assert!(
        path_wraps_pinned_nix_bin(driver),
        "wrap PATH must put extra-disk nix-2.36.0/bin first: {driver}"
    );
    assert!(
        lib_dir_on_dynamic_loader(driver),
        "wrap must put extra-disk nix-2.36.0 lib (not extra-disk glibc glob) on LD_LIBRARY_PATH for {LIBNIXUTIL}: {driver}"
    );
    assert!(
        !driver.contains("glibc_lib"),
        "driver must not keep extra-disk glibc glob state ({UNIQUE_REMAINING_GLIBC}): {driver}"
    );

    // EXIT=1: extra-disk --store as nixbuilder chowns the extra-disk store.
    assert!(
        driver.contains("id -u"),
        "extra-disk --store must fail closed unless root ({UNIQUE_REMAINING_CHOWN}): {driver}"
    );
    assert!(
        driver.contains(UNIQUE_REMAINING_CHOWN),
        "non-root extra-disk --store must quote unique remaining {UNIQUE_REMAINING_CHOWN}: {driver}"
    );
    assert!(
        driver.contains("nixbuilder"),
        "non-root extra-disk --store must refuse nixbuilder ({UNIQUE_REMAINING_CHOWN}): {driver}"
    );
    assert!(
        driver.contains("command -v nix") || driver.contains("command -v nix ||"),
        "extra-disk --store as root must reuse host nix (proven systemd helper class), not extra-disk nix as a host ELF: {driver}"
    );

    // Adjacent dest-contracts must stay green.
    assert!(
        driver.contains(&format!("--store {EXTRA_DISK_STORE}")),
        "horizon driver must pass extra-disk --store on surmount-1: {driver}"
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
        "horizon driver must not realize the crane farm (unsigned extra-disk cargo): {driver}"
    );
    let forbidden_checkout_ref = format!("{FORBIDDEN_PATH_FLAKE}\"");
    assert!(
        !driver.contains(&forbidden_checkout_ref)
            && !driver.contains(&format!("{FORBIDDEN_PATH_FLAKE}#")),
        "forbidden extra-disk checkout flake ref {FORBIDDEN_PATH_FLAKE}: {driver}"
    );
    assert!(
        driver.contains("run .#surmount-deploy-host") || driver.contains("run .#deploy-dry-run"),
        "extra-disk --store must still run a real dry-run that builds the closure and does not switch: {driver}"
    );
    assert!(
        driver.contains("max-jobs 32") && driver.contains("cores 32"),
        "extra-disk dry-run stays 32 jobs: {driver}"
    );
    assert!(
        driver.contains("program = \"${program}\""),
        "flake apps.deploy-dry-run.program must interpolate the writeTextFile derivation to a string: {driver}"
    );
}
