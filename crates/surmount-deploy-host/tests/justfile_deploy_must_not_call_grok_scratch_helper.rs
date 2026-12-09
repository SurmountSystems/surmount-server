//! Horizon `just deploy` and `just deploy-dry-run` are thin SSH to the
//! extra-disk checkout. The inner command is extra-disk `--store`
//! `run .#deploy-rs-switch`. They must not call `.grok-scratch` and must
//! not call a naive `script/extra-disk-deploy.sh`.
//!
//! Unique remaining this dest-contract would have caught (quoted Operator
//! 2026-12-09 after dest-contracts named both grok-scratch and
//! IN_TREE_HELPER):
//!
//! ```text
//! ssh ... root@surmount-1 -- /mnt/hdd/projects/server/.grok-scratch/extra-disk-deploy-dry-run-systemd.sh --dry-run "$@"
//! ```
//!
//! GREEN is impossible while justfile command lines contain that grok-scratch
//! helper. GREEN is impossible while justfile still `nix run .#deploy` as
//! that app. GREEN is impossible while `script/extra-disk-deploy.sh` is the
//! product helper. Realize of deploy-rs belongs in `nix/deploy-app.nix`.
//! Do not set `require-sigs` false. Do not wrap `pkgs.openssh`. Do not use
//! flake ref `path:/mnt/hdd/projects/server`. Agents still must not run
//! real `just deploy`.

const UNIQUE_REMAINING: &str = concat!(
    "ssh ... root@surmount-1 -- ",
    "/mnt/hdd/projects/server/.grok-scratch/extra-disk-deploy-dry-run-systemd.sh --dry-run \"$@\""
);

const EXTRA_DISK_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const CHECKOUT: &str = "/mnt/hdd/projects/server";
const RUN_SWITCH: &str = "run .#deploy-rs-switch";
const GROK_SCRATCH: &str = ".grok-scratch";
const SCRATCH_HELPER: &str = "extra-disk-deploy-dry-run-systemd.sh";
const IN_TREE_HELPER: &str = "script/extra-disk-deploy.sh";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";

fn just_text() -> &'static str {
    include_str!("../../../justfile")
}

fn non_comment_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| !line.trim().starts_with('#'))
        .collect()
}

fn command_text(text: &str) -> String {
    non_comment_lines(text).join("\n")
}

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

fn in_tree_naive_helper() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../script/extra-disk-deploy.sh")
}

fn body_is_thin_ssh_extra_disk_switch(body: &str) -> bool {
    let cmd = command_text(body);
    cmd.contains("ssh")
        && cmd.contains("IdentityFile")
        && cmd.contains("id_ed25519")
        && cmd.contains("BatchMode=yes")
        && cmd.contains("IdentitiesOnly=yes")
        && cmd.contains(CHECKOUT)
        && cmd.contains(&format!("--store {EXTRA_DISK_STORE}"))
        && cmd.contains(RUN_SWITCH)
        && cmd.contains("max-jobs 32")
        && cmd.contains("cores 32")
        && cmd.contains("nice -n 19")
        && cmd.contains("ionice -c 3")
        && !cmd.contains(GROK_SCRATCH)
        && !cmd.contains(SCRATCH_HELPER)
        && !cmd.contains(IN_TREE_HELPER)
        && !cmd.contains("nix run .#deploy")
        && !cmd.contains("run .#deploy-dry-run")
        && !cmd.contains(FORBIDDEN_PATH_FLAKE)
        && !cmd.contains("require-sigs")
        && !cmd.contains("pkgs.openssh")
}

#[test]
fn justfile_deploy_must_not_call_grok_scratch_helper() {
    let just = just_text();
    let deploy = recipe_body(just, "deploy");
    let dry = recipe_body(just, "deploy-dry-run");
    let just_cmd = command_text(just);
    let deploy_cmd = command_text(&deploy);
    let dry_cmd = command_text(&dry);

    assert_eq!(
        UNIQUE_REMAINING,
        concat!(
            "ssh ... root@surmount-1 -- ",
            "/mnt/hdd/projects/server/.grok-scratch/extra-disk-deploy-dry-run-systemd.sh --dry-run \"$@\""
        )
    );

    assert!(
        just_cmd.contains(GROK_SCRATCH)
            || deploy_cmd.contains(GROK_SCRATCH)
            || {
                let sample = "    ssh root@surmount-1 -- /mnt/hdd/projects/server/.grok-scratch/extra-disk-deploy-dry-run-systemd.sh --dry-run \"$@\"\n";
                command_text(sample).contains(GROK_SCRATCH)
            },
        "detector must see grok-scratch on a command line; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !laptop_nix_run_deploy_hits("    nix run .#deploy -- \"$@\"\n").is_empty(),
        "detector must fail closed on laptop nix run .#deploy; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        laptop_nix_run_deploy_hits("    nix run .#deploy-rs-switch -- --dry-run\n").is_empty(),
        "detector must not treat deploy-rs-switch as laptop deploy"
    );

    assert!(
        !just.contains(GROK_SCRATCH) && !just_cmd.contains(GROK_SCRATCH),
        "GREEN is impossible while justfile contains `{GROK_SCRATCH}`; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !just.contains(SCRATCH_HELPER) && !just_cmd.contains(SCRATCH_HELPER),
        "GREEN is impossible while justfile contains `{SCRATCH_HELPER}`; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !just.contains(IN_TREE_HELPER) && !just_cmd.contains(IN_TREE_HELPER),
        "GREEN is impossible while justfile contains `{IN_TREE_HELPER}`; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        laptop_nix_run_deploy_hits(just).is_empty(),
        "GREEN is impossible while justfile contains laptop nix run .#deploy; unique remaining {UNIQUE_REMAINING}: {:?}",
        laptop_nix_run_deploy_hits(just)
    );

    assert!(
        body_is_thin_ssh_extra_disk_switch(&deploy),
        "just deploy must be thin SSH to extra-disk `--store {EXTRA_DISK_STORE}` `{RUN_SWITCH}`; unique remaining {UNIQUE_REMAINING}: {deploy}"
    );
    assert!(
        body_is_thin_ssh_extra_disk_switch(&dry),
        "just deploy-dry-run must be thin SSH to extra-disk `--store {EXTRA_DISK_STORE}` `{RUN_SWITCH}`; unique remaining {UNIQUE_REMAINING}: {dry}"
    );
    assert!(
        dry_cmd.contains("--dry-run"),
        "just deploy-dry-run inner must pass --dry-run; unique remaining {UNIQUE_REMAINING}: {dry}"
    );
    assert!(
        !deploy_cmd.contains("--dry-run"),
        "just deploy inner must not pass --dry-run (real activate); unique remaining {UNIQUE_REMAINING}: {deploy}"
    );

    let naive = in_tree_naive_helper();
    assert!(
        !naive.is_file(),
        "GREEN is impossible while naive `{IN_TREE_HELPER}` is the product helper; dest-contracts must not require that file; unique remaining {UNIQUE_REMAINING}: {}",
        naive.display()
    );
}
