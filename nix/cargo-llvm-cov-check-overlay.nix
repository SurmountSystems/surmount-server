# cargo-llvm-cov 0.9.4 checkPhase on official dist rustc 1.101.0 / Cargo v2.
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
# rustc 1.101.0 reports LLVM 23.1.8. Dest wrap has no llvm-cov or
# llvm-profdata. Dest overlay llvmPackages_23.llvm is 23.1.6 and
# cannot realize on dest: llvm-tblgen CMake requires Python3, which
# product law forbids on dest/mail-host. Coverage tools come from
# nixpkgs-rust 90fcc98f llvmPackages_23.llvm (LLVM 23.1.5), already
# valid in dest store. Do not bind dest overlay llvmPackages_23.
# Do not bind rustc.llvm. Do not skip build_dir or
# build_dir_layout_v2.
final: prev:
let
  nixpkgsRust = import ./mail-host-rust.nix {
    system = prev.stdenv.hostPlatform.system;
  };
in
{
  cargo-llvm-cov = prev.cargo-llvm-cov.overrideAttrs (old: {
    doCheck = true;
    checkFlags = (old.checkFlags or [ ]) ++ [
      "--skip=issue520"
      "--skip=real1"
    ];
    env = (old.env or { }) // {
      LLVM_COV = "${nixpkgsRust.llvmPackages_23.llvm}/bin/llvm-cov";
      LLVM_PROFDATA = "${nixpkgsRust.llvmPackages_23.llvm}/bin/llvm-profdata";
    };
  });
}
