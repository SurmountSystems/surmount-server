//! Extra-disk `run .#deploy-rs-switch -- --dry-run` already runs as root
//! on surmount-1. deploy-rs copy must not fail on missing
//! `/root/.ssh/id_ed25519`.
//!
//! Unique remaining this dest-contract would have caught (quoted extra-disk
//! recapture START=`2026-12-09T04:55:20Z` END=`2026-12-09T04:56:19Z` EXIT=1
//! after extra-disk `pkgs.openssh` landed on childNixPath):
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
//! Wrap leftover 4 closed: extra-disk wrap no longer uses `nsenter -t 1 -m`
//! in `childSsh`. Already-root extra-disk helper skips ssh IdentityFile.
//! Dry-activate local-exec is `writeShellScriptBin "ssh"`. Non-dry wrap
//! execs frozen extra-disk store ssh (`SURMOUNT_FROZEN_SSH`). Do not put
//! `pkgs.openssh` on wrap PATH. Do not nsenter pid 1. Do not overrideAttrs
//! wrap `pkgs.openssh`. Do not set `require-sigs` false. Do not use flake
//! ref `path:/mnt/hdd/projects/server`. Agents still must not run real
//! `just deploy`.

const UNIQUE_REMAINING: &str = "no such identity: /root/.ssh/id_ed25519: No such file or directory";
const UNIQUE_DENIED: &str = "Permission denied (publickey).";
const UNIQUE_SSH_CONN: &str = "failed to start SSH connection to 'surmount-1'";

const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";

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

#[test]
fn extra_disk_deploy_rs_already_root_skips_ssh_identity() {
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
    assert!(
        app_cmd.contains("writeShellScriptBin \"ssh\""),
        "deploy-app.nix extra-disk childNixPath must PATH-first writeShellScriptBin ssh so already-root extra-disk inner execs the remote command locally; unique remaining {UNIQUE_REMAINING}; also {UNIQUE_DENIED}; also {UNIQUE_SSH_CONN}"
    );
    assert!(
        !app_cmd.contains("nsenter"),
        "do not nsenter pid 1; leftover 4 closed; already-root ssh stub must eval the remote command locally; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains("pkgs.openssh"),
        "do not put pkgs.openssh on extra-disk wrap PATH; already-root local-exec ssh stub is writeShellScriptBin ssh; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains("IdentityFile"),
        "already-root extra-disk helper skips ssh IdentityFile; wrap command text must not pass IdentityFile; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        app_cmd.contains("SURMOUNT_DEPLOY_RS_DRY_ACTIVATE")
            && app_cmd.contains("-o|-i|")
            && app_cmd.contains("eval \"$1\""),
        "dry-activate ssh stub must skip -o IdentityFile then eval the remote command locally; unique remaining {UNIQUE_REMAINING}"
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
