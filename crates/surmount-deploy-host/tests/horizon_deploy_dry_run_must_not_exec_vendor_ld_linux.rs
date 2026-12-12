//! Vendor `nix run .#deploy-dry-run` must not exec vendor
//! `ld-linux-x86-64.so.2` and must not glob vendor `*-glibc-2.44*/lib`.
//! Vendor `--store` must run as root, not as nixbuilder.
//!
//! Unique remaining this dest-contract would have caught (quoted vendor
//! `nix run .#deploy-dry-run`, store `/mnt/hdd/projects/server/vendor/nix-store`,
//! CWD `/mnt/hdd/projects/server`, flake `.`):
//!
//! 1. EXIT=127 START=`2026-12-08T05:32:14Z` END=`05:32:22Z`
//!    `exec vendor ld-linux-x86-64.so.2 --library-path globbed glibc-2.44`
//!    is not the glibc nix-2.36.0 was linked against:
//!    `undefined symbol: __pointer_chk_guard, version GLIBC_PRIVATE`
//!    against vendor `754mnxiiif3q5jm5qvczm0a0d50bp9zf-glibc-2.44-57`.
//! 2. EXIT=1 START=`2026-12-08T05:34:31Z` END=`05:34:39Z`
//!    vendor `--store` as nixbuilder:
//!    `error: changing ownership of "/mnt/hdd/projects/server/vendor/nix-store/nix/store": Invalid argument`
//!
//! Proven vendor wrap / systemd helper class: PATH wrap with the RPATH
//! glibc nix-2.36.0 was linked against (not a glob), vendor `--store`,
//! flake `.`, root. Do not set `require-sigs` false. Do not wrap
//! `pkgs.openssh`. Do not add git to wrap `makeBinPath`. Do not use flake
//! ref `path:/mnt/hdd/projects/server`.

const UNIQUE_REMAINING_GLIBC_PRIVATE: &str =
    "undefined symbol: __pointer_chk_guard, version GLIBC_PRIVATE";
const UNIQUE_REMAINING_CHOWN: &str = "changing ownership of \"/mnt/hdd/projects/server/vendor/nix-store/nix/store\": Invalid argument";
const LD_LINUX: &str = "ld-linux-x86-64.so.2";
const GLIBC_GLOB: &str = "*-glibc-2.44*/lib";
const LIBNIXUTIL: &str = "libnixutil.so.2.36.0";
const VENDOR_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";
const NIXBUILDER_AT: &str = "nixbuilder@";

fn driver_text() -> &'static str {
    include_str!("../../../nix/deploy-dry-run-horizon.nix")
}

fn non_comment_lines(driver: &str) -> Vec<&str> {
    driver
        .lines()
        .filter(|line| !line.trim().starts_with('#'))
        .collect()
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

fn vendor_store_as_nixbuilder(driver: &str) -> bool {
    let joined = non_comment_lines(driver).join("\n");
    if !joined.contains(&format!("--store {VENDOR_STORE}")) {
        return false;
    }
    joined.contains(NIXBUILDER_AT) || joined.contains("nixbuilder@surmount-1")
}

fn make_bin_path_slice(driver: &str) -> Option<&str> {
    let start = driver.find("makeBinPath")?;
    let rest = &driver[start..];
    let end = rest.find(']').unwrap_or(rest.len());
    Some(&rest[..=end.min(rest.len().saturating_sub(1))])
}

#[test]
fn horizon_deploy_dry_run_must_not_exec_vendor_ld_linux_or_glob_glibc_244_or_store_as_nixbuilder() {
    let driver = driver_text();
    let flake = include_str!("../../../flake.nix");

    assert!(
        flake.contains("./nix/deploy-dry-run-horizon.nix"),
        "flake apps.deploy-dry-run must still import the horizon driver"
    );

    // EXIT=127: exec vendor ld-linux with globbed glibc-2.44 is GLIBC_PRIVATE.
    let execs = exec_lines(driver);
    for line in &execs {
        assert!(
            !line.contains(LD_LINUX),
            "exec vendor {LD_LINUX} is not the glibc nix-2.36.0 was linked against ({UNIQUE_REMAINING_GLIBC_PRIVATE}): {line}"
        );
        assert!(
            !line.contains("--library-path"),
            "exec vendor ld-linux --library-path globbed glibc-2.44 is {UNIQUE_REMAINING_GLIBC_PRIVATE}: {line}"
        );
        assert!(
            !line.contains(NIXBUILDER_AT),
            "vendor --store must not exec as nixbuilder ({UNIQUE_REMAINING_CHOWN}): {line}"
        );
    }
    let body = non_comment_lines(driver).join("\n");
    assert!(
        !body.contains(LD_LINUX),
        "driver must not name vendor {LD_LINUX} (do not exec vendor ld-linux; unique remaining {UNIQUE_REMAINING_GLIBC_PRIVATE}): {driver}"
    );
    assert!(
        !body.contains(GLIBC_GLOB) && !body.contains("*-glibc-2.44"),
        "driver must not glob vendor {GLIBC_GLOB} (that is not the glibc nix-2.36.0 was linked against; unique remaining {UNIQUE_REMAINING_GLIBC_PRIVATE}): {driver}"
    );

    // The vendor store client is the live host nix on surmount-1
    // (/run/current-system/sw/bin), never vendor nix-2.36.0 as a host ELF.
    assert!(
        body.contains("export PATH=/run/current-system/sw/bin:"),
        "remote vendor --store clients must use the live host nix from /run/current-system/sw/bin: {driver}"
    );
    assert!(
        !body.contains("nix-2.36.0")
            && !body.contains("LD_LIBRARY_PATH")
            && !body.contains(LIBNIXUTIL)
            && !body.contains("glibc_lib"),
        "driver must not run vendor nix-2.36.0 as a host ELF, set LD_LIBRARY_PATH or keep a vendor glibc dir ({UNIQUE_REMAINING_GLIBC_PRIVATE}): {driver}"
    );

    // EXIT=1: vendor --store as nixbuilder cannot chown vendor store.
    assert!(
        !vendor_store_as_nixbuilder(driver),
        "vendor --store as nixbuilder is {UNIQUE_REMAINING_CHOWN}: {driver}"
    );
    assert!(
        body.contains("target=root@surmount-1"),
        "vendor --store runs over ssh as root@surmount-1 (unique remaining {UNIQUE_REMAINING_CHOWN}): {driver}"
    );
    assert!(
        driver.contains("root@surmount-1"),
        "ssh vendor --store stays root@surmount-1, not nixbuilder: {driver}"
    );
    assert!(
        !body.contains("User=nixbuilder") && !body.contains("user nixbuilder"),
        "vendor --store must not run as nixbuilder: {driver}"
    );

    // Adjacent wrap and unsigned-cargo dest-contracts must stay green.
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
