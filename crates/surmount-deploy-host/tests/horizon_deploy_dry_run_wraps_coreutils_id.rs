//! Extra-disk `nix run .#deploy-dry-run` wrap PATH needs `pkgs.coreutils`
//! (`makeBinPath` / writeTextFile path). Bare PATH `id` is forbidden.
//! Extra-disk `--store` as root still fail-closed (chown Invalid argument)
//! using coreutils `id`, not PATH `id`. Host nix for extra-disk `--store`
//! must not be empty after `nix run` with a PATH that has no nix.
//!
//! Unique remaining this dest-contract would have caught (quoted extra-disk
//! `nix run .#deploy-dry-run`, store `/mnt/hdd/projects/server/vendor/nix-store`,
//! CWD `/mnt/hdd/projects/server`, flake `.`, NIX_STORE unset):
//!
//! EXIT=2 START=`2026-12-08T05:52:35Z` END=`05:52:43Z` wall 8s
//!
//! ```text
//! this derivation will be built:
//!   /nix/store/b5a677a5ls9nkg58dh0hiw53sdnf8pw1-deploy-dry-run-extra-disk.drv
//! building '/nix/store/b5a677a5ls9nkg58dh0hiw53sdnf8pw1-deploy-dry-run-extra-disk.drv'...
//! /nix/store/7c2657iab68p3sqs6zlwkm7gsm8k9f20-deploy-dry-run-extra-disk: line 21: id: command not found
//! /nix/store/7c2657iab68p3sqs6zlwkm7gsm8k9f20-deploy-dry-run-extra-disk: line 21: [: : integer expected
//! deploy-dry-run: host nix for extra-disk --store missing
//! ```
//!
//! Do not require `/run/current-system/sw/bin/nix`. Do not exec extra-disk
//! `ld-linux-x86-64.so.2`. Do not glob extra-disk `*-glibc-2.44*/lib`. PATH
//! wrap extra-disk nix-2.36.0/bin first. `LD_LIBRARY_PATH` extra-disk
//! nix-2.36.0 lib (`libnixutil.so.2.36.0`). Exec extra-disk nix-2.36.0 after
//! that wrap, or a host nix found without current-system. Do not set
//! `require-sigs` false. Do not wrap `pkgs.openssh`. Do not use flake ref
//! `path:/mnt/hdd/projects/server`.

const UNIQUE_REMAINING: &str = concat!(
    "this derivation will be built:\n",
    "  /nix/store/b5a677a5ls9nkg58dh0hiw53sdnf8pw1-deploy-dry-run-extra-disk.drv\n",
    "building '/nix/store/b5a677a5ls9nkg58dh0hiw53sdnf8pw1-deploy-dry-run-extra-disk.drv'...\n",
    "/nix/store/7c2657iab68p3sqs6zlwkm7gsm8k9f20-deploy-dry-run-extra-disk: line 21: id: command not found\n",
    "/nix/store/7c2657iab68p3sqs6zlwkm7gsm8k9f20-deploy-dry-run-extra-disk: line 21: [: : integer expected\n",
    "deploy-dry-run: host nix for extra-disk --store missing"
);

const UNIQUE_REMAINING_ID: &str = "id: command not found";
const UNIQUE_REMAINING_HOST_NIX: &str = "deploy-dry-run: host nix for extra-disk --store missing";
const UNIQUE_REMAINING_CHOWN: &str = concat!(
    "error: changing ownership of ",
    "\"/mnt/hdd/projects/server/vendor/nix-store/nix/store\": Invalid argument"
);
const COREUTILS_ID: &str = "${pkgs.coreutils}/bin/id";
const CURRENT_SYSTEM_NIX: &str = "/run/current-system/sw/bin/nix";
const LD_LINUX: &str = "ld-linux-x86-64.so.2";
const GLIBC_GLOB: &str = "*-glibc-2.44*/lib";
const LIBNIXUTIL: &str = "libnixutil.so.2.36.0";
const EXTRA_DISK_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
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

