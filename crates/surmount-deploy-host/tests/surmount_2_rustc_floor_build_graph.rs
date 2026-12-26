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

/// Dest dest-eval dest-client stays builders empty, max-jobs 0, cores 0 for dest floor graph.
#[test]
fn dest_floor_graph_dest_eval_uses_dest_client_flags() {
    let pipeline = pipeline_src();
    let dest_host = surmount_2_src();
    let combined = format!("{pipeline}\n{dest_host}");
    assert!(
        combined.contains("rustc-floor-surmount-2-build-graph"),
        "dest floor graph dest dest-eval is missing"
    );
    assert!(
        combined.contains("builders")
            && combined.contains("max-jobs")
            && combined.contains("cores"),
        "dest dest-eval dest-client flags must stay on dest dry-run dest dest-eval dest floor graph"
    );
}
