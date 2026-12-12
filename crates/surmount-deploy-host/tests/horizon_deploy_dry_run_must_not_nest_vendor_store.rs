//! The horizon pipeline (`nix/deploy-dry-run-horizon.nix`) must never
//! run a nested vendor `nix --store /mnt/hdd/projects/server/vendor/nix-store`
//! client, and must never overlap two vendor `--store` clients.
//!
//! Unique remaining this dest-contract would have caught (quoted vendor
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
//! Law now: the old vendor-bound parent nix and its `/proc/$PPID/exe`
//! vendor branch are retired. Every vendor `--store` client is one ssh
//! call from horizon to root@surmount-1, and `require_idle` (COUNT=0)
//! runs before each of them. No `exec` of a vendor `--store` client, no
//! nested `.#deploy-dry-run`, no vendor ld-linux, no vendor glibc glob.
//! Do not set `require-sigs` false. Do not wrap `pkgs.openssh`. Do not
//! use flake ref `path:/mnt/hdd/projects/server`.

const UNIQUE_REMAINING: &str = concat!(
    "error: changing ownership of ",
    "\"/mnt/hdd/projects/server/vendor/nix-store/nix/store\": Invalid argument"
);

const VENDOR_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";
const LD_LINUX: &str = "ld-linux-x86-64.so.2";
const GLIBC_GLOB: &str = "*-glibc-2.44*/lib";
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

fn exec_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| {
            let trimmed = line.trim();
            trimmed.contains("exec ") && !trimmed.starts_with('#')
        })
        .collect()
}

#[test]
fn horizon_deploy_dry_run_must_not_nest_vendor_store() {
    let driver = driver_text();
    let flake = include_str!("../../../flake.nix");

    assert!(
        flake.contains("./nix/deploy-dry-run-horizon.nix"),
        "flake apps.deploy-dry-run must still import the horizon driver; unique remaining was {UNIQUE_REMAINING}"
    );

    let body = non_comment_lines(driver).join("\n");

    let nested: Vec<&str> = exec_lines(&body)
        .into_iter()
        .filter(|line| line.contains("--store") && line.contains(VENDOR_STORE))
        .collect();
    assert!(
        nested.is_empty(),
        "driver must not exec a vendor `nix --store {VENDOR_STORE}` client (unique remaining {UNIQUE_REMAINING}): {nested:?}"
    );
    for line in exec_lines(&body) {
        assert!(
            !line.contains(NESTED_DEPLOY_DRY_RUN) && !line.contains(RUN_SWITCH),
            "driver must not exec nested {NESTED_DEPLOY_DRY_RUN} or the retired {RUN_SWITCH} ({UNIQUE_REMAINING}): {line}"
        );
        assert!(
            !line.contains(LD_LINUX),
            "do not exec vendor {LD_LINUX}: {line}"
        );
    }
    assert!(
        !body.contains(NESTED_DEPLOY_DRY_RUN) && !body.contains(RUN_SWITCH),
        "driver must not name nested {NESTED_DEPLOY_DRY_RUN} or the retired {RUN_SWITCH} in any command ({UNIQUE_REMAINING})"
    );
    assert!(
        !body.contains("/proc/") && !body.contains("PPID"),
        "the vendor-bound parent nix (/proc/$PPID/exe) is retired; the driver must not exec a parent nix ({UNIQUE_REMAINING})"
    );

    // One vendor --store client at a time: require_idle (COUNT=0) is
    // defined, runs before the vendor build, and runs again right before
    // the remote sign, which is the other vendor client.
    assert!(
        body.contains("require_idle() {")
            && body.contains(&format!("--store {VENDOR_STORE}\" | grep -q .")),
        "driver must define require_idle as a COUNT=0 check on vendor --store clients ({UNIQUE_REMAINING})"
    );
    let first_idle = body
        .find("\n      require_idle\n")
        .expect("require_idle call missing");
    let build = body
        .find("activatable=$(rbash")
        .expect("vendor build step missing");
    assert!(
        first_idle < build,
        "require_idle must run before the vendor build ({UNIQUE_REMAINING})"
    );
    let sign = body.find("store sign").expect("remote sign step missing");
    let last_idle = body
        .rmatch_indices("\n      require_idle\n")
        .next()
        .map(|(i, _)| i)
        .unwrap();
    assert!(
        build < last_idle && last_idle < sign,
        "require_idle must run again between the vendor build and the remote sign, which is a second vendor client ({UNIQUE_REMAINING})"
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
        "do not exec vendor {LD_LINUX}: {driver}"
    );
    assert!(
        !driver.contains(GLIBC_GLOB) && !driver.contains("*-glibc-2.44"),
        "do not glob vendor {GLIBC_GLOB}: {driver}"
    );
    let forbidden_checkout_ref = format!("{FORBIDDEN_PATH_FLAKE}\"");
    assert!(
        !driver.contains(&forbidden_checkout_ref)
            && !driver.contains(&format!("{FORBIDDEN_PATH_FLAKE}#")),
        "forbidden vendor checkout flake ref {FORBIDDEN_PATH_FLAKE}: {driver}"
    );
    assert!(
        driver.contains("program = \"${program}\""),
        "flake apps.deploy-dry-run.program must interpolate the writeTextFile derivation to a string: {driver}"
    );
    assert!(
        driver.contains("max-jobs 32") && driver.contains("cores 32"),
        "vendor dry-run stays 32 jobs: {driver}"
    );
}
