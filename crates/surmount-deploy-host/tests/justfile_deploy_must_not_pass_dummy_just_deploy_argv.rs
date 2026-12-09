//! Horizon `just deploy` and `just deploy-dry-run` remote argv after
//! `nix ... run .#deploy-rs-switch --` must not include dummy bash `$0`
//! tokens `just-deploy` or `just-deploy-dry-run`. Extra args `*args` may
//! follow. Dry-run still has `--dry-run` immediately after that `--`.
//!
//! Unique remaining this dest-contract would have caught (quoted Operator
//! `just deploy` paste EXIT=2):
//!
//! ```text
//! error: unexpected argument 'just-deploy' found
//! Usage: deploy [OPTIONS] [TARGET] [-- <EXTRA_BUILD_ARGS>...]
//! error: recipe `deploy` failed on line 73 with exit code 2
//! ```
//!
//! Root login shell on surmount-1 is fish. OpenSSH runs `fish -c` on the
//! concatenated remote string, so a dummy `$0` after `bash -lc` SCRIPT
//! reached deploy-rs argv. Dry-run EXIT=0 hid that class because
//! `-- --dry-run` plus wrap `--skip-checks .#mail-vps --dry-activate`
//! dropped the dummy. Real `just deploy` execs
//! `deploy --skip-checks .#mail-vps "$@"` and clap rejects the extra
//! positional. One quoted remote script with no dummy `$0`. Forward
//! `*args` with `{{ quote(args) }}`. Do not set `require-sigs` false.
//! Do not wrap `pkgs.openssh`. Do not nsenter. Do not use flake ref
//! `path:/mnt/hdd/projects/server`. Agents still must not run real
//! `just deploy`.

const UNIQUE_REMAINING: &str = "unexpected argument 'just-deploy'";
const EXTRA_DISK_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const RUN_SWITCH: &str = "run .#deploy-rs-switch";
const SWITCH_DASH_DASH: &str = "run .#deploy-rs-switch --";
const DUMMY_DEPLOY: &str = "just-deploy";
const DUMMY_DRY: &str = "just-deploy-dry-run";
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

fn strip_token(tok: &str) -> &str {
    tok.trim_matches(|c: char| c == '\'' || c == '"' || c == '\\' || c == ',')
}

fn is_dummy_token(tok: &str) -> bool {
    let t = strip_token(tok);
    t == DUMMY_DEPLOY || t == DUMMY_DRY
}

fn dummy_tokens_after_switch_dash_dash(text: &str) -> Vec<String> {
    let mut hits = Vec::new();
    for line in non_comment_lines(text) {
        let Some(at) = line.find(SWITCH_DASH_DASH) else {
            continue;
        };
        let rest = line[at + SWITCH_DASH_DASH.len()..].trim_start();
        for tok in rest.split_whitespace() {
            if is_dummy_token(tok) {
                hits.push(tok.to_string());
            }
        }
    }
    hits
}

fn dry_run_immediately_after_switch_dash_dash(text: &str) -> bool {
    command_text(text).contains("run .#deploy-rs-switch -- --dry-run")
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
        && cmd.contains("bash -lc")
        && !cmd.contains("require-sigs")
        && !cmd.contains(FORBIDDEN_PATH_FLAKE)
        && !cmd.contains("pkgs.openssh")
        && !cmd.contains("nsenter")
}

