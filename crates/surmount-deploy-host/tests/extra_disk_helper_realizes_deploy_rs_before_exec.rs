//! Extra-disk inner `nix --store` `run .#deploy-rs-switch` realizes
//! deploy-rs through `nix/deploy-app.nix` (`surmountDeployRsBin` /
//! `deployBin`). That is Nix, not a grok-scratch bash helper and not
//! `script/extra-disk-deploy.sh`.
//!
//! Unique remaining this dest-contract would have caught (quoted extra-disk
//! recapture START=`2026-12-08T18:37:02Z` END=`2026-12-08T18:37:07Z`
//! EXIT=127):
//!
//! ```text
//! /nix/store/39dnzzf0h8qlx4r13lb0ar6whwrhq66c-deploy-rs-mail-vps: line 15: /nix/store/rw1h4xb25fwdlsx112fl9722v8iq5yfn-deploy-rs-1.0.0/bin/deploy: No such file or directory
//! ```
//!
//! Extra-disk inner dry-run stays extra-disk `--store`
//! `run .#deploy-rs-switch -- --dry-run`. Do not nest `run .#deploy-dry-run`.
//! Do not use flake ref `path:/mnt/hdd/projects/server`. Do not set
//! `require-sigs` false. Do not wrap `pkgs.openssh`. Agents still must
//! not run real `just deploy`.

const UNIQUE_REMAINING: &str = concat!(
    "/nix/store/39dnzzf0h8qlx4r13lb0ar6whwrhq66c-deploy-rs-mail-vps: line 15: ",
    "/nix/store/rw1h4xb25fwdlsx112fl9722v8iq5yfn-deploy-rs-1.0.0/bin/deploy: ",
    "No such file or directory"
);

const EXTRA_DISK_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";
const RUN_SWITCH: &str = "run .#deploy-rs-switch";
const GROK_SCRATCH: &str = ".grok-scratch";
const SCRATCH_HELPER: &str = "extra-disk-deploy-dry-run-systemd.sh";
const IN_TREE_HELPER: &str = "script/extra-disk-deploy.sh";

fn just_text() -> &'static str {
    include_str!("../../../justfile")
}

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

#[test]
fn extra_disk_helper_realizes_deploy_rs_before_exec() {
    assert_eq!(
        UNIQUE_REMAINING,
        concat!(
            "/nix/store/39dnzzf0h8qlx4r13lb0ar6whwrhq66c-deploy-rs-mail-vps: line 15: ",
            "/nix/store/rw1h4xb25fwdlsx112fl9722v8iq5yfn-deploy-rs-1.0.0/bin/deploy: ",
            "No such file or directory"
        )
    );

    let just = just_text();
    let app = app_text();
    let deploy = recipe_body(just, "deploy");
    let dry = recipe_body(just, "deploy-dry-run");
    let deploy_cmd = command_text(&deploy);
    let dry_cmd = command_text(&dry);

    assert!(
        !just.contains(GROK_SCRATCH) && !just.contains(SCRATCH_HELPER),
        "GREEN is impossible while justfile contains grok-scratch helper; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !just.contains(IN_TREE_HELPER),
        "GREEN is impossible while justfile contains `{IN_TREE_HELPER}`; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !in_tree_naive_helper().is_file(),
        "naive `{IN_TREE_HELPER}` must not be the product helper; unique remaining {UNIQUE_REMAINING}"
    );

    assert!(
        deploy_cmd.contains(&format!("--store {EXTRA_DISK_STORE}"))
            && deploy_cmd.contains(RUN_SWITCH),
        "just deploy inner must be extra-disk `--store {EXTRA_DISK_STORE}` `{RUN_SWITCH}`; unique remaining {UNIQUE_REMAINING}: {deploy}"
    );
    assert!(
        dry_cmd.contains(&format!("--store {EXTRA_DISK_STORE}"))
            && dry_cmd.contains(RUN_SWITCH)
            && dry_cmd.contains("--dry-run"),
        "just deploy-dry-run inner must be extra-disk `--store` `{RUN_SWITCH} -- --dry-run`; unique remaining {UNIQUE_REMAINING}: {dry}"
    );
    assert!(
        deploy_cmd.contains("max-jobs 32")
            && dry_cmd.contains("max-jobs 32")
            && deploy_cmd.contains("nice -n 19")
            && deploy_cmd.contains("ionice -c 3"),
        "extra-disk inner stays 32 jobs, nice 19, idle ionice; unique remaining {UNIQUE_REMAINING}"
    );

    for body in [&deploy_cmd, &dry_cmd] {
        assert!(
            !body.contains("run .#deploy-dry-run"),
            "must not nest .#deploy-dry-run; unique remaining {UNIQUE_REMAINING}: {body}"
        );
        assert!(
            !body.contains(&format!("{FORBIDDEN_PATH_FLAKE}\""))
                && !body.contains(&format!("{FORBIDDEN_PATH_FLAKE}#")),
            "forbidden extra-disk checkout flake ref; unique remaining {UNIQUE_REMAINING}: {body}"
        );
        assert!(
            !body.contains("require-sigs"),
            "do not set require-sigs false; unique remaining {UNIQUE_REMAINING}: {body}"
        );
        assert!(
            !body.contains("pkgs.openssh"),
            "do not wrap pkgs.openssh; unique remaining {UNIQUE_REMAINING}: {body}"
        );
    }

    assert!(
        app.contains("deploy-rs.packages.")
            && app.contains("surmountDeployRsBin")
            && app.contains("/bin/deploy")
            && app.contains("exec "),
        "nix/deploy-app.nix must realize deploy-rs as surmountDeployRsBin and exec /bin/deploy; unique remaining {UNIQUE_REMAINING}"
    );
    let app_cmd = command_text(app);
    assert!(
        !app_cmd.contains("require-sigs"),
        "deploy-app.nix command lines must not set require-sigs false; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app_cmd.contains("openssh.override") && !app_cmd.contains("overrideAttrs"),
        "do not overrideAttrs wrap pkgs.openssh; extra-disk childNixPath may include pkgs.openssh so ssh exists under extra-disk --store bind; unique remaining {UNIQUE_REMAINING}"
    );
}
