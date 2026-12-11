//! Horizon `just deploy` and `just deploy-dry-run` share `_deploy-pipeline`.
//! Inner is the 4-step pipeline, not leftover vendor `run .#deploy-rs-switch`.
//! Dummy `just-deploy` argv must not appear on command lines.
//!
//! Unique remaining this dest-contract would have caught (quoted Operator
//! 2026-12-09 after OpenSSH joined remote argv with spaces):
//!
//! ```text
//! error: unexpected argument 'just-deploy' found
//! ```
//!
//! GREEN is impossible while justfile command lines pass dummy `just-deploy`
//! or `just-deploy-dry-run`. Keep the historical `run .#deploy-rs-switch --`
//! dummy-after-switch detector as fail-closed samples for that class. just
//! deploy inner must not be leftover vendor switch. Do not set `require-sigs`
//! false. Agents still must not run real `just deploy`.

const UNIQUE_REMAINING: &str = "error: unexpected argument 'just-deploy' found";

const VENDOR_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const PIPELINE_HEADER: &str = "_deploy-pipeline extra_deploy_flag *args:";
const ACTIVATABLE: &str = "deploy.nodes.mail-vps.profiles.system.path";
const REHEARSAL: &str = "deploy-copy-rehearsal";
const SSH_NG_SIGN_STORE: &str =
    "ssh-ng://root@surmount-1?remote-store=/mnt/hdd/projects/server/vendor/nix-store";
const RUN_SWITCH: &str = "run .#deploy-rs-switch";
const SWITCH_DASH_DASH: &str = "run .#deploy-rs-switch --";
const GROK_SCRATCH: &str = ".grok-scratch";
const SCRATCH_HELPER: &str = "vendor-deploy-dry-run-systemd.sh";
const IN_TREE_HELPER: &str = "script/vendor-deploy.sh";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";
const DUMMY_DEPLOY: &str = "just-deploy";
const DUMMY_DRY: &str = "just-deploy-dry-run";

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

fn is_dummy_token(tok: &str) -> bool {
    tok == DUMMY_DEPLOY || tok == DUMMY_DRY
}

fn dummy_tokens_in(text: &str) -> Vec<String> {
    let mut hits = Vec::new();
    for line in command_text(text).lines() {
        for tok in line.split_whitespace() {
            if is_dummy_token(tok) {
                hits.push(tok.to_string());
            }
        }
    }
    hits
}

fn dummy_tokens_after_switch_dash_dash(cmd: &str) -> Vec<String> {
    let mut hits = Vec::new();
    let mut rest = cmd;
    while let Some(idx) = rest.find(SWITCH_DASH_DASH) {
        let after = &rest[idx + SWITCH_DASH_DASH.len()..];
        let line_end = after.find('\n').unwrap_or(after.len());
        let tail = after[..line_end].trim();
        for tok in tail.split_whitespace() {
            if is_dummy_token(tok) {
                hits.push(tok.to_string());
            }
        }
        rest = &after[line_end..];
    }
    hits
}

#[test]
fn justfile_deploy_must_not_pass_dummy_just_deploy_argv() {
    let just = just_text();
    let deploy = recipe_body(just, "deploy");
    let dry = recipe_body(just, "deploy-dry-run");
    let pipeline = recipe_header_body(just, PIPELINE_HEADER);
    let pipeline_cmd = command_text(&pipeline);

    assert_eq!(
        UNIQUE_REMAINING,
        "error: unexpected argument 'just-deploy' found"
    );

    let dummy_after_switch = concat!(
        "ssh ... --store ",
        VENDOR_STORE,
        " run .#deploy-rs-switch -- just-deploy"
    );
    assert_eq!(
        dummy_tokens_after_switch_dash_dash(dummy_after_switch),
        vec![DUMMY_DEPLOY.to_string()],
        "detector sample: dummy just-deploy after leftover switch --"
    );
    let dummy_dry_after_switch = concat!(
        "ssh ... --store ",
        VENDOR_STORE,
        " run .#deploy-rs-switch -- just-deploy-dry-run"
    );
    assert_eq!(
        dummy_tokens_after_switch_dash_dash(dummy_dry_after_switch),
        vec![DUMMY_DRY.to_string()],
        "detector sample: dummy just-deploy-dry-run after leftover switch --"
    );
    assert!(
        dummy_tokens_in(&format!("{DUMMY_DEPLOY} {DUMMY_DRY}")).len() == 2,
        "detector sample: dummy tokens on command lines"
    );

    assert!(
        dummy_tokens_in(just).is_empty(),
        "justfile command lines must not pass dummy just-deploy argv; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        dummy_tokens_after_switch_dash_dash(&pipeline_cmd).is_empty(),
        "pipeline must not pass dummy just-deploy after leftover switch --; unique remaining {UNIQUE_REMAINING}"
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
        "just deploy inner must be the 4-step pipeline; unique remaining {UNIQUE_REMAINING}"
    );
}
