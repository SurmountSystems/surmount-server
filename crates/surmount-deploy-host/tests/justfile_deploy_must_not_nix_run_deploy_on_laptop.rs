//! Horizon `just deploy` and `just deploy-dry-run` must be thin SSH to
//! extra-disk `--store` `run .#deploy-rs-switch`. They must not be a
//! laptop Nix client that runs `nix run .#deploy` or
//! `nix run .#deploy-dry-run`. GREEN is impossible while justfile
//! command lines contain `.grok-scratch` or `script/extra-disk-deploy.sh`.
//!
//! Unique remaining this dest-contract would have caught (quoted Operator
//! `just deploy` paste 2026-12-08 after a green extra-disk dry-run of a
//! different client):
//!
//! ```text
//! nix run .#deploy -- "$@"
//! copying 249 paths from 'https://cache.nixos.org'
//! cannot add path '/nix/store/4w7i8bjhf4kmfbf54ll9ch42gzyjw962-cargo-1.100.1' because it lacks a signature by a trusted key
//! ```
//!
//! That class fetched from the binary cache onto horizon `/nix/store`,
//! built `deploy-rs-1.0.0.drv` and `deploy-rs-mail-vps.drv` on the laptop,
//! then copied bootstrap `.drv` paths to live ssh-ng nixbuilder on
//! surmount-1. Extra-disk dry-run of a different client is not evidence
//! that `just deploy` is safe. `just deploy` and `just deploy-dry-run`
//! are the same extra-disk client. The difference is `--dry-activate`
//! versus real activate. Agents still must not run real `just deploy`.
//! Do not set `require-sigs` false. Do not wrap `pkgs.openssh`. Do not
//! use flake ref `path:/mnt/hdd/projects/server`.

const UNIQUE_REMAINING: &str = concat!(
    "cannot add path '/nix/store/4w7i8bjhf4kmfbf54ll9ch42gzyjw962-cargo-1.100.1' ",
    "because it lacks a signature by a trusted key"
);

const LAPTOP_DEPLOY: &str = "nix run .#deploy -- \"$@\"";
const LAPTOP_DEPLOY_DRY: &str = "nix run .#deploy-dry-run -- \"$@\"";
const EXTRA_DISK_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const RUN_SWITCH: &str = "run .#deploy-rs-switch";
const GROK_SCRATCH: &str = ".grok-scratch";
const SCRATCH_HELPER: &str = "extra-disk-deploy-dry-run-systemd.sh";
const IN_TREE_HELPER: &str = "script/extra-disk-deploy.sh";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";

fn just_text() -> &'static str {
    include_str!("../../../justfile")
}

fn in_tree_naive_helper() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../script/extra-disk-deploy.sh")
}

/// Recipe and helper dest-contracts scan command lines, not comments.
fn non_comment_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| !line.trim().starts_with('#'))
        .collect()
}

fn command_text(text: &str) -> String {
    non_comment_lines(text).join("\n")
}

/// Token-bounded laptop `nix run .#deploy` hits. `nix run .#deploy-host`,
/// `nix run .#deploy-dry-run`, and `nix run .#deploy-rs-switch` are not hits.
/// GREEN is impossible while justfile contains `nix run .#deploy` as that
/// app name, including comments. Command-line scan is the recipe body check.
fn laptop_nix_run_deploy_hits(text: &str) -> Vec<String> {
    const NEEDLE: &str = "nix run .#deploy";
    let mut hits = Vec::new();
    let mut search_from = 0;
    while let Some(rel) = text[search_from..].find(NEEDLE) {
        let abs = search_from + rel;
        let after = abs + NEEDLE.len();
        let next = text.as_bytes().get(after).copied();
        let is_other_app = next
            .map(|b| b.is_ascii_alphanumeric() || b == b'-')
            .unwrap_or(false);
        if !is_other_app {
            let line_start = text[..abs].rfind('\n').map(|n| n + 1).unwrap_or(0);
            let line_end = text[after..]
                .find('\n')
                .map(|n| after + n)
                .unwrap_or(text.len());
            hits.push(text[line_start..line_end].to_string());
        }
        search_from = after;
    }
    hits
}

