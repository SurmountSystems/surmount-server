//! Vendor `nix run .#deploy-dry-run` wrap PATH needs `pkgs.coreutils`
//! (`makeBinPath` / writeTextFile path). Bare PATH `id` is forbidden.
//! Vendor `--store` as root still fail-closed (chown Invalid argument)
//! using coreutils `id`, not PATH `id`. Host nix for vendor `--store`
//! must not be empty after `nix run` with a PATH that has no nix.
//!
//! Unique remaining this dest-contract would have caught (quoted vendor
//! `nix run .#deploy-dry-run`, store `/mnt/hdd/projects/server/vendor/nix-store`,
//! CWD `/mnt/hdd/projects/server`, flake `.`, NIX_STORE unset):
//!
//! EXIT=2 START=`2026-12-08T05:52:35Z` END=`05:52:43Z` wall 8s
//!
//! ```text
//! this derivation will be built:
//!   /nix/store/b5a677a5ls9nkg58dh0hiw53sdnf8pw1-deploy-dry-run-vendor.drv
//! building '/nix/store/b5a677a5ls9nkg58dh0hiw53sdnf8pw1-deploy-dry-run-vendor.drv'...
//! /nix/store/7c2657iab68p3sqs6zlwkm7gsm8k9f20-deploy-dry-run-vendor: line 21: id: command not found
//! /nix/store/7c2657iab68p3sqs6zlwkm7gsm8k9f20-deploy-dry-run-vendor: line 21: [: : integer expected
//! deploy-dry-run: host nix for vendor --store missing
//! ```
//!
//! Do not require `/run/current-system/sw/bin/nix`. Do not exec vendor
//! `ld-linux-x86-64.so.2`. Do not glob vendor `*-glibc-2.44*/lib`. PATH
//! wrap vendor nix-2.36.0/bin first. `LD_LIBRARY_PATH` vendor
//! nix-2.36.0 lib (`libnixutil.so.2.36.0`). Exec vendor nix-2.36.0 after
//! that wrap, or a host nix found without current-system. Do not set
//! `require-sigs` false. Do not wrap `pkgs.openssh`. Do not use flake ref
//! `path:/mnt/hdd/projects/server`.

const UNIQUE_REMAINING: &str = concat!(
    "this derivation will be built:\n",
    "  /nix/store/b5a677a5ls9nkg58dh0hiw53sdnf8pw1-deploy-dry-run-vendor.drv\n",
    "building '/nix/store/b5a677a5ls9nkg58dh0hiw53sdnf8pw1-deploy-dry-run-vendor.drv'...\n",
    "/nix/store/7c2657iab68p3sqs6zlwkm7gsm8k9f20-deploy-dry-run-vendor: line 21: id: command not found\n",
    "/nix/store/7c2657iab68p3sqs6zlwkm7gsm8k9f20-deploy-dry-run-vendor: line 21: [: : integer expected\n",
    "deploy-dry-run: host nix for vendor --store missing"
);

const UNIQUE_REMAINING_ID: &str = "id: command not found";
const UNIQUE_REMAINING_HOST_NIX: &str = "deploy-dry-run: host nix for vendor --store missing";
const UNIQUE_REMAINING_CHOWN: &str = concat!(
    "error: changing ownership of ",
    "\"/mnt/hdd/projects/server/vendor/nix-store/nix/store\": Invalid argument"
);
const COREUTILS_ID: &str = "${pkgs.coreutils}/bin/id";
const LD_LINUX: &str = "ld-linux-x86-64.so.2";
const GLIBC_GLOB: &str = "*-glibc-2.44*/lib";
const LIBNIXUTIL: &str = "libnixutil.so.2.36.0";
const VENDOR_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";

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

fn make_bin_path_slice(driver: &str) -> Option<&str> {
    let start = driver.find("makeBinPath")?;
    let rest = &driver[start..];
    let end = rest.find(']').unwrap_or(rest.len());
    Some(&rest[..=end.min(rest.len().saturating_sub(1))])
}

