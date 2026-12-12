//! Horizon `apps.deploy` and `apps.deploy-dry-run` must be vendor SSH
//! drivers. Laptop `nix run .#deploy` must not interpolate
//! `deploy-rs.packages` / a deploy-rs store path. Vendor inner dry-run
//! argv is vendor `--store` `run .#deploy-rs-switch -- --dry-run`.
//!
//! Unique remaining this dest-contract would have caught (quoted Operator
//! `just deploy` / `nix run .#deploy` after a green vendor
//! `surmount-deploy-host --dry-run`):
//!
//! ```text
//! cannot add path '/nix/store/4w7i8bjhf4kmfbf54ll9ch42gzyjw962-cargo-1.100.1' because it lacks a signature by a trusted key
//! Cannot build '/nix/store/ndh915n4qfqpj12fbk3a2s2lxqgisd9j-auditable-cargo-1.100.1.drv'. Reason: builder failed with exit code 1
//! ```
//!
//! That class also includes laptop realize of deploy-rs against rustc
//! 1.85.0 and glibc 2.40-66, fetching from `https://cache.nixos.org` onto
//! horizon `/nix/store` (python3-minimal-3.12.9), then copying bootstrap
//! `.drv` paths to `ssh-ng://nixbuilder@surmount-1`.
//!
//! Vendor `--store` on surmount-1 is the product path. Do not set
//! `require-sigs` false. Do not wrap `pkgs.openssh`. Do not nest vendor
//! `nix run .#deploy-dry-run`. Do not use flake ref
//! `path:/mnt/hdd/projects/server`. A green vendor
//! `surmount-deploy-host --dry-run` is not proof `just deploy` will succeed.

const UNIQUE_REMAINING: &str = concat!(
    "cannot add path '/nix/store/4w7i8bjhf4kmfbf54ll9ch42gzyjw962-cargo-1.100.1' ",
    "because it lacks a signature by a trusted key"
);

const UNIQUE_REMAINING_AUDITABLE: &str = concat!(
    "Cannot build '/nix/store/ndh915n4qfqpj12fbk3a2s2lxqgisd9j-auditable-cargo-1.100.1.drv'. ",
    "Reason: builder failed with exit code 1"
);

const VENDOR_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";
const RUN_SWITCH: &str = "run .#deploy-rs-switch";
const RUN_SWITCH_DRY: &str = "run .#deploy-rs-switch -- --dry-run";
const LAPTOP_DEPLOY_APP: &str = "deploy = import ./nix/deploy-app.nix";
const SWITCH_APP: &str = "deploy-rs-switch = import ./nix/deploy-app.nix";
const VENDOR_HELPER: &str =
    "/mnt/hdd/projects/server/.grok-scratch/vendor-deploy-dry-run-systemd.sh";

fn flake_text() -> &'static str {
    include_str!("../../../flake.nix")
}

fn driver_text() -> &'static str {
    include_str!("../../../nix/deploy-dry-run-horizon.nix")
}

fn app_text() -> &'static str {
    include_str!("../../../nix/deploy-app.nix")
}

fn just_text() -> &'static str {
    include_str!("../../../justfile")
}

fn apps_text() -> &'static str {
    include_str!("../../../nix/just-recipe-apps.nix")
}

fn vendor_helper_text() -> Option<String> {
    std::fs::read_to_string(VENDOR_HELPER).ok()
}

fn non_comment_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| !line.trim().starts_with('#'))
        .collect()
}

fn exec_or_cmd_lines(text: &str) -> Vec<&str> {
    non_comment_lines(text)
        .into_iter()
        .filter(|line| {
            let t = line.trim();
            (t.contains("exec ") || t.contains("CMD=") || t.contains("run .#"))
                && !t.contains("FAIL_CLOSED")
                && !t.starts_with("echo ")
        })
        .collect()
}

