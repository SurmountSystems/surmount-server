//! Vendor `run .#deploy-rs-switch -- --dry-run` dropped `ssh` on copy
//! to hostname surmount-1, and must not default-copy the profile onto live
//! NVMe `/nix/store`.
//!
//! Unique remaining this dest-contract would have caught (quoted vendor
//! recapture START=`2026-12-09T04:24:14Z` END=`2026-12-09T04:51:43Z`
//! EXIT=1, no builder-failed drv root; copy failed after 18 drvs built):
//!
//! ```text
//! error: Could not find executable 'ssh'
//! error: failed to start SSH connection to 'surmount-1'
//! Failed to push profile system to node mail-vps: Copy exited with status 1
//! ```
//!
//! PATH already prepended `/run/current-system/sw/bin`. Live ssh for
//! non-dry is `/run/current-system/sw/bin/ssh`, not `pkgs.openssh` in
//! wrap command text. Wrap PATH still needs `pkgs.coreutils`. Do not
//! put `pkgs.openssh` on the wrap PATH. Do not nsenter pid 1.
//!
//! serokell deploy-rs `34e1c589` `push_profile` copies with
//! `nix copy --to ssh://root@surmount-1`. Child nix always runs that
//! real copy, and `ssh-ng://` the same way. Child ssh execs frozen
//! live ssh (`SURMOUNT_FROZEN_SSH`). Do not skip copy on
//! `SURMOUNT_DEPLOY_RS_DRY_ACTIVATE`. Do not stub ssh with eval of the
//! remote command. Sign is on horizon, not `/root/keys`. Do not set
//! `require-sigs` false. Do not use flake ref
//! `path:/mnt/hdd/projects/server`. Agents still must not run real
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
const LIVE_NVME_STORE: &str = "/nix/store";
const SSH_COPY: &str = "ssh://";
const SSH_NG_COPY: &str = "ssh-ng://";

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

fn horizon_text() -> &'static str {
    include_str!("../src/deploy_pipeline.rs")
}

fn deploy_host_wrap_text() -> &'static str {
    include_str!("../../../nix/packages/surmount-deploy-host.nix")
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

fn child_nix_wrapper(app: &str) -> &str {
    let start = app
        .find("childNix = pkgs.writeShellScriptBin \"nix\"")
        .unwrap_or_else(|| {
            panic!("deploy-app.nix must wrap vendor child nix; unique remaining {UNIQUE_REMAINING}")
        });
    let after = &app[start..];
    let end = after.find("childNixInstantiate").unwrap_or(after.len());
    &after[..end]
}

fn child_ssh_wrapper(app: &str) -> &str {
    let start = app
        .find("childSsh = pkgs.writeShellScriptBin \"ssh\"")
        .unwrap_or_else(|| {
            panic!("deploy-app.nix must wrap vendor child ssh; unique remaining {UNIQUE_REMAINING}")
        });
    let after = &app[start..];
    let end = after.find("childNixPath").unwrap_or(after.len());
    &after[..end]
}

fn deploy_host_wrap_make_bin_path(wrap: &str) -> &str {
    let marker = "wrapProgram $out/bin/surmount-deploy-host \\";
    let start = wrap.find(marker).expect("surmount-deploy-host wrapProgram");
    let after = &wrap[start..];
    let smoke = after.find("wrapProgram $out/bin/surmount-deploy-host-post-switch-smoke");
    let deploy_wrap = match smoke {
        Some(i) => &after[..i],
        None => after,
    };
    let list_start = deploy_wrap
        .find("lib.makeBinPath [")
        .expect("deploy-host makeBinPath");
    let rest = &deploy_wrap[list_start..];
    let list_end = rest.find(']').expect("deploy-host makeBinPath close");
    &rest[..=list_end]
}