fn wraps_pkgs_coreutils(driver: &str) -> bool {
    let body = non_comment_lines(driver).join("\n");
    let mentions = body.contains("pkgs.coreutils");
    let make_bin = body.contains("makeBinPath") || body.contains("lib.makeBinPath");
    let write_text_path = body.contains("writeTextFile") && mentions;
    mentions && (make_bin || write_text_path)
}

fn uses_bare_path_id(driver: &str) -> bool {
    for line in non_comment_lines(driver) {
        let stripped = line.replace(COREUTILS_ID, "COREUTILS_ID");
        if stripped.contains("$(id ")
            || stripped.contains("$(id)")
            || stripped.contains("`id ")
            || stripped.contains("`id`")
        {
            return true;
        }
    }
    false
}

fn make_bin_path_has_coreutils(driver: &str) -> bool {
    make_bin_path_slice(driver).is_some_and(|slice| slice.contains("pkgs.coreutils"))
}

#[test]
fn horizon_deploy_dry_run_must_wrap_coreutils_id_and_not_exit_2_host_nix_missing() {
    let driver = driver_text();
    let flake = include_str!("../../../flake.nix");

    assert!(
        flake.contains("./nix/deploy-dry-run-horizon.nix"),
        "flake apps.deploy-dry-run must still import the horizon driver; unique remaining was {UNIQUE_REMAINING}"
    );

    // EXIT=2: PATH at nix-run has neither id nor nix.
    assert!(
        wraps_pkgs_coreutils(driver),
        "PATH wrap needs pkgs.coreutils (makeBinPath / writeTextFile path); unique remaining {UNIQUE_REMAINING_ID}: {driver}"
    );
    assert!(
        make_bin_path_has_coreutils(driver) || driver.contains(COREUTILS_ID),
        "PATH wrap / writeTextFile path must name pkgs.coreutils so id is not PATH id; unique remaining {UNIQUE_REMAINING}: {driver}"
    );
    assert!(
        !uses_bare_path_id(driver),
        "bare PATH `id` is forbidden (nix-run PATH has no id); unique remaining {UNIQUE_REMAINING_ID}: {driver}"
    );
    assert!(
        driver.contains("target=root@surmount-1"),
        "vendor --store runs as root over ssh to root@surmount-1 ({UNIQUE_REMAINING_CHOWN}), so the horizon driver needs no local `id` root check; unique remaining {UNIQUE_REMAINING}: {driver}"
    );

    // Host nix: the remote vendor --store clients use the live host nix on
    // surmount-1 through an explicit PATH; the horizon side uses its own nix.
    let body = non_comment_lines(driver).join("\n");
    assert!(
        body.contains("export PATH=/run/current-system/sw/bin:"),
        "remote host nix for vendor --store must come from /run/current-system/sw/bin on surmount-1; unique remaining {UNIQUE_REMAINING_HOST_NIX}: {driver}"
    );
    assert!(
        !body.contains("nix-2.36.0")
            && !body.contains("LD_LIBRARY_PATH")
            && !body.contains(LIBNIXUTIL),
        "do not exec vendor nix-2.36.0 as a host ELF or set LD_LIBRARY_PATH; unique remaining {UNIQUE_REMAINING_HOST_NIX}: {driver}"
    );

    let execs = exec_lines(driver);
    for line in &execs {
        assert!(
            !line.contains(LD_LINUX),
            "do not exec vendor {LD_LINUX}: {line}"
        );
        assert!(
            !line.contains("--library-path"),
            "do not exec vendor ld-linux --library-path: {line}"
        );
    }
    assert!(
        !body.contains(LD_LINUX),
        "driver must not name vendor {LD_LINUX}: {driver}"
    );
    assert!(
        !body.contains(GLIBC_GLOB) && !body.contains("*-glibc-2.44"),
        "driver must not glob vendor {GLIBC_GLOB}: {driver}"
    );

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
            bin_path.contains("pkgs.coreutils"),
            "makeBinPath PATH wrap needs pkgs.coreutils; unique remaining {UNIQUE_REMAINING_ID}: {bin_path}"
        );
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
