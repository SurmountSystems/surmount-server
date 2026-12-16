//! Vendor crane cargo-test of
//! `post_switch_smoke_cli::https_edge_health_uses_https_loopback` must not
//! require live `/run/current-system`. The named test injects
//! `SURMOUNT_SMOKE_CURRENT_SYSTEM` at a fixture path. Production still
//! resolves `/run/current-system` when that env is unset.
//!
//! Unique remaining root from hb1-deploy-dry-run-2635f30-after-sync.log:
//! `/nix/store/3k26i4l8inq3rnrl52pnq4h6bna9pscx-surmount-deploy-host-0.1.0.drv`
//!
//! Unique remaining wrap cargo-test from hb1-deploy-dry-run-2ce3d5d.log:
//! `/nix/store/ymr09gf29dcajf4xncjnnyzpiplj7d6z-surmount-deploy-host-0.1.0.drv`
//! Source `check_generation` calls `fail_line` with the unprefixed
//! generation message. `fail_line` prints `FAIL: {msg}` at runtime.
//! This dest-contract must not require the already-prefixed `FAIL:`
//! string inside `smoke.rs`. Runtime prefix is
//! `generation_unreadable_fails` in `post_switch_smoke_cli.rs`.

const SMOKE: &str = include_str!("../src/smoke.rs");
const GEN: &str = include_str!("../src/smoke_generation.rs");
const CLI: &str = include_str!("post_switch_smoke_cli.rs");
const WRAP: &str = include_str!("../../../nix/packages/surmount-deploy-host.nix");

const NAMED: &str = "https_edge_health_uses_https_loopback";
const FIXTURE_ENV: &str = "SURMOUNT_SMOKE_CURRENT_SYSTEM";
const LIVE: &str = "/run/current-system";
const GENERATION_UNRESOLVED: &str =
    "generation: cannot resolve /run/current-system or profiles/system";
const GENERATION_FAIL_LINE: &str =
    "FAIL: generation: cannot resolve /run/current-system or profiles/system";

fn named_test_src(src: &str) -> &str {
    let needle = "fn https_edge_health_uses_https_loopback()";
    let start = src.find(needle).expect("named test");
    let attr_start = start.saturating_sub(80);
    let rest = &src[attr_start..];
    let fn_at = rest.find(needle).expect("named test in window");
    let after_fn = &rest[fn_at..];
    let end = after_fn.find("\n#[test]").unwrap_or(after_fn.len());
    &src[attr_start..attr_start + fn_at + end]
}

#[test]
fn smoke_generation_fixture_must_not_require_live_run_current_system() {
    assert!(
        GEN.contains("pub const DEFAULT_CURRENT_SYSTEM: &str = \"/run/current-system\""),
        "production default must stay {LIVE}"
    );
    assert!(
        GEN.contains("DEFAULT_SYSTEM_PROFILE: &str = \"/nix/var/nix/profiles/system\""),
        "production fallback must stay /nix/var/nix/profiles/system"
    );
    assert!(
        GEN.contains(FIXTURE_ENV),
        "fixture env {FIXTURE_ENV} must exist"
    );
    assert!(
        SMOKE.contains("fn fail_line(&mut self, msg: &str)"),
        "fail_line must stay the FAIL prefixer"
    );
    assert!(
        SMOKE.contains("eprintln!(\"FAIL: {msg}\")"),
        "fail_line must prefix FAIL: at runtime"
    );
    assert!(
        SMOKE.contains(&format!("c.fail_line(\"{GENERATION_UNRESOLVED}\")")),
        "smoke must still emit the generation FAIL line when no pointer resolves"
    );
    assert!(
        !SMOKE.contains(&format!("c.fail_line(\"{GENERATION_FAIL_LINE}\")")),
        "do not pass an already-prefixed FAIL: string into fail_line"
    );
    assert!(
        SMOKE.contains("crate::smoke_generation::generation_candidates"),
        "check_generation must use generation_candidates"
    );

    let named = named_test_src(CLI);
    assert!(
        named.contains(FIXTURE_ENV),
        "{NAMED} must inject {FIXTURE_ENV}"
    );
    assert!(
        named.contains("current-system"),
        "{NAMED} must use a fixture generation path"
    );
    assert!(!named.contains("#[ignore]"), "{NAMED} must not be ignored");
    assert!(
        named.contains("PASS: generation current"),
        "{NAMED} must require generation to pass with the fixture"
    );

    assert!(
        CLI.contains("unset_generation_env_uses_live_host_paths_via_readlink_stub"),
        "empty {FIXTURE_ENV} must still resolve live host paths via the readlink stub"
    );
    assert!(
        CLI.contains("fn generation_unreadable_fails"),
        "missing fixture must still fail generation"
    );
    assert!(
        CLI.contains(GENERATION_FAIL_LINE),
        "generation_unreadable_fails must require the runtime FAIL: prefix"
    );
    assert!(
        !CLI.contains("#[ignore]"),
        "post_switch_smoke_cli must not ignore tests"
    );

    assert!(
        WRAP.contains("cargoTestExtraArgs = \"-p surmount-deploy-host\""),
        "crane must still run crate cargo-test"
    );
    assert!(
        !WRAP.contains("doCheck = false"),
        "must not skip crane cargo-test"
    );
}