#[test]
fn justfile_deploy_must_not_pass_dummy_just_deploy_argv() {
    let just = just_text();
    let deploy = recipe_body(just, "deploy");
    let dry = recipe_body(just, "deploy-dry-run");
    let just_cmd = command_text(just);
    let deploy_cmd = command_text(&deploy);
    let dry_cmd = command_text(&dry);

    assert_eq!(UNIQUE_REMAINING, "unexpected argument 'just-deploy'");

    let sample_dummy_deploy = concat!(
        "    ssh -o IdentityFile=/home/hunter/.ssh/id_ed25519 root@surmount-1 -- ",
        "bash -lc 'exec nix --store /mnt/hdd/projects/server/vendor/nix-store ",
        "run .#deploy-rs-switch -- \"$@\"' just-deploy \"$@\"\n"
    );
    let sample_dummy_dry = concat!(
        "    ssh root@surmount-1 -- bash -lc 'exec nix --store ",
        "/mnt/hdd/projects/server/vendor/nix-store run .#deploy-rs-switch -- ",
        "--dry-run \"$@\"' just-deploy-dry-run \"$@\"\n"
    );
    let sample_quoted_remote = concat!(
        "    ssh root@surmount-1 -- {{ quote(\"bash -lc \" + quote(if args == \"\" ",
        "{ \"export PATH=/run/current-system/sw/bin:$PATH; cd /mnt/hdd/projects/server ",
        "|| exit 1; exec ionice -c 3 nice -n 19 nix --store ",
        "/mnt/hdd/projects/server/vendor/nix-store run .#deploy-rs-switch --\" } else ",
        "{ \"export PATH=/run/current-system/sw/bin:$PATH; cd /mnt/hdd/projects/server ",
        "|| exit 1; exec ionice -c 3 nice -n 19 nix --store ",
        "/mnt/hdd/projects/server/vendor/nix-store run .#deploy-rs-switch -- \" + ",
        "quote(args) })) }}\n"
    );
    let sample_quoted_dry = concat!(
        "    ssh root@surmount-1 -- {{ quote(\"bash -lc \" + quote(if args == \"\" ",
        "{ \"nix --store /mnt/hdd/projects/server/vendor/nix-store ",
        "run .#deploy-rs-switch -- --dry-run\" } else ",
        "{ \"nix --store /mnt/hdd/projects/server/vendor/nix-store ",
        "run .#deploy-rs-switch -- --dry-run \" + quote(args) })) }}\n"
    );

    assert!(
        !dummy_tokens_after_switch_dash_dash(sample_dummy_deploy).is_empty(),
        "detector must fail closed on dummy just-deploy after run .#deploy-rs-switch --; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !dummy_tokens_after_switch_dash_dash(sample_dummy_dry).is_empty(),
        "detector must fail closed on dummy just-deploy-dry-run after run .#deploy-rs-switch --; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        dummy_tokens_after_switch_dash_dash(sample_quoted_remote).is_empty(),
        "detector must not treat extra args quote(args) as dummy just-deploy"
    );
    assert!(
        dummy_tokens_after_switch_dash_dash(sample_quoted_dry).is_empty()
            && dry_run_immediately_after_switch_dash_dash(sample_quoted_dry),
        "detector must allow --dry-run immediately after run .#deploy-rs-switch --"
    );

    let deploy_dummies = dummy_tokens_after_switch_dash_dash(&deploy_cmd);
    let dry_dummies = dummy_tokens_after_switch_dash_dash(&dry_cmd);
    let just_dummies = dummy_tokens_after_switch_dash_dash(&just_cmd);
    assert!(
        deploy_dummies.is_empty(),
        "just deploy remote argv after `{SWITCH_DASH_DASH}` must not include dummy `{DUMMY_DEPLOY}`; unique remaining {UNIQUE_REMAINING}: {deploy_dummies:?}: {deploy}"
    );
    assert!(
        dry_dummies.is_empty(),
        "just deploy-dry-run remote argv after `{SWITCH_DASH_DASH}` must not include dummy `{DUMMY_DRY}`; unique remaining {UNIQUE_REMAINING}: {dry_dummies:?}: {dry}"
    );
    assert!(
        just_dummies.is_empty(),
        "justfile command lines after `{SWITCH_DASH_DASH}` must not include dummy `{DUMMY_DEPLOY}` or `{DUMMY_DRY}`; unique remaining {UNIQUE_REMAINING}: {just_dummies:?}"
    );
    assert!(
        !deploy_cmd.contains(DUMMY_DEPLOY) && !deploy_cmd.contains(DUMMY_DRY),
        "just deploy recipe command lines must not contain dummy `{DUMMY_DEPLOY}` / `{DUMMY_DRY}`; unique remaining {UNIQUE_REMAINING}: {deploy}"
    );
    assert!(
        !dry_cmd.contains(DUMMY_DRY) && !dry_cmd.contains(DUMMY_DEPLOY),
        "just deploy-dry-run recipe command lines must not contain dummy `{DUMMY_DRY}` / `{DUMMY_DEPLOY}`; unique remaining {UNIQUE_REMAINING}: {dry}"
    );

    assert!(
        body_is_thin_ssh_to_extra_disk_switch(&deploy),
        "just deploy must be one quoted extra-disk SSH `bash -lc` of `--store {EXTRA_DISK_STORE}` `{RUN_SWITCH}` with no dummy $0; unique remaining {UNIQUE_REMAINING}: {deploy}"
    );
    assert!(
        body_is_thin_ssh_to_extra_disk_switch(&dry),
        "just deploy-dry-run must be one quoted extra-disk SSH `bash -lc` of `--store {EXTRA_DISK_STORE}` `{RUN_SWITCH}` with no dummy $0; unique remaining {UNIQUE_REMAINING}: {dry}"
    );
    assert!(
        dry_run_immediately_after_switch_dash_dash(&dry_cmd),
        "just deploy-dry-run must pass `--dry-run` immediately after `{SWITCH_DASH_DASH}`; unique remaining {UNIQUE_REMAINING}: {dry}"
    );
    assert!(
        !deploy_cmd.contains("--dry-run"),
        "just deploy inner must not pass --dry-run (real activate); unique remaining {UNIQUE_REMAINING}: {deploy}"
    );
    assert!(
        dry_cmd.contains("quote(args)") && deploy_cmd.contains("quote(args)"),
        "forward *args with just quote(args), not a dummy $0 token; unique remaining {UNIQUE_REMAINING}: deploy={deploy} dry={dry}"
    );
}
