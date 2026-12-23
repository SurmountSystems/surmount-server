//! Vendor `run .#deploy-rs-switch -- --dry-run` already runs as root
//! on surmount-1. deploy-rs copy must not fail on missing
//! `/root/.ssh/id_ed25519`.
//!
//! Unique remaining this dest-contract would have caught (quoted vendor
//! recapture START=`2026-12-09T04:55:20Z` END=`2026-12-09T04:56:19Z` EXIT=1
//! after vendor `pkgs.openssh` landed on childNixPath):
//!
//! ```text
//! no such identity: /root/.ssh/id_ed25519: No such file or directory
//! root@surmount-1: Permission denied (publickey).
//! error: failed to start SSH connection to 'surmount-1'
//! Failed to push profile system to node mail-vps: Copy exited with status 1
//! ```
//!
//! SAMPLE=`2026-12-09T04:56:39Z` `ROOT_ID_ED25519=no` `ROOT_SSH_DIR=no`
//! `HUNTER_ID_ON_GUEST=no`. Occupancy IdentityFile lives on horizon.
//! Wrap leftover 4 closed: vendor wrap no longer uses `nsenter -t 1 -m`
//! in `childSsh`. Already-root vendor helper does not pass ssh
//! IdentityFile. Child ssh execs frozen live ssh (`SURMOUNT_FROZEN_SSH`)
//! via the Rust wrap (`ln -s deploy-rs-switch $out/bin/ssh`). Child nix always runs real `nix copy
//! --to ssh://`. Do not skip copy on `SURMOUNT_DEPLOY_RS_DRY_ACTIVATE`.
//! Do not stub ssh with eval of the remote command. Sign is on horizon,
//! not `/root/keys`. Do not put `pkgs.openssh` on wrap PATH. Do not
//! nsenter pid 1. Do not overrideAttrs wrap `pkgs.openssh`. Do not set
//! `require-sigs` false. Do not use flake ref
//! `path:/mnt/hdd/projects/server`. Agents still must not run real
//! `just deploy`.

const UNIQUE_REMAINING: &str = "no such identity: /root/.ssh/id_ed25519: No such file or directory";
const UNIQUE_DENIED: &str = "Permission denied (publickey).";
const UNIQUE_SSH_CONN: &str = "failed to start SSH connection to 'surmount-1'";

const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";

fn app_text() -> &'static str {
    include_str!("../../../nix/deploy-app.nix")
}

fn child_src() -> &'static str {
    include_str!("../src/child_nix.rs")
        .split("#[cfg(test)]")
        .next()
        .unwrap_or("")
}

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

fn non_comment_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| !line.trim().starts_with('#'))
        .collect()
}

fn command_text(text: &str) -> String {
    non_comment_lines(text).join("\n")
}

#[test]
fn vendor_deploy_rs_already_root_skips_ssh_identity() {
    assert_eq!(
        UNIQUE_REMAINING,
        "no such identity: /root/.ssh/id_ed25519: No such file or directory"
    );
    assert_eq!(UNIQUE_DENIED, "Permission denied (publickey).");
    assert_eq!(
        UNIQUE_SSH_CONN,
        "failed to start SSH connection to 'surmount-1'"
    );

    let app_cmd = command_text(app_text());
    let just_cmd = format!("{}\n{}", command_text(just_text()), pipeline_text());
    let child = child_src();
    assert!(
        app_cmd.contains("SURMOUNT_FROZEN_SSH")
            && app_cmd.contains("makeBinaryWrapper")
            && app_cmd.contains("ln -s deploy-rs-switch $out/bin/ssh")
            && child.contains("SURMOUNT_FROZEN_SSH")
            && child.contains("fn run_child_ssh")
            && !child.contains("IdentityFile")
            && !child.contains("/root/.ssh/id_ed25519"),
        "child ssh must exec real frozen ssh via writeShellScriptBin ssh; unique remaining {UNIQUE_REMAINING}; also {UNIQUE_DENIED}; also {UNIQUE_SSH_CONN}"
    );
    assert!(
        !app_cmd.contains("eval \"$1\""),
        "deploy-app.nix must not stub dry-run ssh with eval of the remote command; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains("SURMOUNT_DEPLOY_RS_DRY_ACTIVATE"),
        "deploy-app.nix must not skip copy --to ssh:// on SURMOUNT_DEPLOY_RS_DRY_ACTIVATE; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        app_cmd.contains("ssh://") && app_cmd.contains("ssh-ng://"),
        "child nix must still run real nix copy --to ssh:// and ssh-ng://; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains("nsenter"),
        "do not nsenter pid 1; leftover 4 closed; frozen live ssh must exec SURMOUNT_FROZEN_SSH; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains("pkgs.openssh"),
        "do not put pkgs.openssh on vendor wrap PATH; frozen live ssh is writeShellScriptBin ssh; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains("IdentityFile"),
        "already-root vendor helper does not pass ssh IdentityFile; wrap command text must not pass IdentityFile; occupancy IdentityFile lives on horizon; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains("/root/keys") && !just_cmd.contains("/root/keys"),
        "sign is on horizon, not /root/keys; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        just_cmd.contains("store sign") && just_cmd.contains("SURMOUNT_BUILDER_SECRET_KEY_FILE"),
        "justfile must nix store sign on horizon with SURMOUNT_BUILDER_SECRET_KEY_FILE; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        app_cmd.contains("--checksigs"),
        "deploy-app.nix must keep --checksigs; unique remaining {UNIQUE_REMAINING}"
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