fn command_line_laptop_nix_run_deploy_hits(text: &str) -> Vec<String> {
    laptop_nix_run_deploy_hits(&command_text(text))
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

fn body_is_thin_ssh_to_extra_disk_switch(body: &str) -> bool {
    let cmd = command_text(body);
    cmd.contains("ssh")
        && cmd.contains("IdentityFile")
        && cmd.contains("id_ed25519")
        && cmd.contains("BatchMode=yes")
        && cmd.contains("IdentitiesOnly=yes")
        && cmd.contains(&format!("--store {EXTRA_DISK_STORE}"))
        && cmd.contains(RUN_SWITCH)
        && cmd.contains("max-jobs 32")
        && cmd.contains("cores 32")
        && cmd.contains("nice -n 19")
        && cmd.contains("ionice -c 3")
        && !cmd.contains(GROK_SCRATCH)
        && !cmd.contains(SCRATCH_HELPER)
        && !cmd.contains(IN_TREE_HELPER)
}

#[test]
fn justfile_deploy_must_not_nix_run_deploy_on_laptop() {
    let just = just_text();
    let deploy = recipe_body(just, "deploy");
    let dry = recipe_body(just, "deploy-dry-run");

    assert_eq!(
        UNIQUE_REMAINING,
        concat!(
            "cannot add path '/nix/store/4w7i8bjhf4kmfbf54ll9ch42gzyjw962-cargo-1.100.1' ",
            "because it lacks a signature by a trusted key"
        )
    );

    assert!(
        !laptop_nix_run_deploy_hits("    nix run .#deploy -- \"$@\"\n").is_empty(),
        "detector must fail closed on laptop nix run .#deploy; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !command_line_laptop_nix_run_deploy_hits("    nix run .#deploy -- \"$@\"\n").is_empty(),
        "command-line detector must fail closed on laptop nix run .#deploy; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        laptop_nix_run_deploy_hits("    nix run .#deploy-host -- \"$@\"\n").is_empty(),
        "detector must not treat deploy-host as laptop deploy"
    );
    assert!(
        laptop_nix_run_deploy_hits("    nix run .#deploy-dry-run -- \"$@\"\n").is_empty(),
        "detector must not treat deploy-dry-run as laptop deploy"
    );
    assert!(
        laptop_nix_run_deploy_hits("    nix run .#deploy-rs-switch -- --dry-run\n").is_empty(),
        "detector must not treat deploy-rs-switch as laptop deploy"
    );
    assert!(
        command_line_laptop_nix_run_deploy_hits("# nix run .#deploy -- \"$@\"\n").is_empty(),
        "command-line detector skips comments; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !laptop_nix_run_deploy_hits("# nix run .#deploy -- \"$@\"\n").is_empty(),
        "GREEN is impossible while justfile contains nix run .#deploy including comments; unique remaining {UNIQUE_REMAINING}"
    );

    let hits = laptop_nix_run_deploy_hits(just);
    let cmd_hits = command_line_laptop_nix_run_deploy_hits(just);
    assert!(
        hits.is_empty(),
        "justfile contains laptop nix run .#deploy; GREEN is impossible while that string is present; unique remaining {UNIQUE_REMAINING}: {hits:?}"
    );
    assert!(
        cmd_hits.is_empty(),
        "justfile command lines contain laptop nix run .#deploy; unique remaining {UNIQUE_REMAINING}: {cmd_hits:?}"
    );
    let deploy_cmd = command_text(&deploy);
    assert!(
        !deploy.contains("nix run .#deploy") && !deploy_cmd.contains("nix run .#deploy"),
        "just deploy recipe must not contain laptop nix run .#deploy; unique remaining {UNIQUE_REMAINING}: {deploy}"
    );
    assert!(
        !just.contains(LAPTOP_DEPLOY),
        "justfile must not contain laptop client `{LAPTOP_DEPLOY}`; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !just.contains(GROK_SCRATCH)
            && !deploy.contains(GROK_SCRATCH)
            && !dry.contains(GROK_SCRATCH),
        "GREEN is impossible while justfile contains `{GROK_SCRATCH}`; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !just.contains(SCRATCH_HELPER) && !just.contains(IN_TREE_HELPER),
        "GREEN is impossible while justfile contains `{SCRATCH_HELPER}` or `{IN_TREE_HELPER}`; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        body_is_thin_ssh_to_extra_disk_switch(&deploy),
        "just deploy must be thin SSH to extra-disk `--store {EXTRA_DISK_STORE}` `{RUN_SWITCH}`; unique remaining {UNIQUE_REMAINING}: {deploy}"
    );
    assert!(
        !deploy.contains("require-sigs"),
        "do not set require-sigs false: {deploy}"
    );
    assert!(
        !deploy.contains(FORBIDDEN_PATH_FLAKE),
        "forbidden extra-disk checkout flake ref {FORBIDDEN_PATH_FLAKE}: {deploy}"
    );

    let dry_cmd = command_text(&dry);
    assert!(
        !dry.contains("nix run .#deploy-dry-run") && !dry_cmd.contains("nix run .#deploy-dry-run"),
        "just deploy-dry-run recipe must not contain a laptop nix run .#deploy-dry-run that realizes deploy-rs on horizon; unique remaining {UNIQUE_REMAINING}: {dry}"
    );
    assert!(
        !just.contains(LAPTOP_DEPLOY_DRY),
        "justfile must not contain laptop client `{LAPTOP_DEPLOY_DRY}`; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        body_is_thin_ssh_to_extra_disk_switch(&dry),
        "just deploy-dry-run must be thin SSH to extra-disk `--store {EXTRA_DISK_STORE}` `{RUN_SWITCH}`; unique remaining {UNIQUE_REMAINING}: {dry}"
    );
    assert!(
        dry.contains("--dry-run"),
        "just deploy-dry-run extra-disk inner must pass --dry-run; unique remaining {UNIQUE_REMAINING}: {dry}"
    );
    assert!(
        !dry.contains("require-sigs"),
        "do not set require-sigs false: {dry}"
    );
    assert!(
        !dry.contains(FORBIDDEN_PATH_FLAKE),
        "forbidden extra-disk checkout flake ref {FORBIDDEN_PATH_FLAKE}: {dry}"
    );
    assert!(
        !in_tree_naive_helper().is_file(),
        "GREEN is impossible while naive `{IN_TREE_HELPER}` is the product helper; unique remaining {UNIQUE_REMAINING}"
    );
}