#[test]
fn horizon_apps_deploy_must_not_realize_deploy_rs_on_laptop() {
    let flake = flake_text();
    let driver = driver_text();
    let app = app_text();
    let just = just_text();
    let apps = apps_text();

    assert_eq!(
        UNIQUE_REMAINING,
        concat!(
            "cannot add path '/nix/store/4w7i8bjhf4kmfbf54ll9ch42gzyjw962-cargo-1.100.1' ",
            "because it lacks a signature by a trusted key"
        )
    );
    assert_eq!(
        UNIQUE_REMAINING_AUDITABLE,
        concat!(
            "Cannot build '/nix/store/ndh915n4qfqpj12fbk3a2s2lxqgisd9j-auditable-cargo-1.100.1.drv'. ",
            "Reason: builder failed with exit code 1"
        )
    );

    assert!(
        !just.contains("nix run .#deploy -- \"$@\""),
        "just deploy must not be laptop nix run .#deploy; unique remaining {UNIQUE_REMAINING}; also {UNIQUE_REMAINING_AUDITABLE}"
    );
    assert!(
        !just.contains("nix run .#deploy-dry-run -- \"$@\""),
        "just deploy-dry-run must not be laptop nix run .#deploy-dry-run; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !apps.contains("\"deploy\""),
        "deploy stays out of the surmount-deploy-host argv0 farm; unique remaining {UNIQUE_REMAINING}: {apps}"
    );

    assert!(
        !flake.contains(LAPTOP_DEPLOY_APP),
        "horizon apps.deploy must not interpolate nix/deploy-app.nix (that realizes deploy-rs.packages / rustc 1.85.0 / glibc 2.40-66 / python3-minimal onto laptop /nix/store, then unsigned vendor cargo). Unique remaining {UNIQUE_REMAINING}; also {UNIQUE_REMAINING_AUDITABLE}: look for `{LAPTOP_DEPLOY_APP}`"
    );
    assert!(
        flake.contains(SWITCH_APP),
        "flake apps.deploy-rs-switch must import nix/deploy-app.nix as vendor-only; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        flake.contains("./nix/deploy-dry-run-horizon.nix"),
        "horizon apps.deploy and apps.deploy-dry-run must be vendor SSH drivers; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        flake.contains("vendorDryRun = false"),
        "horizon apps.deploy vendor inner is run .#deploy-rs-switch without --dry-run; unique remaining {UNIQUE_REMAINING}"
    );

    assert!(
        app.contains("deploy-rs.packages."),
        "vendor-only deploy-app.nix still references deploy-rs.packages; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        app.contains("/bin/deploy") && app.contains("exec ") && app.contains("--skip-checks"),
        "deploy-app.nix still execs deploy-rs --skip-checks; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        app.contains("--dry-activate"),
        "deploy-app.nix must exec deploy-rs --dry-activate (serokell deploy-rs 34e1c589 src/cli.rs dry_activate). Clap has no --dry-run. Recapture EXIT=2 was unexpected argument --dry-run. Unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        app.contains(r#"[ "$a" = "--dry-run" ]"#),
        "deploy-app.nix must map approved inner --dry-run onto --dry-activate so vendor `run .#deploy-rs-switch -- --dry-run` is not a clap miss; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        app.contains("/run/current-system/sw/bin"),
        "deploy-app.nix must put live host nix on PATH so deploy-rs Command::new(\"nix\") is not ENOENT (recapture EXIT=1 flake support). Do not exec vendor nix-2.36.0 as a host ELF against live glibc. Unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app.contains("nix-2.36.0"),
        "deploy-app.nix must not interpolate vendor nix-2.36.0 (GLIBC_2.43 host ELF); unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app.contains("surmount-deploy-host"),
        "nix/deploy-app.nix must not exec surmount-deploy-host; unique remaining {UNIQUE_REMAINING}"
    );

    assert!(
        driver.contains(&format!("--store {VENDOR_STORE}")),
        "vendor dry-run inner argv must pass --store {VENDOR_STORE}; unique remaining {UNIQUE_REMAINING}: {driver}"
    );
    assert!(
        !non_comment_lines(driver).join("\n").contains(RUN_SWITCH),
        "horizon driver must not call the retired vendor `{RUN_SWITCH}` activator (`{RUN_SWITCH_DRY}`); deploy-rs runs on horizon from the pinned input; unique remaining {UNIQUE_REMAINING}; also {UNIQUE_REMAINING_AUDITABLE}: {driver}"
    );
    assert!(
        driver.contains("\"$deploy_bin/bin/deploy\"")
            && driver.contains("--skip-checks --remote-build")
            && driver.contains("path:''${horizon_stage}#packages.''${nix_system}.deploy-rs"),
        "horizon driver must run deploy-rs realized at runtime from path:''${{horizon_stage}}#packages.''${{nix_system}}.deploy-rs with --skip-checks --remote-build; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        just_text().contains("path:${horizon_stage}#packages.${nix_system}.deploy-rs"),
        "justfile must realize deploy-rs from path:${{horizon_stage}}#packages.${{nix_system}}.deploy-rs; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        driver.contains("nix build --builders \"$empty_builders\"")
            && driver.contains("empty_builders=\"\""),
        "horizon driver must realize deploy-rs with empty builders so nothing is offloaded to surmount-1; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        driver.contains("--dry-run"),
        "vendor dry-run inner argv must pass --dry-run (deploy-rs builds the profile and does not activate); unique remaining {UNIQUE_REMAINING}: {driver}"
    );
    assert!(
        !driver.contains("deploy-rs.packages"),
        "horizon vendor SSH driver must not interpolate deploy-rs.packages (laptop cache.nixos.org rustc 1.85.0 / glibc 2.40-66 / python3-minimal); unique remaining {UNIQUE_REMAINING}: {driver}"
    );
    assert!(
        !driver.contains("require-sigs"),
        "do not set require-sigs false: unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !driver.contains("pkgs.openssh"),
        "do not wrap pkgs.openssh: unique remaining {UNIQUE_REMAINING}"
    );
    let forbidden_checkout_ref = format!("{FORBIDDEN_PATH_FLAKE}\"");
    assert!(
        !driver.contains(&forbidden_checkout_ref)
            && !driver.contains(&format!("{FORBIDDEN_PATH_FLAKE}#")),
        "forbidden vendor checkout flake ref {FORBIDDEN_PATH_FLAKE}; unique remaining {UNIQUE_REMAINING}"
    );
    for line in exec_or_cmd_lines(driver) {
        assert!(
            !line.contains("run .#deploy-dry-run"),
            "nested vendor nix run .#deploy-dry-run is forbidden; unique remaining {UNIQUE_REMAINING}: {line}"
        );
    }
    assert!(
        driver.contains("IdentityFile")
            && driver.contains("id_ed25519")
            && driver.contains("BatchMode=yes")
            && driver.contains("IdentitiesOnly=yes"),
        "occupancy IdentityFile /home/hunter/.ssh/id_ed25519, BatchMode, IdentitiesOnly stay; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        driver.contains("printf '%q' \"$1\""),
        "remote bash -lc script stays %q-quoted so ssh word splitting cannot corrupt it; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        driver.contains("writeTextFile") && driver.contains("program = \"${program}\""),
        "horizon apps stay writeTextFile drivers (no interpolated deploy-rs store path); unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !driver.contains("cache.nixos.org"),
        "horizon driver must not fetch from cache.nixos.org onto laptop /nix/store; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !driver.contains("ssh-ng://nixbuilder"),
        "horizon driver must not copy bootstrap paths to ssh-ng://nixbuilder@surmount-1; unique remaining {UNIQUE_REMAINING}"
    );
    for line in non_comment_lines(driver) {
        if let Some(i) = line.find("ssh-ng://") {
            assert!(
                line[i..].starts_with(
                    "ssh-ng://root@surmount-1?remote-store=/mnt/hdd/projects/server/vendor/nix-store"
                ),
                "the only ssh-ng store the driver may name is root@surmount-1 remote-store vendor (remote sign, key stays on horizon); unique remaining {UNIQUE_REMAINING}: {line}"
            );
        }
    }
    assert!(
        driver.contains("--to daemon") && !driver.contains("--no-check-sigs"),
        "live import is copy --to daemon with signatures checked; never --no-check-sigs; unique remaining {UNIQUE_REMAINING}"
    );

    if let Some(helper) = vendor_helper_text() {
        assert!(
            helper.contains(&format!("--store {VENDOR_STORE}")),
            "vendor helper CMD must pass --store {VENDOR_STORE}; unique remaining {UNIQUE_REMAINING}"
        );
        assert!(
            helper.contains(RUN_SWITCH) && helper.contains("--dry-run"),
            "vendor helper inner CMD must be vendor --store `{RUN_SWITCH_DRY}`; unique remaining {UNIQUE_REMAINING}; also {UNIQUE_REMAINING_AUDITABLE}"
        );
        for line in exec_or_cmd_lines(&helper) {
            let t = line.trim();
            if t.starts_with("if [[") || t.contains("FAIL_CLOSED") {
                continue;
            }
            assert!(
                !line.contains("run .#deploy-dry-run"),
                "vendor helper must not nest .#deploy-dry-run; unique remaining {UNIQUE_REMAINING}: {line}"
            );
        }
        assert!(
            helper.contains("FAIL_CLOSED") && helper.contains("run .#deploy-dry-run"),
            "vendor helper must fail closed against nested .#deploy-dry-run; unique remaining {UNIQUE_REMAINING}"
        );
        assert!(
            !helper.contains(&format!("{FORBIDDEN_PATH_FLAKE}\""))
                && !helper.contains(&format!("{FORBIDDEN_PATH_FLAKE}#")),
            "forbidden vendor checkout flake ref in helper; unique remaining {UNIQUE_REMAINING}"
        );
        for line in non_comment_lines(&helper) {
            let t = line.trim();
            if t.starts_with("echo ") || t.contains("FAIL_CLOSED") {
                continue;
            }
            assert!(
                !t.contains("require-sigs"),
                "do not set require-sigs false in vendor helper command line; unique remaining {UNIQUE_REMAINING}: {line}"
            );
        }
    }
}
