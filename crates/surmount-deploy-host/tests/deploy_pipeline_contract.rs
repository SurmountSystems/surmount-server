//! Contract for `just deploy`, `just deploy-dry-run` and
//! `just deploy-copy-rehearsal` after the bash `_deploy-pipeline`,
//! `nix/deploy-dry-run-horizon.nix`, `nix/deploy-copy-rehearsal.{nix,sh}`
//! and `nix/deploy-preflight.sh` moved into
//! `crates/surmount-deploy-host/src/deploy_pipeline.rs`.
//!
//! Each test keeps the unique remaining error the deleted shell-text
//! contracts were written for, so the regression it guards stays named.

use std::path::Path;
use surmount_deploy_host::ToolError;
use surmount_deploy_host::deploy_pipeline::{Cmd, CmdOutput, Exec, require_clean_branch};

const JUSTFILE: &str = include_str!("../../../justfile");
const FLAKE: &str = include_str!("../../../flake.nix");
const APPS: &str = include_str!("../../../nix/just-recipe-apps.nix");
const PACKAGE: &str = include_str!("../../../nix/packages/surmount-deploy-host.nix");
const PIPELINE: &str = include_str!("../src/deploy_pipeline.rs");
const SURMOUNT2: &str = include_str!("../src/deploy_surmount_2.rs");
const BATCH_02: &str = include_str!("../src/recipe_batch_02.rs");

/// Unsigned vendor cargo pulled onto horizon by offloading the
/// surmount-deploy-host build to surmount-1 (ssh-ng) instead of building
/// it locally from signed inputs.
const UNIQUE_UNSIGNED_CARGO: &str = concat!(
    "cannot add path '/nix/store/4w7i8bjhf4kmfbf54ll9ch42gzyjw962-cargo-1.100.1' ",
    "because it lacks a signature by a trusted key"
);
/// Nested or overlapping vendor `--store` clients.
const UNIQUE_CHOWN: &str = concat!(
    "error: changing ownership of ",
    "\"/mnt/hdd/projects/server/vendor/nix-store/nix/store\": Invalid argument"
);
/// Exec of vendor ld-linux against the live glibc.
const UNIQUE_GLIBC_PRIVATE: &str = "undefined symbol: __pointer_chk_guard, version GLIBC_PRIVATE";
/// Empty argv from shell `printf '%q'` reaching deploy-host.
const UNIQUE_EMPTY_ARG: &str = "deploy-host: unknown argument:  (try --help)";
/// Nix antiquotation of shell `${...}` inside a writeTextFile driver.
const UNIQUE_ANTIQUOTE: &str = "walk=\"${PPID:-}\" is Nix antiquotation of PPID:-";
/// ssh without the operator identity.
const UNIQUE_PUBLICKEY: &str = "rsync/ssh publickey: argv to root@HOST must pass IdentityFile";
/// Agent scratch helper on the deploy path.
const UNIQUE_SCRATCH: &str =
    "/mnt/hdd/projects/server/.grok-scratch/vendor-deploy-dry-run-systemd.sh --dry-run \"$@\"";
/// Dummy argv0 passed through just.
const UNIQUE_DUMMY_ARGV: &str = "error: unexpected argument 'just-deploy' found";
/// Vendor build building whatever stale commit the vendor checkout had.
const UNIQUE_STALE_VENDOR: &str = "_deploy-pipeline only rsyncs host-local and builds whatever stale commit is in /mnt/hdd/projects/server";