#[test]
fn vendor_wrap_dropped_ssh_copy_to_surmount_1_must_not_default_copy_onto_nvme() {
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
    let horizon = horizon_text();
    let deploy_host = deploy_host_wrap_text();
    let dry = recipe_body(just, "deploy-dry-run");
    let deploy = recipe_body(just, "deploy");
    let dry_cmd = command_text(&dry);
    let deploy_cmd = command_text(&deploy);
    let app_cmd = command_text(app);
    let child_nix = command_text(child_nix_wrapper(app));
    let child_ssh = command_text(child_ssh_wrapper(app));
    let horizon_cmd = command_text(horizon);
    let host_path = deploy_host_wrap_make_bin_path(deploy_host);

    let just_cmd = format!("{}\n{}", command_text(just), pipeline_text());
    assert!(
        dry_cmd.trim() == r#"nix run --builders '' .#deploy-dry-run -- "$@""#
            && pipeline_text().contains("args.push(\"--dry-activate\".to_string())"),
        "just deploy-dry-run must be one `nix run --builders ''` line onto the shared Rust run_pipeline (deploy-rs --dry-activate); unique remaining {UNIQUE_REMAINING}; also {UNIQUE_SSH_CONN}; also {UNIQUE_COPY}: {dry}"
    );
    assert!(
        deploy_cmd.trim() == r#"nix run --builders '' .#deploy -- "$@""#,
        "just deploy must be one `nix run --builders ''` line onto the shared Rust run_pipeline; unique remaining {UNIQUE_REMAINING}: {deploy}"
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
        !just_cmd.contains(&format!("--store {LIVE_NVME_STORE} "))
            && !just_cmd.contains(&format!("--to {LIVE_NVME_STORE} ")),
        "shared pipeline must never address the live `{LIVE_NVME_STORE}` as a --store or --to target; live import is `copy --to daemon` only; unique remaining {UNIQUE_REMAINING}"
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
        !dry_cmd.contains("run .#deploy-dry-run") && !deploy_cmd.contains("run .#deploy-dry-run"),
        "must not nest .#deploy-dry-run; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains("require-sigs")
            && !dry_cmd.contains("require-sigs")
            && !horizon_cmd.contains("require-sigs"),
        "do not set require-sigs false; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains(FORBIDDEN_PATH_FLAKE)
            && !dry_cmd.contains(&format!("{FORBIDDEN_PATH_FLAKE}\""))
            && !dry_cmd.contains(&format!("{FORBIDDEN_PATH_FLAKE}#")),
        "forbidden vendor checkout flake ref; unique remaining {UNIQUE_REMAINING}"
    );

    assert!(
        app_cmd.contains("childNixPath")
            && app_cmd.contains("/run/current-system/sw/bin")
            && app_cmd.contains("/run/current-system/sw/bin/ssh"),
        "vendor wrap must keep childNixPath, preserve /run/current-system/sw/bin, and use live ssh /run/current-system/sw/bin/ssh for non-dry; unique remaining {UNIQUE_REMAINING}; also {UNIQUE_SSH_CONN}; also {UNIQUE_COPY}"
    );
    assert!(
        app_cmd.contains("pkgs.coreutils"),
        "wrap PATH still needs pkgs.coreutils so wrap bash can mkdir / stat; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains("pkgs.openssh"),
        "do not put pkgs.openssh on wrap command text; live ssh is /run/current-system/sw/bin/ssh; unique remaining {UNIQUE_REMAINING}; also {UNIQUE_SSH_CONN}; also {UNIQUE_COPY}"
    );
    assert!(
        !horizon.contains("pkgs.openssh"),
        "do not put pkgs.openssh on the horizon laptop wrap PATH: unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        host_path.contains("pkgs.coreutils") && !host_path.contains("pkgs.openssh"),
        "surmount-deploy-host wrap PATH must keep pkgs.coreutils and must not add pkgs.openssh: {host_path}"
    );
    assert!(
        !deploy_host.contains("pkgs.openssh"),
        "horizon surmount-deploy-host wrap must not add pkgs.openssh"
    );
    assert!(
        !app_cmd.contains("openssh.override") && !app_cmd.contains("overrideAttrs"),
        "do not overrideAttrs wrap pkgs.openssh; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains("nsenter"),
        "frozen live ssh must not nsenter pid 1; unique remaining {UNIQUE_COPY}"
    );

    assert!(
        !child_nix.contains("SURMOUNT_DEPLOY_RS_DRY_ACTIVATE")
            && !app_cmd.contains("SURMOUNT_DEPLOY_RS_DRY_ACTIVATE"),
        "deploy-app.nix must not skip copy --to ssh:// on SURMOUNT_DEPLOY_RS_DRY_ACTIVATE; unique remaining {UNIQUE_COPY}: {child_nix}"
    );
    assert!(
        child_nix.contains("copy")
            && child_nix.contains(SSH_COPY)
            && child_nix.contains(SSH_NG_COPY),
        "child nix must still run real nix copy --to {SSH_COPY} and {SSH_NG_COPY}; unique remaining {UNIQUE_REMAINING}; also {UNIQUE_SSH_CONN}; also {UNIQUE_COPY}: {child_nix}"
    );
    assert!(
        app_cmd.contains("--checksigs"),
        "deploy-app.nix must keep --checksigs; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        child_ssh.contains("SURMOUNT_FROZEN_SSH") && child_ssh.contains("exec"),
        "child ssh must exec real frozen ssh; unique remaining {UNIQUE_REMAINING}: {child_ssh}"
    );
    assert!(
        !child_ssh.contains("eval \"$1\"") && !child_ssh.contains("destination_seen"),
        "deploy-app.nix must not stub dry-run ssh with eval of the remote command; unique remaining {UNIQUE_REMAINING}: {child_ssh}"
    );
}
