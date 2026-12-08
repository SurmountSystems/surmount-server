//! Horizon rsync/ssh branch of `nix/deploy-dry-run-horizon.nix` must
//! not pass an empty extra argument to extra-disk `.#surmount-deploy-host`.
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
//! nest extra-disk `--store`. Do not use flake ref
//! `path:/mnt/hdd/projects/server`.

const UNIQUE_REMAINING: &str = "deploy-host: unknown argument:  (try --help)";
const RSYNC: &str = "rsync -a --delete";
const PRINTF_Q: &str = r#"printf '%q ' "$@""#;
const ARGC_GUARD: &str = r#"[ "$#" -gt 0 ]"#;

fn driver_text() -> &'static str {
    include_str!("../../../nix/deploy-dry-run-horizon.nix")
}

fn rsync_ssh_branch(src: &str) -> &str {
    let start = src.find(RSYNC).unwrap_or_else(|| {
        panic!("rsync/ssh branch `{RSYNC}` missing; unique remaining {UNIQUE_REMAINING}")
    });
    &src[start..]
}

#[test]
fn horizon_dry_run_empty_printf_q_must_not_pass_empty_arg() {
    let src = driver_text();
    let branch = rsync_ssh_branch(src);
    assert!(
        branch.contains("run .#surmount-deploy-host"),
        "rsync/ssh branch must still extra-disk --store run .#surmount-deploy-host; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        branch.contains("--dry-run"),
        "rsync/ssh branch must still pass --dry-run; unique remaining {UNIQUE_REMAINING}"
    );
    if let Some(at) = branch.find(PRINTF_Q) {
        let before = &branch[..at];
        assert!(
            before.contains(ARGC_GUARD),
            "printf %q with empty $@ emits an empty quoted argv word; guard with {ARGC_GUARD} before {PRINTF_Q}; unique remaining {UNIQUE_REMAINING}"
        );
    }
}
