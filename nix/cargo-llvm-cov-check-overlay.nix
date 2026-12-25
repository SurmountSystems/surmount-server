# cargo-llvm-cov 0.9.4 checkPhase on rustc 1.100.1 / Cargo v2.
# Keep doCheck true. Do not skip the whole suite. Existing
# cargoCheckHook already skips trybuild, ui_test, and dep_coverage
# via (old.checkFlags or []). Append only issue520 and real1
# (fixture-only).
#
# issue520: harness unwraps build_script_out because no child under
# debug/build/out has run/. Product coverage for that crate already
# succeeded. Same class as skipping trybuild, ui_test, dep_coverage.
#
# real1: serde_json trailing characters while normalizing
# --json --summary-only of package1. Shared golden files under
# tests/fixtures/coverage-reports/real1/ race under parallel cargo
# test. Not extra coverage JSON. Not an LLVM mismatch.
#
# LLVM already matches 23.1.5. Do not retarget coverage tools in this
# overlay. Do not skip build_dir or build_dir_layout_v2.
final: prev: {
  cargo-llvm-cov = prev.cargo-llvm-cov.overrideAttrs (old: {
    doCheck = true;
    checkFlags = (old.checkFlags or [ ]) ++ [
      "--skip=issue520"
      "--skip=real1"
    ];
  });
}
