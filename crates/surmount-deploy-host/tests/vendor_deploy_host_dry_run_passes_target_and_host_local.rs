//! The horizon pipeline (`nix/deploy-dry-run-horizon.nix` and the shared
//! `_deploy-pipeline` in `justfile`) maps `--dry-run` to deploy-rs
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
//! driver names the box once (`target=root@surmount-1`), takes host-local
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
const DEPLOY_BIN: &str = "\"$deploy_bin/bin/deploy\"";

fn driver_text() -> &'static str {
    include_str!("../../../nix/deploy-dry-run-horizon.nix")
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

fn deploy_rs_lines(text: &str) -> Vec<&str> {
    non_comment_lines(text)
        .into_iter()
        .filter(|line| line.contains(DEPLOY_BIN))
        .collect()
}

fn assert_deploy_rs_lines(lines: &[&str], source: &str) {
    assert_eq!(
        lines.len(),
        2,
        "{source} must keep exactly two deploy-rs invocations (dry-activate and switch); unique remaining {UNIQUE_REMAINING}"
    );
    let dry: Vec<&&str> = lines.iter().filter(|l| l.contains("$extra_rs")).collect();
    let live: Vec<&&str> = lines.iter().filter(|l| !l.contains("$extra_rs")).collect();
    assert!(
        dry.len() == 1 && live.len() == 1,
        "{source}: exactly one deploy-rs line carries the dry-run flag ($extra_rs) and one does not; unique remaining {UNIQUE_REMAINING}"
    );
    for line in lines {
        assert!(
            !line.contains(NESTED_DEPLOY_DRY_RUN),
            "{source} must not exec nested {NESTED_DEPLOY_DRY_RUN} ({UNIQUE_REMAINING}): {line}"
        );
        assert!(
            line.contains("#mail-vps"),
            "{source} deploy-rs must be handed the staged mail-vps node ({UNIQUE_REMAINING}): {line}"
        );
        assert!(
            !line.contains("--target") && !line.contains("--host-local"),
            "{source} deploy-rs must not take --target/--host-local (those flags are just deploy-host); unique remaining {UNIQUE_REMAINING}: {line}"
        );
    }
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
        flake.contains("./nix/deploy-dry-run-horizon.nix"),
        "flake apps.deploy-dry-run must still import the horizon driver; unique remaining was {UNIQUE_REMAINING}"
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

    // Horizon facts: one named target, host-local from $HOME, synced onto
    // the box copy. No hardcoded home directory.
    for (source, text) in [("horizon driver", driver), ("justfile pipeline", just)] {
        let body = non_comment_lines(text).join("\n");
        assert!(
            body.contains(&format!("target={VENDOR_TARGET}"))
                && body.contains(&format!("host_local_dst={VENDOR_HOST_LOCAL}"))
                && body.contains(HORIZON_HOST_LOCAL),
            "{source}: --target {VENDOR_TARGET}, host-local source ~/{HORIZON_HOST_LOCAL} and destination {VENDOR_HOST_LOCAL} must stay: {text}"
        );
        assert!(
            !body.contains("/home/hunter"),
            "{source} must not hardcode /home/hunter"
        );
        assert_deploy_rs_lines(&deploy_rs_lines(text), source);
        assert!(
            body.contains("extra_rs=--dry-activate"),
            "{source} must map --dry-run onto deploy-rs --dry-activate; unique remaining {UNIQUE_REMAINING}"
        );
        assert!(
            !body.contains("require-sigs") && !body.contains("pkgs.openssh"),
            "{source} must not set require-sigs false or wrap pkgs.openssh"
        );
        assert!(
            !body.contains(&format!("{FORBIDDEN_PATH_FLAKE}\""))
                && !body.contains(&format!("{FORBIDDEN_PATH_FLAKE}#")),
            "{source}: forbidden vendor checkout flake ref {FORBIDDEN_PATH_FLAKE}"
        );
    }
}
