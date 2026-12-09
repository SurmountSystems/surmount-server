//! Extra-disk `run .#deploy-rs-switch -- --dry-run` must find `ssh` after
//! the profile builds.
//!
//! Unique remaining this dest-contract would have caught (quoted extra-disk
//! recapture START=`2026-12-09T04:24:14Z` END=`2026-12-09T04:51:43Z` EXIT=1):
//!
//! ```text
//! error: Could not find executable 'ssh'
//! error: failed to start SSH connection to 'surmount-1'
//! Failed to push profile system to node mail-vps: Copy exited with status 1
//! ```
//!
//! PATH already prepended `/run/current-system/sw/bin`. That is the live
//! host ssh, not `pkgs.openssh` in wrap. Live ssh is openssh-10.5p1
//! `43zp0r02`. Extra-disk store does not contain that path
//! (`SAMPLE=2026-12-09T04:51:55Z` `EXTRA_HAS_LIVE_SSH=no`). Extra-disk
//! `--store` bind makes live ssh dangle. Wrap PATH must not add
//! `pkgs.openssh`. Wrap PATH has `pkgs.coreutils`. Dry-run sets
//! `SURMOUNT_DEPLOY_RS_DRY_ACTIVATE` so child nix no-ops `nix copy --to
//! ssh://` onto NVMe. Do not overrideAttrs wrap. Do not set `require-sigs`
//! false. Do not use flake ref `path:/mnt/hdd/projects/server`. Agents
//! still must not run real `just deploy`.

const UNIQUE_REMAINING: &str = "Could not find executable 'ssh'";
const UNIQUE_SSH_CONN: &str = "failed to start SSH connection to 'surmount-1'";
const UNIQUE_COPY: &str = concat!(
    "Failed to push profile system to node mail-vps: ",
    "Copy exited with status 1"
);

const EXTRA_DISK_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";
const RUN_SWITCH: &str = "run .#deploy-rs-switch";

fn just_text() -> &'static str {
    include_str!("../../../justfile")
}

fn app_text() -> &'static str {
    include_str!("../../../nix/deploy-app.nix")
}

fn non_comment_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| !line.trim().starts_with('#'))
        .collect()
}

fn command_text(text: &str) -> String {
    non_comment_lines(text).join("\n")
}

fn recipe_body(just: &str, name: &str) -> String {
    let header = format!("{name} *args:");
    let mut seen = false;
    let mut body = Vec::new();
    for line in just.lines() {
        if !seen {
            if line == header {
                seen = true;
            }
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') || line.is_empty() {
            body.push(line);
            continue;
        }
        break;
    }
    assert!(
        seen,
        "{name} recipe `{header}` missing; unique remaining {UNIQUE_REMAINING}"
    );
    body.join("\n")
}

#[test]
fn extra_disk_deploy_rs_switch_must_find_ssh() {
    assert_eq!(UNIQUE_REMAINING, "Could not find executable 'ssh'");
    assert_eq!(
        UNIQUE_SSH_CONN,
        "failed to start SSH connection to 'surmount-1'"
    );
    assert_eq!(
        UNIQUE_COPY,
        concat!(
            "Failed to push profile system to node mail-vps: ",
            "Copy exited with status 1"
        )
    );

    let just = just_text();
    let app = app_text();
    let dry = recipe_body(just, "deploy-dry-run");
    let dry_cmd = command_text(&dry);
    let app_cmd = command_text(app);

    assert!(
        dry_cmd.contains(&format!("--store {EXTRA_DISK_STORE}"))
            && dry_cmd.contains(RUN_SWITCH)
            && dry_cmd.contains("--dry-run"),
        "just deploy-dry-run inner must be extra-disk `--store` `{RUN_SWITCH} -- --dry-run`; unique remaining {UNIQUE_REMAINING}; also {UNIQUE_SSH_CONN}; also {UNIQUE_COPY}: {dry}"
    );
    assert!(
        app_cmd.contains("childNixPath"),
        "deploy-app.nix must keep childNixPath on PATH; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        app_cmd.contains("/run/current-system/sw/bin"),
        "deploy-app.nix wrap PATH must include /run/current-system/sw/bin so live host ssh is found; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        app_cmd.contains("pkgs.coreutils"),
        "deploy-app.nix extra-disk wrap PATH must include pkgs.coreutils; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains("pkgs.openssh"),
        "do not put pkgs.openssh on extra-disk wrap PATH; live ssh is /run/current-system/sw/bin; unique remaining {UNIQUE_REMAINING}; also {UNIQUE_SSH_CONN}; also {UNIQUE_COPY}"
    );
    assert!(
        app_cmd.contains("SURMOUNT_DEPLOY_RS_DRY_ACTIVATE"),
        "deploy-app.nix must set SURMOUNT_DEPLOY_RS_DRY_ACTIVATE=1 on extra-disk dry-activate so child nix can skip ssh copy onto NVMe; unique remaining {UNIQUE_COPY}"
    );
    assert!(
        app.contains("writeShellScriptBin \"ssh\""),
        "dry-activate local-exec ssh stub must be writeShellScriptBin ssh, not pkgs.openssh; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains("nsenter"),
        "dry-activate local-exec must not nsenter pid 1 mount namespace (live NVMe /nix/store); unique remaining {UNIQUE_COPY}"
    );
    assert!(
        !app_cmd.contains("require-sigs"),
        "do not set require-sigs false; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains(FORBIDDEN_PATH_FLAKE),
        "forbidden extra-disk checkout flake ref; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains("openssh.override") && !app_cmd.contains("overrideAttrs"),
        "do not overrideAttrs wrap pkgs.openssh; unique remaining {UNIQUE_REMAINING}"
    );
}
