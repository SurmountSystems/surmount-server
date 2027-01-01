//! Vendor `run .#deploy-rs-switch -- --dry-run` must find `ssh` after
//! the profile builds.
//!
//! Unique remaining this dest-contract would have caught (quoted vendor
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
//! `43zp0r02`. Vendor store does not contain that path
//! (`SAMPLE=2026-12-09T04:51:55Z` `EXTRA_HAS_LIVE_SSH=no`). Vendor
//! `--store` bind makes live ssh dangle. Wrap PATH must not add
//! `pkgs.openssh`. Wrap PATH has `pkgs.coreutils`. Child nix always
//! runs real `nix copy --to ssh://` and `ssh-ng://`. Child ssh execs
//! frozen live ssh (`SURMOUNT_FROZEN_SSH`). Do not skip copy on
//! `SURMOUNT_DEPLOY_RS_DRY_ACTIVATE`. Do not stub ssh with eval of the
//! remote command. Sign is on horizon, not `/root/keys`. Do not
//! overrideAttrs wrap. Do not set `require-sigs` false. Do not use flake
//! ref `path:/mnt/hdd/projects/server`. Agents still must not run real
//! `just deploy`.

const UNIQUE_REMAINING: &str = "Could not find executable 'ssh'";
const UNIQUE_SSH_CONN: &str = "failed to start SSH connection to 'surmount-1'";
const UNIQUE_COPY: &str = concat!(
    "Failed to push profile system to node mail-vps: ",
    "Copy exited with status 1"
);

const VENDOR_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";
const RUN_SWITCH: &str = "run .#deploy-rs-switch";

fn just_text() -> &'static str {
    include_str!("../../../justfile")
}

/// Production half of deploy_pipeline.rs: the shared deploy path that
/// `just deploy` and `just deploy-dry-run` run via `nix run --builders ''`.
fn pipeline_text() -> &'static str {
    include_str!("../src/deploy_pipeline.rs")
        .split("#[cfg(test)]")
        .next()
        .unwrap_or("")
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
fn vendor_deploy_rs_switch_must_find_ssh() {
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
    let just_cmd = format!("{}\n{}", command_text(just), pipeline_text());
    let app_cmd = command_text(app);

    assert!(
        dry_cmd.trim() == r#"nix run --builders '' .#deploy-dry-run -- "$@""#
            && pipeline_text().contains("args.push(\"--dry-activate\".to_string())"),
        "just deploy-dry-run must be one `nix run --builders ''` line onto the shared Rust run_pipeline (deploy-rs --dry-activate); unique remaining {UNIQUE_REMAINING}; also {UNIQUE_SSH_CONN}; also {UNIQUE_COPY}: {dry}"
    );
    assert!(
        just_cmd.contains(&format!("--store {VENDOR_STORE}")),
        "shared pipeline must build in the vendor `--store`; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !just_cmd.contains(RUN_SWITCH),
        "shared pipeline must not call the retired vendor `{RUN_SWITCH}` activator; deploy-rs runs on horizon"
    );
    assert!(
        just_cmd.contains("\"{deploy_bin}/bin/deploy\"")
            && just_cmd.contains("\"--skip-checks\".to_string(),\n        \"--remote-build\""),
        "shared pipeline must run the realized deploy-rs on horizon with --skip-checks --remote-build"
    );
    assert!(
        just_cmd.contains("--to daemon") && !just_cmd.contains("--no-check-sigs"),
        "shared pipeline must import with copy --to daemon and never --no-check-sigs"
    );
    assert!(
        just_cmd.contains("store sign") && just_cmd.contains("SURMOUNT_BUILDER_SECRET_KEY_FILE"),
        "justfile must nix store sign on horizon with SURMOUNT_BUILDER_SECRET_KEY_FILE; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !just_cmd.contains("/root/keys") && !app_cmd.contains("/root/keys"),
        "sign is on horizon, not /root/keys; unique remaining {UNIQUE_REMAINING}"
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
        "deploy-app.nix vendor wrap PATH must include pkgs.coreutils; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains("pkgs.openssh"),
        "do not put pkgs.openssh on vendor wrap PATH; live ssh is /run/current-system/sw/bin; unique remaining {UNIQUE_REMAINING}; also {UNIQUE_SSH_CONN}; also {UNIQUE_COPY}"
    );
    assert!(
        !app_cmd.contains("SURMOUNT_DEPLOY_RS_DRY_ACTIVATE"),
        "deploy-app.nix must not skip copy --to ssh:// on SURMOUNT_DEPLOY_RS_DRY_ACTIVATE; unique remaining {UNIQUE_COPY}"
    );
    assert!(
        app_cmd.contains("ssh://") && app_cmd.contains("ssh-ng://"),
        "child nix must still run real nix copy --to ssh:// and ssh-ng://; unique remaining {UNIQUE_COPY}"
    );
    assert!(
        app_cmd.contains("SURMOUNT_FROZEN_SSH")
            && app_cmd.contains("makeBinaryWrapper")
            && app_cmd.contains("ln -s deploy-rs-switch $out/bin/ssh"),
        "child ssh must exec real frozen ssh via writeShellScriptBin ssh, not pkgs.openssh; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains("eval \"$1\""),
        "deploy-app.nix must not stub dry-run ssh with eval of the remote command; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        app_cmd.contains("--checksigs"),
        "deploy-app.nix must keep --checksigs; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains("nsenter"),
        "frozen live ssh must not nsenter pid 1 mount namespace; unique remaining {UNIQUE_COPY}"
    );
    assert!(
        !app_cmd.contains("require-sigs"),
        "do not set require-sigs false; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains(FORBIDDEN_PATH_FLAKE),
        "forbidden vendor checkout flake ref; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains("openssh.override") && !app_cmd.contains("overrideAttrs"),
        "do not overrideAttrs wrap pkgs.openssh; unique remaining {UNIQUE_REMAINING}"
    );
}
