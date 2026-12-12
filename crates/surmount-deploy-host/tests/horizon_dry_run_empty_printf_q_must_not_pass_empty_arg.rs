//! The horizon pipeline (`nix/deploy-dry-run-horizon.nix` and the shared
//! `_deploy-pipeline` in `justfile`) must not pass an empty extra
//! argument to deploy-rs.
//!
//! Unique remaining this dest-contract would have caught (quoted horizon
//! `just deploy-dry-run` START=`2026-12-08T08:07:07Z` END=`2026-12-08T08:07:48Z`
//! EXIT=1 after apps.deploy-dry-run instantiated):
//!
//! ```text
//! deploy-host: unknown argument:  (try --help)
//! ```
//!
//! Cause: `remote_args=$(printf '%q ' "$@")` with empty `"$@"` still
//! formats once and emits `''`. The ssh argv then ends with that empty
//! quoted word. Guard printf behind `[ "$#" -gt 0 ]`.
//!
//! Do not set `require-sigs` false. Do not wrap `pkgs.openssh`. Do not
//! nest vendor `--store`. Do not use flake ref
//! `path:/mnt/hdd/projects/server`.

const UNIQUE_REMAINING: &str = "deploy-host: unknown argument:  (try --help)";
const PRINTF_Q: &str = r#"printf '%q ' "$@""#;
const ARGC_GUARD: &str = r#"[ "$#" -gt 0 ]"#;

fn driver_text() -> &'static str {
    include_str!("../../../nix/deploy-dry-run-horizon.nix")
}

fn just_text() -> &'static str {
    include_str!("../../../justfile")
}

fn command_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect()
}

#[test]
fn horizon_dry_run_empty_printf_q_must_not_pass_empty_arg() {
    let src = driver_text();
    let driver = command_lines(src);
    let just = command_lines(just_text());

    // Horizon driver: extra argv reaches deploy-rs only as `"$@"`, which
    // expands to nothing when empty. Never a quoted joined string.
    let deploy_lines: Vec<&&str> = driver
        .iter()
        .filter(|l| l.contains("\"$deploy_bin/bin/deploy\""))
        .collect();
    assert_eq!(
        deploy_lines.len(),
        2,
        "driver must keep its two deploy-rs invocations (dry-activate and switch); unique remaining {UNIQUE_REMAINING}"
    );
    for line in &deploy_lines {
        assert!(
            line.trim_end().ends_with("\"$@\""),
            "driver deploy-rs argv must end with \"$@\" so an empty extra argv adds no empty word; unique remaining {UNIQUE_REMAINING}: {line}"
        );
        assert!(
            !line.contains("\"$*\""),
            "driver must not join extra argv into one word; unique remaining {UNIQUE_REMAINING}: {line}"
        );
    }
    assert!(
        src.contains("--dry-run") && src.contains("--dry-activate"),
        "driver must still map --dry-run to --dry-activate; unique remaining {UNIQUE_REMAINING}"
    );

    // Justfile: extra args are one `quote(args)` string spliced unquoted, so
    // an empty string adds no word to deploy-rs.
    let deploy_lines: Vec<&&str> = just
        .iter()
        .filter(|l| l.contains("\"$deploy_bin/bin/deploy\""))
        .collect();
    assert_eq!(
        deploy_lines.len(),
        2,
        "justfile pipeline must keep its two deploy-rs invocations; unique remaining {UNIQUE_REMAINING}"
    );
    for line in &deploy_lines {
        assert!(
            line.trim_end().ends_with("$extra_args") && !line.contains("\"$extra_args\""),
            "justfile deploy-rs argv must end with unquoted $extra_args so empty extra args add no empty word; unique remaining {UNIQUE_REMAINING}: {line}"
        );
    }

    // Any `printf '%q ' "$@"` must be guarded by an argc check first.
    for (name, text) in [("driver", src), ("justfile", just_text())] {
        if let Some(at) = text.find(PRINTF_Q) {
            assert!(
                text[..at].contains(ARGC_GUARD),
                "{name}: printf %q with empty $@ emits an empty quoted argv word; guard with {ARGC_GUARD} before {PRINTF_Q}; unique remaining {UNIQUE_REMAINING}"
            );
        }
    }
}
