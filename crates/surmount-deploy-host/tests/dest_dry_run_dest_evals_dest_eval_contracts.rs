//! Dest-contract: dest dry-run dest dest-evals dest-eval-contracts
//! the same way mail-vps dest dry-run dest dest-evals dest-eval-contracts.

fn pipeline_src() -> &'static str {
    include_str!("../src/deploy_pipeline.rs")
}

fn surmount_2_src() -> &'static str {
    include_str!("../src/deploy_surmount_2.rs")
}

/// Mail-vps dest-contract: dest dry-run dest dest-evals dest-eval-contracts.
#[test]
fn dest_dry_run_still_dest_evals_dest_eval_contracts_mail_vps() {
    let pipeline = pipeline_src();
    assert!(
        pipeline.contains("dest-eval-contracts"),
        "deploy_pipeline.rs must dest dest-eval dest-eval-contracts"
    );
}

/// Dest dry-run dest dest-evals dest-eval-contracts.
#[test]
fn dest_dry_run_dest_evals_dest_eval_contracts_surmount_2() {
    let pipeline = pipeline_src();
    let dest_host = surmount_2_src();
    let combined = format!("{pipeline}\n{dest_host}");
    assert!(
        combined.contains("dest-eval-contracts"),
        "dest dry-run must dest dest-eval dest-eval-contracts"
    );
}

/// Dest dest-eval dest-client stays builders empty, max-jobs 0, cores 0
/// for dest-eval-contracts itself, not for dest dest-eval dest graph dest nix.
#[test]
fn dest_dry_run_dest_eval_contracts_uses_dest_client_flags() {
    let dest_eval = include_str!("../../../tests/dest-eval-contracts.nix");
    assert!(
        dest_eval.contains("--option builders ''")
            && dest_eval.contains("--option max-jobs 0")
            && dest_eval.contains("--option cores 0")
            && dest_eval.contains("dest-eval-contracts"),
        "dest dest-eval dest-client flags must stay on dest-eval-contracts"
    );
}