fn code(text: &str) -> String {
    text.lines()
        .filter(|l| {
            let t = l.trim_start();
            !t.starts_with('#') && !t.starts_with("//")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Production half of deploy_pipeline.rs (before the unit tests).
fn pipeline() -> String {
    code(PIPELINE.split("#[cfg(test)]").next().unwrap_or(""))
}

fn fn_body(name: &str) -> String {
    let p = pipeline();
    let start = p
        .find(&format!("pub fn {name}("))
        .or_else(|| p.find(&format!("fn {name}(")))
        .unwrap_or_else(|| panic!("{name} missing from deploy_pipeline.rs"));
    let rest = &p[start..];
    let end = rest.find("\n}\n").map_or(rest.len(), |e| e + 3);
    rest[..end].to_string()
}

fn recipe_body(name: &str) -> Vec<String> {
    let header = format!("{name} *args:");
    let mut lines = JUSTFILE.lines().skip_while(|l| *l != header);
    assert!(lines.next().is_some(), "recipe `{header}` missing");
    lines
        .take_while(|l| l.starts_with(' ') || l.starts_with('\t'))
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

#[test]
fn just_deploy_recipes_are_one_nix_run_builders_empty_line() {
    for name in ["deploy", "deploy-dry-run", "deploy-copy-rehearsal"] {
        assert_eq!(
            recipe_body(name),
            [format!(r#"nix run --builders '' .#{name} -- "$@""#)],
            "just {name} must be one `nix run --builders ''` line; unique remaining {UNIQUE_UNSIGNED_CARGO}; also {UNIQUE_DUMMY_ARGV}"
        );
    }
    let just = code(JUSTFILE);
    assert!(
        !just.contains("_deploy-pipeline"),
        "justfile must not keep _deploy-pipeline; unique remaining {UNIQUE_STALE_VENDOR}"
    );
    assert!(
        !just.contains("#!/usr/bin/env bash"),
        "justfile must not carry a bash shebang recipe"
    );
    assert!(
        !just.contains(".grok-scratch"),
        "justfile must not call agent scratch; unique remaining {UNIQUE_SCRATCH}"
    );
    assert!(
        !just.contains("just-deploy"),
        "no dummy argv; unique remaining {UNIQUE_DUMMY_ARGV}"
    );
    assert!(
        !just.contains("/home/hunter"),
        "justfile must not hardcode /home/hunter"
    );
}

#[test]
fn obsolete_shell_drivers_are_gone_and_apps_point_at_surmount_deploy_host() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    for f in [
        "nix/deploy-dry-run-horizon.nix",
        "nix/deploy-copy-rehearsal.nix",
        "nix/deploy-copy-rehearsal.sh",
        "nix/deploy-preflight.sh",
    ] {
        let p = std::path::Path::new(root).join(f);
        assert!(
            !p.exists(),
            "{f} must be deleted; the pipeline lives in deploy_pipeline.rs"
        );
    }
    for f in [
        "deploy-dry-run-horizon.nix",
        "deploy-copy-rehearsal.nix",
        "deploy-copy-rehearsal.sh",
        "deploy-preflight.sh",
    ] {
        assert!(!code(FLAKE).contains(f), "flake.nix must not reference {f}");
        assert!(
            !code(PACKAGE).contains(f),
            "package src filter must not reference {f}"
        );
    }
    for name in ["deploy", "deploy-dry-run", "deploy-copy-rehearsal"] {
        assert!(
            APPS.contains(&format!("    \"{name}\"\n")),
            "apps.{name} must be a surmount-deploy-host recipe app"
        );
        assert!(
            !code(FLAKE).contains(&format!("          {name} = import")),
            "flake.nix must not override apps.{name}"
        );
        assert!(
            BATCH_02.contains(&format!("\"{name}\" =>")),
            "recipe_batch_02 must dispatch {name}"
        );
    }
    assert!(BATCH_02.contains("\"deploy\" => run_deploy(DeployMode::Deploy, args)"));
    assert!(BATCH_02.contains("\"deploy-dry-run\" => run_deploy(DeployMode::DryRun, args)"));
    assert!(BATCH_02.contains("deploy_pipeline::run_pipeline(&mut RealExec, &cfg, mode)"));
    assert!(BATCH_02.contains("deploy_pipeline::run_copy_rehearsal_cli"));
}

#[test]
fn deploy_and_dry_run_differ_only_in_dry_activate() {
    let args = fn_body("deploy_rs_args");
    assert!(args.contains("\"--skip-checks\""));
    assert!(args.contains("\"--remote-build\""));
    assert!(args.contains(
        "if mode == DeployMode::DryRun {\n        args.push(\"--dry-activate\".to_string());\n    }"
    ));
    let p = pipeline();
    assert_eq!(
        p.matches("--dry-activate").count(),
        1,
        "--dry-activate must appear exactly once (deploy_rs_args)"
    );
    assert_eq!(
        p.matches("mode ==").count(),
        1,
        "no other step may branch on DeployMode"
    );
    let run = fn_body("run_pipeline");
    assert!(
        !run.contains("DeployMode::DryRun") && !run.contains("DeployMode::Deploy"),
        "run_pipeline must not branch on mode"
    );
    for flag in [
        "--no-auto-rollback",
        "--magic-rollback false",
        "--auto-rollback false",
        "require-sigs = false",
        "--no-check-sigs",
    ] {
        assert!(!p.contains(flag), "pipeline must not weaken {flag}");
    }
}

#[test]
fn deploy_rs_args_passes_temp_path_run_deploy_rs() {
    let args = fn_body("deploy_rs_args");
    assert!(
        args.contains("\"--temp-path\""),
        "deploy_rs_args must pass --temp-path: {args}"
    );
    assert!(
        args.contains("\"/run/deploy-rs\""),
        "deploy_rs_args must pass /run/deploy-rs: {args}"
    );
    assert!(
        !args.contains("\"/tmp\""),
        "deploy_rs_args must not default temp-path to /tmp: {args}"
    );
}

#[test]
fn run_pipeline_mkdirs_run_deploy_rs_before_deploy() {
    let run = fn_body("run_pipeline");
    let mkdir = run
        .find("mkdir -p -- /run/deploy-rs")
        .expect("run_pipeline must mkdir -p -- /run/deploy-rs");
    let stream = run
        .find("exec.stream(&run)?")
        .expect("run_pipeline must stream deploy-rs");
    assert!(
        mkdir < stream,
        "mkdir /run/deploy-rs must run before exec.stream of deploy-rs"
    );
    let s2 = code(SURMOUNT2.split("#[cfg(test)]").next().unwrap_or(SURMOUNT2));
    let s2_mkdir = s2
        .find("mkdir -p -- /run/deploy-rs")
        .expect("run_surmount_2_pipeline must mkdir -p -- /run/deploy-rs");
    let s2_stream = s2
        .find("exec.stream(&run)?")
        .expect("run_surmount_2_pipeline must stream deploy-rs");
    assert!(
        s2_mkdir < s2_stream,
        "surmount-2 mkdir /run/deploy-rs must run before exec.stream of deploy-rs"
    );
}

#[test]
fn preflight_uses_profile_root_deploy_rs_activate() {
    let p = pipeline();
    assert!(
        p.contains("$current/deploy-rs-activate"),
        "preflight must look at profile-root deploy-rs-activate: {p}"
    );
    assert!(
        !p.contains("$current/bin/deploy-rs-activate"),
        "preflight must not look at bin/deploy-rs-activate: {p}"
    );
}

#[test]
fn run_pipeline_keeps_every_step_in_order() {
    let run = fn_body("run_pipeline");
    let order = [
        "validate_local(cfg)?",
        "require_clean_branch(exec, &cfg.repo)?",
        "require_idle(exec, t)?",
        "sync_host_local(exec, cfg)?",
        "sync_vendor_checkout(",
        "require_idle(exec, t)?;\n    let activatable = vendor_build(exec, t)?",
        "copy_rehearsal(exec, t, VENDOR_STORE, &activatable)?",
        "require_headroom(exec, t, &activatable)?",
        "store sign -r --key-file",
        "copy --from {vs} --to daemon",
        "unit_preflight(exec, t, &activatable)?",
        "bus_relay_key_preflight(exec, t, &activatable)?",
        "activation_secrets_preflight(exec, t, &activatable)?",
        "preflight(exec, t, &activatable)?",
        "remote eval",
        "vendor_rev != head",
        "git archive",
        "stage_path_flake_script(",
        "\"eval\", \"--builders\", \"\", \"--raw\"",
        "\"build\",\n        \"--builders\",\n        \"\",",
        "deploy_rs_args(mode, t, &stage, &cfg.extra)",
        "mkdir -p -- /run/deploy-rs",
        "exec.stream(&run)?",
    ];
    let mut at = 0;
    for step in order {
        let found = run[at..]
            .find(step)
            .unwrap_or_else(|| panic!("run_pipeline step `{step}` missing or out of order"));
        at += found + step.len();
    }
    assert_eq!(
        run.matches("require_idle(exec, t)?").count(),
        3,
        "occupancy COUNT=0 before host-local, build and sign; unique remaining {UNIQUE_CHOWN}"
    );
}

#[test]
fn vendor_sync_is_nixbuilder_fast_forward_and_fails_closed() {
    let local = fn_body("require_clean_branch");
    for needle in [
        "\"status\", \"--porcelain\"",
        "\"symbolic-ref\", \"--short\", \"-q\", \"HEAD\"",
        "uncommitted tracked changes or untracked files",
        "HEAD is detached",
    ] {
        assert!(
            local.contains(needle),
            "local clean-tree check must contain {needle}; unique remaining {UNIQUE_STALE_VENDOR}"
        );
    }
    let sync = fn_body("sync_vendor_checkout");
    for needle in [
        "require_clean_branch(exec, repo)?",
        "nixbuilder_git(\"status --porcelain\")",
        "nixbuilder_git(\"rev-parse HEAD\")",
        "VendorSync::AlreadyAt",
        "\"merge-base\", \"--is-ancestor\"",
        "\"bundle\",\n                \"create\",",
        "mktemp -d /tmp/surmount-vendor-sync.XXXXXX",
        "merge --ff-only --quiet FETCH_HEAD",
        "rm -rf --",
        "! -user nixbuilder -print -quit",
    ] {
        assert!(
            sync.contains(needle),
            "vendor sync must contain {needle}; unique remaining {UNIQUE_STALE_VENDOR}"
        );
    }
    assert!(pipeline().contains("\"runuser -u nixbuilder -- git -C {} {args}\""));
    assert!(
        !pipeline().contains("--untracked-files=no"),
        "porcelain must see untracked files; unique remaining {UNIQUE_STALE_VENDOR}"
    );
    let checked = fn_body("checked");
    assert!(
        !checked.contains("rfind") && checked.contains("cap_stream"),
        "checked must keep full stderr, not last-line truncation"
    );
    let p = pipeline();
    for l in p
        .lines()
        .filter(|l| l.contains("git -C") || l.contains("\"git\""))
    {
        assert!(
            !l.contains("/mnt/hdd/projects/server") || l.contains("runuser -u nixbuilder"),
            "vendor git must run as nixbuilder: {l}"
        );
    }
}

#[test]
fn deploy_rs_is_realized_on_horizon_from_staged_path_flake() {
    let run = fn_body("run_pipeline");
    assert!(run.contains("format!(\"path:{stage_s}#packages.{nix_system}.deploy-rs\")"));
    assert!(run.contains("format!(\"{deploy_bin}/bin/deploy\")"));
    assert!(run.contains("(\"NIX_CONFIG\".into(), \"builders =\".into())"));
    let p = pipeline();
    assert!(
        !p.contains("copy --to ssh://"),
        "deploy-rs must never be copied onto the host via ssh://"
    );
    assert!(
        !p.contains("deploy-rs.packages"),
        "no laptop interpolation of deploy-rs.packages; unique remaining {UNIQUE_UNSIGNED_CARGO}"
    );
    assert!(
        !p.contains("run .#deploy-rs-switch") && !p.contains("run .#deploy-dry-run"),
        "no nested vendor app; unique remaining {UNIQUE_CHOWN}"
    );
    assert!(
        !p.contains("path:/mnt/hdd/projects/server"),
        "never a path flake of the vendor checkout"
    );
    assert!(
        p.contains("const STAGED_PROFILE: &str =\n    \"path:/root/surmount-path-flake#deploy.nodes.mail-vps.profiles.system.path\";")
            && p.contains("const PATH_FLAKE: &str = \"/root/surmount-path-flake\";")
    );
    for bad in ["ld-linux-x86-64.so.2", "glibc-2.44", "nixbuilder@"] {
        assert!(
            !p.contains(bad),
            "pipeline must not contain {bad}; unique remaining {UNIQUE_GLIBC_PRIVATE}"
        );
    }
    assert!(
        p.contains("pub const BUILDER_PUBLIC_KEY: &str"),
        "only the public key is in code"
    );
    assert!(
        p.contains("extra-trusted-public-keys"),
        "daemon import keeps require-sigs and trusts the builder key"
    );
    assert!(
        !p.contains("/root/keys"),
        "signing is on horizon, not /root/keys"
    );
}

#[test]
fn remote_scripts_go_over_stdin_and_ssh_uses_the_operator_identity() {
    let p = pipeline();
    assert!(
        fn_body("bash").contains("\"bash\".into(), \"-s\".into()"),
        "remote scripts run as `bash -s` over stdin; unique remaining {UNIQUE_ANTIQUOTE}; also {UNIQUE_EMPTY_ARG}"
    );
    assert!(!p.contains("bash -lc"), "no remote bash -lc quoting");
    assert!(
        !p.contains("printf '%q"),
        "no printf %q argv; unique remaining {UNIQUE_EMPTY_ARG}"
    );
    for o in ["IdentityFile=", "BatchMode=yes", "IdentitiesOnly=yes"] {
        assert!(
            fn_body("ssh_opts").contains(o),
            "ssh opts must pass {o}; unique remaining {UNIQUE_PUBLICKEY}"
        );
    }
    assert!(!p.contains("ForwardAgent"));
    assert!(
        !p.contains("/home/hunter"),
        "pipeline must not hardcode /home/hunter"
    );
    assert!(
        p.contains("\".ssh/id_ed25519\"")
            && p.contains("\".ssh/surmount-builder-1.nix-signing.sec\"")
    );
    assert!(p.contains("pub const DEFAULT_HOST: &str = \"surmount-1\";"));
}

#[test]
fn preflight_keeps_reactivation_and_sshd_restart_checks() {
    let p = pipeline();
    for needle in [
        "cannot be reactivated (no deploy-rs-activate and no bin/switch-to-configuration)",
        "candidate has no bin/switch-to-configuration",
        "would NOT restart",
        "would restart",
        "sshd.service",
        "could not run",
        "\"sw/bin/sshd\"",
        "\"etc/systemd/system/sshd.service\"",
    ] {
        assert!(p.contains(needle), "preflight must keep {needle}");
    }
}

#[test]
fn wrapper_path_has_what_the_pipeline_execs() {
    let wrap = PACKAGE
        .split("wrapProgram $out/bin/surmount-deploy-host \\")
        .nth(1)
        .expect("wrapProgram");
    let wrap = wrap.split("ln -s").next().unwrap_or("");
    for dep in [
        "deployHostNix",
        "pkgs.rsync",
        "pkgs.gnutar",
        "pkgs.bash",
        "pkgs.coreutils",
    ] {
        assert!(
            wrap.contains(dep),
            "surmount-deploy-host wrapper PATH must include {dep}"
        );
    }
    assert!(
        !wrap.contains("pkgs.openssh") && !wrap.contains("pkgs.git"),
        "ssh, scp and git stay on the operator PATH (no rustc-1.99 git-minimal closure)"
    );
}

struct Scripted {
    replies: Vec<(String, CmdOutput)>,
}

impl Exec for Scripted {
    fn run(&mut self, cmd: &Cmd) -> Result<CmdOutput, ToolError> {
        let text = format!("{} {}", cmd.program, cmd.args.join(" "));
        if let Some(i) = self
            .replies
            .iter()
            .position(|(n, _)| text.contains(n.as_str()))
        {
            return Ok(self.replies.remove(i).1);
        }
        Ok(CmdOutput::ok(""))
    }
}

#[test]
fn porcelain_untracked_file_fails_closed() {
    let mut exec = Scripted {
        replies: vec![(
            "status --porcelain".into(),
            CmdOutput::ok("?? crates/new.rs\n"),
        )],
    };
    let err = require_clean_branch(&mut exec, Path::new("/repo")).unwrap_err();
    assert!(
        err.message.contains("untracked files") && err.message.contains("?? crates/new.rs"),
        "{}",
        err.message
    );
}

#[test]
fn two_line_stderr_survives_in_tool_error() {
    let mut exec = Scripted {
        replies: vec![(
            "status --porcelain".into(),
            CmdOutput {
                code: 1,
                stdout: String::new(),
                stderr: "first line of git error\nsecond line of git error\n".into(),
            },
        )],
    };
    let err = require_clean_branch(&mut exec, Path::new("/repo")).unwrap_err();
    assert!(
        err.message.contains("first line of git error")
            && err.message.contains("second line of git error"),
        "{}",
        err.message
    );
}
