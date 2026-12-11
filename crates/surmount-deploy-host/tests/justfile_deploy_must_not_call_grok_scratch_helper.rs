//! Horizon `just deploy` and `just deploy-dry-run` share `_deploy-pipeline`.
//! Inner is the 4-step pipeline, not leftover vendor `run .#deploy-rs-switch`.
//! They must not call `.grok-scratch` and must not call a naive
//! `script/vendor-deploy.sh`.
//!
//! Unique remaining this dest-contract would have caught (quoted Operator
//! 2026-12-09 after dest-contracts named both grok-scratch and
//! IN_TREE_HELPER):
//!
//! ```text
//! ssh ... root@surmount-1 -- /mnt/hdd/projects/server/.grok-scratch/vendor-deploy-dry-run-systemd.sh --dry-run "$@"
//! ```
//!
//! GREEN is impossible while justfile command lines contain that grok-scratch
//! helper. GREEN is impossible while justfile still `nix run .#deploy` as
//! that app. GREEN is impossible while `script/vendor-deploy.sh` is the
//! product helper. just deploy inner is not leftover wrap realize of
//! deploy-rs. Do not set `require-sigs` false. Do not wrap `pkgs.openssh`.
//! Do not use flake ref `path:/mnt/hdd/projects/server`. Agents still must
//! not run real `just deploy`.

const UNIQUE_REMAINING: &str = concat!(
    "ssh ... root@surmount-1 -- ",
    "/mnt/hdd/projects/server/.grok-scratch/vendor-deploy-dry-run-systemd.sh --dry-run \"$@\""
);

const VENDOR_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const PIPELINE_HEADER: &str = "_deploy-pipeline extra_deploy_flag *args:";
const ACTIVATABLE: &str = "deploy.nodes.mail-vps.profiles.system.path";
const REHEARSAL: &str = "deploy-copy-rehearsal";
const SSH_NG_SIGN_STORE: &str =
    "ssh-ng://root@surmount-1?remote-store=/mnt/hdd/projects/server/vendor/nix-store";
const RUN_SWITCH: &str = "run .#deploy-rs-switch";
const GROK_SCRATCH: &str = ".grok-scratch";
const SCRATCH_HELPER: &str = "vendor-deploy-dry-run-systemd.sh";
const IN_TREE_HELPER: &str = "script/vendor-deploy.sh";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";
const NEEDLE_DEPLOY: &str = "nix run .#deploy";
const NEEDLE_DRY: &str = "nix run .#deploy-dry-run";

fn just_text() -> &'static str {
    include_str!("../../../justfile")
}

fn command_text(body: &str) -> String {
    body.lines()
        .map(str::trim_start)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

fn recipe_header_body(just: &str, header: &str) -> String {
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
    assert!(seen, "recipe `{header}` missing");
    body.join("\n")
}

fn recipe_body(just: &str, name: &str) -> String {
    recipe_header_body(just, &format!("{name} *args:"))
}

fn four_step_order_ok(cmd: &str) -> bool {
    let needles = [
        ACTIVATABLE,
        REHEARSAL,
        "store sign",
        "--to daemon",
        "--remote-build",
    ];
    let mut last = 0usize;
    for n in needles {
        match cmd[last..].find(n) {
            Some(rel) => last += rel + n.len(),
            None => return false,
        }
    }
    true
}

fn pipeline_is_four_step(cmd: &str) -> bool {
    cmd.contains(ACTIVATABLE)
        && cmd.contains(&format!("--store {VENDOR_STORE}"))
        && cmd.contains(REHEARSAL)
        && cmd.contains("store sign")
        && cmd.contains(SSH_NG_SIGN_STORE)
        && cmd.contains("SURMOUNT_BUILDER_SECRET_KEY_FILE")
        && cmd.contains("--to daemon")
        && cmd.contains("--skip-checks")
        && cmd.contains("--remote-build")
        && cmd.contains("IdentityFile")
        && cmd.contains("NIX_SSHOPTS")
        && !cmd.contains(RUN_SWITCH)
        && !cmd.contains(GROK_SCRATCH)
        && !cmd.contains(SCRATCH_HELPER)
        && !cmd.contains(IN_TREE_HELPER)
        && !cmd.contains("require-sigs")
        && !cmd.contains(FORBIDDEN_PATH_FLAKE)
        && !cmd.contains("ForwardAgent")
        && !cmd.contains("/root/keys")
        && four_step_order_ok(cmd)
}

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'-' || c == b'_'
}

fn token_bounded_hits(hay: &str, needle: &str) -> usize {
    let bytes = hay.as_bytes();
    let n = needle.as_bytes();
    let mut i = 0;
    let mut hits = 0;
    while i + n.len() <= bytes.len() {
        if &bytes[i..i + n.len()] == n {
            let next = bytes.get(i + n.len()).copied();
            let is_other_app = next.is_some_and(is_ident);
            if !is_other_app {
                hits += 1;
            }
            i += n.len();
            continue;
        }
        i += 1;
    }
    hits
}

fn laptop_nix_run_deploy_hits(hay: &str) -> usize {
    token_bounded_hits(hay, NEEDLE_DEPLOY) + token_bounded_hits(hay, NEEDLE_DRY)
}

#[test]
fn justfile_deploy_must_not_call_grok_scratch_helper() {
    let just = just_text();
    let deploy = recipe_body(just, "deploy");
    let dry = recipe_body(just, "deploy-dry-run");
    let pipeline = recipe_header_body(just, PIPELINE_HEADER);
    let pipeline_cmd = command_text(&pipeline);

    assert_eq!(
        UNIQUE_REMAINING,
        concat!(
            "ssh ... root@surmount-1 -- ",
            "/mnt/hdd/projects/server/.grok-scratch/vendor-deploy-dry-run-systemd.sh --dry-run \"$@\""
        )
    );

    assert!(
        command_text(UNIQUE_REMAINING).contains(GROK_SCRATCH)
            && command_text(UNIQUE_REMAINING).contains(SCRATCH_HELPER),
        "detector sample: grok-scratch helper on unique remaining"
    );
    assert_eq!(
        laptop_nix_run_deploy_hits("    nix run .#deploy -- \"$@\""),
        1,
        "detector sample: laptop nix run .#deploy"
    );

    assert!(
        !just.contains(GROK_SCRATCH),
        "justfile must not call grok-scratch; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !just.contains(SCRATCH_HELPER),
        "justfile must not call vendor-deploy-dry-run-systemd.sh; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !just.contains(IN_TREE_HELPER),
        "justfile must not call script/vendor-deploy.sh; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !std::path::Path::new("script/vendor-deploy.sh").exists(),
        "naive script/vendor-deploy.sh must not be the product helper"
    );
    assert_eq!(
        laptop_nix_run_deploy_hits(just),
        0,
        "justfile must not nix-run deploy on the laptop; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        command_text(&deploy).contains("_deploy-pipeline"),
        "just deploy must call _deploy-pipeline"
    );
    assert!(
        !command_text(&deploy).contains("--dry-run"),
        "just deploy must not pass --dry-run into _deploy-pipeline"
    );
    assert!(
        command_text(&dry).contains("_deploy-pipeline"),
        "just deploy-dry-run must call _deploy-pipeline"
    );
    assert!(
        command_text(&dry).contains("--dry-run"),
        "just deploy-dry-run must pass --dry-run into _deploy-pipeline"
    );
    assert!(
        pipeline_is_four_step(&pipeline_cmd),
        "just deploy inner must be the 4-step pipeline and must not call grok-scratch; unique remaining {UNIQUE_REMAINING}"
    );
}