fn path_wraps_pinned_nix_bin_before_exec(driver: &str) -> bool {
    driver.contains("nix-2.36.0")
        && (driver.contains("export PATH=") || driver.contains("PATH=\""))
        && (driver.contains("/bin:") || driver.contains("/bin:$PATH") || driver.contains("/bin:$"))
}

fn nix_lib_on_dynamic_loader(driver: &str) -> bool {
    driver.contains("LD_LIBRARY_PATH")
        && (driver.contains("/lib") || driver.contains("makeLibraryPath"))
        && driver.contains(LIBNIXUTIL)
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

fn uses_coreutils_id(driver: &str) -> bool {
    let body = non_comment_lines(driver).join("\n");
    body.contains(COREUTILS_ID) && body.contains("id -u")
}

fn finds_host_nix_without_current_system_or_execs_wrapped_extra_disk_nix(driver: &str) -> bool {
    let body = non_comment_lines(driver).join("\n");
    let parent = body.contains("/proc/")
        && (body.contains("/exe") || body.contains("PPID") || body.contains("$PPID"));
    let extra_disk_exec = body.contains("nix_bin")
        && (body.contains("saved_nix=\"$nix_bin\"")
            || body.contains("saved_nix=$nix_bin")
            || body.contains("exec \"$nix_bin\"")
            || body.contains("exec $nix_bin"));
    parent || extra_disk_exec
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
        uses_coreutils_id(driver),
        "extra-disk --store as root still fail-closed ({UNIQUE_REMAINING_CHOWN}) using coreutils `id`, not PATH `id`; unique remaining {UNIQUE_REMAINING}: {driver}"
    );
    assert!(
        driver.contains(UNIQUE_REMAINING_CHOWN),
        "non-root extra-disk --store must still quote {UNIQUE_REMAINING_CHOWN}: {driver}"
    );

    assert!(
        finds_host_nix_without_current_system_or_execs_wrapped_extra_disk_nix(driver),
        "host nix for extra-disk --store must not be empty after nix run with a PATH that has no nix; exec extra-disk nix-2.36.0 after PATH wrap plus LD_LIBRARY_PATH, or find host nix without current-system; unique remaining {UNIQUE_REMAINING_HOST_NIX}: {driver}"
    );
    assert!(
        !driver.contains(CURRENT_SYSTEM_NIX),
        "do not require {CURRENT_SYSTEM_NIX} (wrap dest-contract); unique remaining {UNIQUE_REMAINING}: {driver}"
    );

    let execs = exec_lines(driver);
    assert!(
        !execs.is_empty(),
        "horizon driver must still exec extra-disk --store dry-run; unique remaining {UNIQUE_REMAINING}"
    );
    for line in &execs {
        assert!(
            !line.contains(LD_LINUX),
            "do not exec extra-disk {LD_LINUX}: {line}"
        );
        assert!(
            !line.contains("--library-path"),
            "do not exec extra-disk ld-linux --library-path: {line}"
        );
    }
    let body = non_comment_lines(driver).join("\n");
    assert!(
        !body.contains(LD_LINUX),
        "driver must not name extra-disk {LD_LINUX}: {driver}"
    );
    assert!(
        !body.contains(GLIBC_GLOB) && !body.contains("*-glibc-2.44"),
        "driver must not glob extra-disk {GLIBC_GLOB}: {driver}"
    );
    assert!(
        path_wraps_pinned_nix_bin_before_exec(driver),
        "wrap PATH must put extra-disk nix-2.36.0/bin first: {driver}"
    );
    assert!(
        driver.contains(LIBNIXUTIL),
        "driver must still name {LIBNIXUTIL}: {driver}"
    );
    assert!(
        nix_lib_on_dynamic_loader(driver),
        "PATH wrap must put extra-disk nix-2.36.0 lib on LD_LIBRARY_PATH for {LIBNIXUTIL}: {driver}"
    );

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
