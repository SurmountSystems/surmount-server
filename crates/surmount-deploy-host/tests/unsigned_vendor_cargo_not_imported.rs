//! Laptop `nix run .#deploy-dry-run` / shipped `just deploy-dry-run` must
//! not import unsigned vendor cargo onto horizon `/nix/store`.
//!
//! Unique remaining that this dest-contract would have caught:
//! `cannot add path '/nix/store/4w7i8bjhf4kmfbf54ll9ch42gzyjw962-cargo-1.100.1' because it lacks a signature by a trusted key`
//!
//! Vendor `--store` on surmount-1 is the product path. Do not set
//! `require-sigs` false. Do not wrap `pkgs.openssh`.

const UNIQUE_REMAINING: &str = concat!(
    "cannot add path '/nix/store/4w7i8bjhf4kmfbf54ll9ch42gzyjw962-cargo-1.100.1' ",
    "because it lacks a signature by a trusted key"
);

const VENDOR_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";

#[test]
fn laptop_deploy_dry_run_must_not_import_unsigned_vendor_cargo() {
    let justfile = include_str!("../../../justfile");
    let flake = include_str!("../../../flake.nix");
    let apps = include_str!("../../../nix/just-recipe-apps.nix");
    let driver = include_str!("../../../nix/deploy-dry-run-horizon.nix");

    assert!(
        !justfile.contains("nix run .#deploy-dry-run -- \"$@\""),
        "just deploy-dry-run must not be laptop nix run .#deploy-dry-run; unique remaining was {UNIQUE_REMAINING}"
    );
    assert!(
        apps.contains("\"deploy-dry-run\""),
        "just-recipe-apps may still farm the deploy-dry-run name for vendor wrap tests"
    );

    let apps_import = flake
        .find("import ./nix/just-recipe-apps.nix")
        .expect("flake.nix must still import just-recipe-apps.nix");
    let horizon = flake.find("./nix/deploy-dry-run-horizon.nix");
    assert!(
        horizon.is_some(),
        "flake apps.deploy-dry-run must import nix/deploy-dry-run-horizon.nix so horizon nix run does not realize surmount-just-recipe-apps / crane surmount-deploy-host (unsigned vendor cargo-1.100.1). Unique remaining: {UNIQUE_REMAINING}"
    );
    let horizon_at = horizon.expect("horizon driver path");
    assert!(
        horizon_at > apps_import,
        "horizon driver must override just-recipe-apps after that import so nix run .#deploy-dry-run does not force the crane farm"
    );

    assert!(
        driver.contains(&format!("--store {VENDOR_STORE}")),
        "horizon driver must pass vendor --store on surmount-1, not copy vendor store onto laptop /nix/store: {driver}"
    );
    assert!(
        !driver.contains("require-sigs"),
        "do not set require-sigs false as the product fix: {driver}"
    );
    assert!(
        !driver.contains("pkgs.openssh"),
        "do not wrap pkgs.openssh: {driver}"
    );
    assert!(
        !driver.contains("packages.surmount-deploy-host"),
        "horizon driver must not interpolate crane surmount-deploy-host (that copies unsigned vendor cargo): {driver}"
    );
    assert!(
        !driver.contains("surmount-just-recipe-apps"),
        "horizon driver must not realize the just-recipe-apps crane farm: {driver}"
    );
    let forbidden_checkout_ref = format!("{FORBIDDEN_PATH_FLAKE}\"");
    assert!(
        !driver.contains(&forbidden_checkout_ref)
            && !driver.contains(&format!("{FORBIDDEN_PATH_FLAKE}#")),
        "forbidden vendor checkout flake ref {FORBIDDEN_PATH_FLAKE}: {driver}"
    );
    let commands: String = driver
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        !commands.contains("run .#deploy-rs-switch") && !commands.contains("run .#deploy-dry-run"),
        "driver must not call the retired vendor .#deploy-rs-switch activator and must not nest .#deploy-dry-run: {driver}"
    );
    assert!(
        justfile.contains("path:${horizon_stage}#packages.${nix_system}.deploy-rs")
            && justfile.contains("--builders"),
        "justfile must realize deploy-rs from path:${{horizon_stage}}#packages.${{nix_system}}.deploy-rs with --builders, never unsigned vendor cargo; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        driver.contains("path:''${horizon_stage}#packages.''${nix_system}.deploy-rs")
            && driver.contains("--builders"),
        "horizon driver must realize deploy-rs from path:''${{horizon_stage}}#packages.''${{nix_system}}.deploy-rs with --builders, never unsigned vendor cargo; unique remaining {UNIQUE_REMAINING}: {driver}"
    );
    assert!(
        driver.contains("max-jobs 32") && driver.contains("cores 32"),
        "vendor dry-run stays 32 jobs: {driver}"
    );
    assert!(
        !driver.contains("inherit program"),
        "flake apps.deploy-dry-run.program must be a store-path string, not inherit of a writeTextFile derivation set: {driver}"
    );
    assert!(
        driver.contains("program = \"${program}\""),
        "flake apps.deploy-dry-run.program must interpolate the writeTextFile derivation to a string: {driver}"
    );
}
