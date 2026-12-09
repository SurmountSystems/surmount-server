//! Extra-disk `run .#deploy-rs-switch -- --dry-run` must not fail
//! `Could not find executable 'ssh'` and must not `nix copy` the
//! profile onto live NVMe `/nix/store`.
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
//! (`SAMPLE=2026-12-09T04:55:33Z` `EXTRA_HAS_LIVE_SSH=no`). Extra-disk
//! `--store` bind makes live ssh dangle. Wrapping `pkgs.openssh` is
//! forbidden (linux-pam / systemd / util-linux recursion). Wrap PATH
//! still has `pkgs.coreutils`. Dry-run destination is extra-disk store
//! dry-activate: child nix no-ops `nix copy --to ssh://` /
//! `ssh-ng://` when `SURMOUNT_DEPLOY_RS_DRY_ACTIVATE=1`. A local-exec
//! `ssh` stub is not OpenSSH. Do not set `require-sigs` false. Do not
//! use flake ref `path:/mnt/hdd/projects/server`. Agents still must
//! not run real `just deploy`.

const UNIQUE_REMAINING: &str = "Could not find executable 'ssh'";
const UNIQUE_SSH_CONN: &str = "failed to start SSH connection to 'surmount-1'";
const UNIQUE_COPY: &str = concat!(
    "Failed to push profile system to node mail-vps: ",
    "Copy exited with status 1"
);

const EXTRA_DISK_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";
const RUN_SWITCH: &str = "run .#deploy-rs-switch";
const LIVE_SSH_PATH: &str = "/run/current-system/sw/bin";
const DRY_ACTIVATE_ENV: &str = "SURMOUNT_DEPLOY_RS_DRY_ACTIVATE";

fn just_text() -> &'static str {
    include_str!("../../../justfile")
}

fn app_text() -> &'static str {
    include_str!("../../../nix/deploy-app.nix")
}

fn reveals_text() -> &'static str {
    include_str!("../../../tests/dry-run-reveals-deploy.nix")
}

fn extra_disk_ssh_nix_text() -> &'static str {
    include_str!("../../../tests/extra-disk-deploy-rs-must-find-ssh.nix")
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
fn extra_disk_deploy_rs_dry_run_must_not_nix_copy_nvme() {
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
    let reveals = reveals_text();
    let extra_ssh_nix = extra_disk_ssh_nix_text();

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
        app_cmd.contains(LIVE_SSH_PATH),
        "deploy-app.nix wrap PATH must include `{LIVE_SSH_PATH}` so live host ssh is found; that is the live ssh, not pkgs.openssh; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        app_cmd.contains("pkgs.coreutils"),
        "deploy-app.nix extra-disk wrap PATH must include pkgs.coreutils; unique remaining {UNIQUE_REMAINING}: {app_cmd}"
    );
    assert!(
        !app_cmd.contains("pkgs.openssh"),
        "do not put pkgs.openssh on extra-disk wrap PATH; live ssh is `{LIVE_SSH_PATH}`; unique remaining {UNIQUE_REMAINING}: {app_cmd}"
    );
    assert!(
        !app.contains("services.openssh.extraConfig"),
        "do not put pkgs.openssh into NixOS extraConfig eval (linux-pam / systemd / util-linux recursion); unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        app_cmd.contains(DRY_ACTIVATE_ENV),
        "deploy-app.nix must set {DRY_ACTIVATE_ENV}=1 on extra-disk dry-activate so child nix can skip ssh copy onto NVMe; unique remaining {UNIQUE_REMAINING}; also {UNIQUE_COPY}"
    );
    assert!(
        app_cmd.contains("ssh://") && app_cmd.contains("ssh-ng://"),
        "deploy-app.nix child nix must recognize nix copy --to ssh:// and ssh-ng:// during dry-activate; unique remaining {UNIQUE_COPY}: {app_cmd}"
    );
    assert!(
        app_cmd.contains(&format!("{DRY_ACTIVATE_ENV}:-"))
            || app_cmd.contains(&format!("{DRY_ACTIVATE_ENV}:-}}")),
        "child nix must read {DRY_ACTIVATE_ENV} when deciding to skip copy; unique remaining {UNIQUE_COPY}"
    );
    assert!(
        app.contains("writeShellScriptBin \"ssh\""),
        "dry-activate local-exec ssh stub must be writeShellScriptBin ssh, not pkgs.openssh; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains("nsenter"),
        "dry-activate local-exec must not nsenter pid 1 mount namespace (that is live NVMe /nix/store); unique remaining {UNIQUE_COPY}"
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
    assert!(
        reveals.contains("extra-disk-deploy-rs-must-find-ssh.nix")
            && (reveals.contains("Could not find executable 'ssh'")
                || extra_ssh_nix.contains("Could not find executable 'ssh'")),
        "tests/dry-run-reveals-deploy.nix must keep the extra-disk ssh dest-contract; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        extra_ssh_nix.contains("pkgs.openssh")
            && extra_ssh_nix.contains("throw")
            && extra_ssh_nix.contains("!(hasInfix \"pkgs.openssh\""),
        "tests/extra-disk-deploy-rs-must-find-ssh.nix must fail closed if wrap command text contains pkgs.openssh; unique remaining {UNIQUE_REMAINING}: {extra_ssh_nix}"
    );
    assert!(
        extra_ssh_nix.contains(DRY_ACTIVATE_ENV) && extra_ssh_nix.contains("ssh-ng://"),
        "tests/extra-disk-deploy-rs-must-find-ssh.nix must fail closed unless dry-activate skips nix copy --to ssh:// onto NVMe; unique remaining {UNIQUE_COPY}"
    );
    assert!(
        reveals.contains("hasInfix") && !reveals.contains("readFile ../flake.nix"),
        "tests/dry-run-reveals-deploy.nix must use bounded hasInfix and must not character-walk flake.nix"
    );
}
