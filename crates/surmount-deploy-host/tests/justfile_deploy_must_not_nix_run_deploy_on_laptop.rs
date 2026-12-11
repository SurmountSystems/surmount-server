//! Horizon `just deploy` and `just deploy-dry-run` share `_deploy-pipeline`.
//! Inner is the 4-step pipeline, not leftover vendor `run .#deploy-rs-switch`
//! and not a laptop `nix run .#deploy`.
//!
//! Unique remaining this dest-contract would have caught (quoted Operator
//! 2026-12-08 after a green vendor `surmount-deploy-host --dry-run`):
//!
//! ```text
//! cannot add path '/nix/store/4w7i8bjhf4kmfbf54ll9ch42gzyjw962-cargo-1.100.1' because it lacks a signature by a trusted key
//! Cannot build '/nix/store/ndh915n4qfqpj12fbk3a2s2lxqgisd9j-auditable-cargo-1.100.1.drv'. Reason: builder failed with exit code 1
//! ```
//!
//! GREEN is impossible while justfile command lines `nix run .#deploy` or
//! `nix run .#deploy-dry-run`. Token-bounded: `nix run .#default` is not a
//! hit. `nix run .#deploy-rs-switch` is leftover vendor tool, not just deploy
//! inner, and is not a laptop-deploy hit. just deploy inner must not be that
//! leftover switch. Do not set `require-sigs` false. Do not interpolate
//! unsigned vendor cargo. Agents still must not run real `just deploy`.

const UNIQUE_REMAINING: &str = concat!(
    "cannot add path '/nix/store/4w7i8bjhf4kmfbf54ll9ch42gzyjw962-cargo-1.100.1' ",
    "because it lacks a signature by a trusted key"
);
const UNIQUE_DRV: &str = concat!(
    "Cannot build '/nix/store/ndh915n4qfqpj12fbk3a2s2lxqgisd9j-auditable-cargo-1.100.1.drv'. ",
    "Reason: builder failed with exit code 1"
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
fn justfile_deploy_must_not_nix_run_deploy_on_laptop() {
    let just = just_text();
    let deploy = recipe_body(just, "deploy");
    let dry = recipe_body(just, "deploy-dry-run");
    let pipeline = recipe_header_body(just, PIPELINE_HEADER);
    let pipeline_cmd = command_text(&pipeline);

    assert_eq!(
        UNIQUE_REMAINING,
        concat!(
            "cannot add path '/nix/store/4w7i8bjhf4kmfbf54ll9ch42gzyjw962-cargo-1.100.1' ",
            "because it lacks a signature by a trusted key"
        )
    );
    assert_eq!(
        UNIQUE_DRV,
        concat!(
            "Cannot build '/nix/store/ndh915n4qfqpj12fbk3a2s2lxqgisd9j-auditable-cargo-1.100.1.drv'. ",
            "Reason: builder failed with exit code 1"
        )
    );

    assert_eq!(
        laptop_nix_run_deploy_hits("    nix run .#deploy -- \"$@\""),
        1,
        "detector sample: laptop nix run .#deploy"
    );
    assert_eq!(
        laptop_nix_run_deploy_hits("    nix run .#deploy-dry-run -- \"$@\""),
        1,
        "detector sample: laptop nix run .#deploy-dry-run"
    );
    assert_eq!(
        laptop_nix_run_deploy_hits("    nix run .#default -- \"$@\""),
        0,
        "detector sample: nix run .#default is not laptop deploy"
    );
    assert_eq!(
        laptop_nix_run_deploy_hits("    nix run .#deploy-rs-switch -- --dry-run"),
        0,
        "detector sample: leftover vendor .#deploy-rs-switch is not laptop deploy"
    );

    assert_eq!(
        laptop_nix_run_deploy_hits(just),
        0,
        "justfile must not nix-run deploy on the laptop; unique remaining {UNIQUE_REMAINING}; also {UNIQUE_DRV}"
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
        "just deploy inner must be the 4-step pipeline (vendor-store activatable profile, rehearsal, ssh-ng store sign, --to daemon then horizon deploy-rs --skip-checks --remote-build); unique remaining {UNIQUE_REMAINING}; also {UNIQUE_DRV}"
    );
}
