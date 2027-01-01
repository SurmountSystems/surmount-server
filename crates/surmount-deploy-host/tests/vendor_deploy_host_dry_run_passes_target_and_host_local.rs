//! The shared Rust deploy pipeline (`deploy_pipeline.rs`, run by
//! `just deploy` and `just deploy-dry-run`) maps the dry run to deploy-rs
//! `--dry-activate` and hands deploy-rs only the staged
//! `path:<stage>#mail-vps` node. It never passes `--target` or
//! `--host-local` (those flags belong to `just deploy-host` and the crate
//! CLI). Nested `run .#deploy-dry-run` stays forbidden.
//!
//! Unique remaining this dest-contract would have caught (quoted vendor
//! helper `nix --store vendor run .#surmount-deploy-host -- --dry-run`
//! WITHOUT `--target` and WITHOUT `--host-local`, CWD
//! `/mnt/hdd/projects/server`, flake `.`, NIX_STORE unset, User=root):
//!
//! EXIT=1 START=`2026-12-08T06:33:50Z` END=`2026-12-08T06:34:26Z`
//!
//! ```text
//! deploy-host: target required: pass --target HOST or set SURMOUNT_DEPLOY_TARGET (never a committed real box default)
//! ```
//!
//! The Rust crate CLI still refuses a committed real-box default. The
//! pipeline names the default host once (`DEFAULT_HOST`, `--host` for
//! surmount-2), takes host-local
//! from `$HOME/.local/share/surmount/host-local`, and syncs it onto
//! `/root/surmount-server/host-local`. Do not set `require-sigs` false.
//! Do not wrap `pkgs.openssh`. Do not use flake ref
//! `path:/mnt/hdd/projects/server`. Do not exec nested
//! `run .#deploy-dry-run`.

const UNIQUE_REMAINING: &str = concat!(
    "deploy-host: target required: pass --target HOST or set ",
    "SURMOUNT_DEPLOY_TARGET (never a committed real box default)"
);

const VENDOR_TARGET: &str = "root@surmount-1";
const VENDOR_HOST_LOCAL: &str = "/root/surmount-server/host-local";
const HORIZON_HOST_LOCAL: &str = ".local/share/surmount/host-local";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";
const NESTED_DEPLOY_DRY_RUN: &str = "run .#deploy-dry-run";
const DEPLOY_BIN: &str = "\"{deploy_bin}/bin/deploy\"";

/// Production half of deploy_pipeline.rs (the shared deploy path).
fn driver_text() -> &'static str {
    include_str!("../src/deploy_pipeline.rs")
        .split("#[cfg(test)]")
        .next()
        .unwrap_or("")
}

fn just_text() -> &'static str {
    include_str!("../../../justfile")
}

fn crate_args_text() -> &'static str {
    include_str!("../src/args.rs")
}

fn non_comment_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| !line.trim().starts_with('#'))
        .collect()
}

#[test]
fn vendor_surmount_deploy_host_dry_run_passes_target_and_host_local() {
    let driver = driver_text();
    let just = just_text();
    let args = crate_args_text();
    let flake = include_str!("../../../flake.nix");

    assert_eq!(
        UNIQUE_REMAINING,
        concat!(
            "deploy-host: target required: pass --target HOST or set ",
            "SURMOUNT_DEPLOY_TARGET (never a committed real box default)"
        )
    );

    assert!(
        include_str!("../../../nix/just-recipe-apps.nix").contains("\"deploy-dry-run\"")
            && !flake.contains("deploy-dry-run-horizon.nix"),
        "apps.deploy-dry-run must be the surmount-deploy-host recipe app; unique remaining was {UNIQUE_REMAINING}"
    );

    assert!(
        args.contains("never a committed real box default"),
        "crate CLI must still refuse a committed real-box default; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !args.contains("root@surmount-1"),
        "crate CLI must not commit vendor target {VENDOR_TARGET} as a default: {args}"
    );
    assert!(
        !args.contains(VENDOR_HOST_LOCAL),
        "crate CLI must not commit vendor host-local {VENDOR_HOST_LOCAL} as a default: {args}"
    );

    // Pipeline facts: one default host, host-local from $HOME, synced onto
    // the box copy. No hardcoded home directory. deploy-rs is run once,
    // handed only the staged mail-vps node; the dry run adds only
    // --dry-activate.
    let body = non_comment_lines(driver).join("\n");
    assert!(
        body.contains("pub const DEFAULT_HOST: &str = \"surmount-1\";")
            && body.contains("format!(\"root@{}\", self.host)")
            && body.contains(&format!(
                "const HOST_LOCAL_DST: &str = \"{VENDOR_HOST_LOCAL}\";"
            ))
            && body.contains(HORIZON_HOST_LOCAL),
        "deploy_pipeline.rs: target {VENDOR_TARGET} by default, host-local source ~/{HORIZON_HOST_LOCAL} and destination {VENDOR_HOST_LOCAL} must stay"
    );
    assert!(
        !body.contains("/home/hunter"),
        "deploy_pipeline.rs must not hardcode /home/hunter"
    );
    assert!(
        !body.contains(VENDOR_TARGET),
        "deploy_pipeline.rs must not hardcode {VENDOR_TARGET}; use --host"
    );
    assert_eq!(
        body.matches(DEPLOY_BIN).count(),
        1,
        "deploy-rs must be invoked exactly once for deploy and dry run; unique remaining {UNIQUE_REMAINING}"
    );
    let rs_args = body
        .split("pub fn deploy_rs_args(")
        .nth(1)
        .and_then(|r| r.split("\n}\n").next())
        .expect("deploy_rs_args");
    assert!(
        rs_args.contains("#mail-vps"),
        "deploy-rs must be handed the staged mail-vps node ({UNIQUE_REMAINING})"
    );
    assert!(
        rs_args.contains(
            "if mode == DeployMode::DryRun {\n        args.push(\"--dry-activate\".to_string());"
        ),
        "dry run must map onto deploy-rs --dry-activate; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !rs_args.contains("--target") && !rs_args.contains("--host-local"),
        "deploy-rs must not take --target/--host-local (those flags are just deploy-host); unique remaining {UNIQUE_REMAINING}"
    );
    for (source, text) in [("deploy_pipeline.rs", body.as_str()), ("justfile", just)] {
        assert!(
            !text.contains(NESTED_DEPLOY_DRY_RUN),
            "{source} must not exec nested {NESTED_DEPLOY_DRY_RUN} ({UNIQUE_REMAINING})"
        );
        assert!(
            !text.contains("require-sigs") && !text.contains("pkgs.openssh"),
            "{source} must not set require-sigs false or wrap pkgs.openssh"
        );
        assert!(
            !text.contains(&format!("{FORBIDDEN_PATH_FLAKE}\""))
                && !text.contains(&format!("{FORBIDDEN_PATH_FLAKE}#")),
            "{source}: forbidden vendor checkout flake ref {FORBIDDEN_PATH_FLAKE}"
        );
    }
}
