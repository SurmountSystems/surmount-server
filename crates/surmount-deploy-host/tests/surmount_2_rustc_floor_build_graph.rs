//! Dest-contract: dest dry-run dest dest-evals rustc-floor-surmount-2-build-graph
//! the same way mail-vps dest dry-run dest dest-evals rustc-floor-mail-vps-build-graph.

fn pipeline_src() -> &'static str {
    include_str!("../src/deploy_pipeline.rs")
}

fn surmount_2_src() -> &'static str {
    include_str!("../src/deploy_surmount_2.rs")
}

/// Mail-vps dest-contract stays: dest dry-run dest dest-evals rustc-floor-mail-vps-build-graph.
#[test]
fn dest_dry_run_still_dest_evals_rustc_floor_mail_vps_build_graph() {
    let pipeline = pipeline_src();
    assert!(
        pipeline.contains("rustc-floor-mail-vps-build-graph"),
        "deploy_pipeline.rs must dest dest-eval rustc-floor-mail-vps-build-graph"
    );
}

/// Dest dry-run dest dest-evals rustc-floor-surmount-2-build-graph.
#[test]
fn dest_dry_run_dest_evals_rustc_floor_surmount_2_build_graph() {
    let pipeline = pipeline_src();
    let dest_host = surmount_2_src();
    let combined = format!("{pipeline}\n{dest_host}");
    assert!(
        combined.contains("rustc-floor-surmount-2-build-graph"),
        "dest dry-run must dest dest-eval rustc-floor-surmount-2-build-graph"
    );
}

/// Dest dest-eval dest-client stays builders empty, max-jobs 0, cores 0
/// for dest-eval-contracts itself, not for the floor-graph remote nix build.
#[test]
fn dest_floor_graph_dest_eval_uses_dest_client_flags() {
    let dest_host = surmount_2_src();
    assert!(
        dest_host.contains("rustc-floor-surmount-2-build-graph"),
        "dest floor graph dest dest-eval is missing"
    );
    let dest_eval = include_str!("../../../tests/dest-eval-contracts.nix");
    assert!(
        dest_eval.contains("--option builders ''")
            && dest_eval.contains("--option max-jobs 0")
            && dest_eval.contains("--option cores 0")
            && dest_eval.contains("dest-eval-contracts"),
        "dest dest-eval dest-client flags must stay on dest-eval-contracts"
    );
}

/// Floor-graph remote dest nix build keeps builders empty and drops max-jobs 0
/// and cores 0 so dest can realize the graph locally.
#[test]
fn dest_floor_graph_remote_nix_build_keeps_builders_drops_max_jobs() {
    let src = surmount_2_src();
    let needle = "rustc-floor-surmount-2-build-graph";
    let idx = src.find(needle).expect("dest floor graph attr missing");
    let before = &src[..idx];
    let start = before
        .rfind("nix {NIXF}")
        .expect("floor-graph remote nix build missing");
    let after = &src[idx..];
    let end_rel = after.find('\n').unwrap_or(after.len());
    let line = &src[start..idx + end_rel];
    assert!(
        line.contains("--option builders ''"),
        "floor-graph remote nix build must keep --option builders '': {line}"
    );
    assert!(
        !line.contains("--option max-jobs 0"),
        "floor-graph remote nix build must drop --option max-jobs 0: {line}"
    );
    assert!(
        !line.contains("--option cores 0"),
        "floor-graph remote nix build must drop --option cores 0: {line}"
    );
}
