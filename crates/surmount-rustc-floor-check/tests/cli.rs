//! CLI dest-tests for the floor ELF (listing files, exit codes, nix out stamp).

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use surmount_rustc_floor_check::{
    A1_CARGO_1_99_1, A1_RUSTC_1_99_1, A1_RUSTC_WRAPPER_1_99_1, FAKE_AUDITABLE_CARGO_1_99_1,
    FAKE_CLIPPY_1_99_1, FAKE_RUSTFMT_1_99_1, FLOOR_VERSION, SPOOF_RUSTC_1_100_1,
    TRACE_AUDITABLE_CARGO_1_99_1_DRV, TRACE_CLIPPY_1_99_1_DRV, TRACE_RUSTC_1_99_1_DRV,
    TRACE_RUSTFMT_1_99_1_DRV,
};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_surmount-rustc-floor-check")
}

fn testdata() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata")
}

/// Crane cargoTest sets `$out` to the test drv. Do not inherit it.
fn bin_cmd() -> Command {
    let mut c = Command::new(bin());
    c.env_remove("out");
    c
}

/// Nix ELF builder: `$CARGO` unset, `$out` is the stamp path.
fn nix_builder_cmd() -> Command {
    let mut c = bin_cmd();
    c.env_remove("CARGO");
    c
}

fn run_listing(name: &str) -> std::process::Output {
    bin_cmd()
        .arg("--listing")
        .arg(testdata().join(name))
        .arg("--allowed")
        .arg(testdata().join("allowed-1.101.0.txt"))
        .output()
        .expect("run floor-check")
}

#[test]
fn help_exits_0() {
    let out = bin_cmd().arg("--help").output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("rustc-wrapper"), "{stdout}");
    assert!(stdout.contains("--allowed"), "{stdout}");
}

#[test]
fn cli_missing_allowed_exits_1() {
    let out = bin_cmd()
        .arg("--listing")
        .arg(testdata().join("floor-1.101.0.txt"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("--allowed"), "{err}");
}

#[test]
fn cli_a1_listing_exits_1_and_names_wrapper() {
    let out = run_listing("a1-jyzy9hc-1.99.1.txt");
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("rustc-wrapper"),
        "must name rustc-wrapper: {err}"
    );
    assert!(err.contains(A1_RUSTC_WRAPPER_1_99_1), "{err}");
    assert!(err.contains("rustc-1.99.1"), "{err}");
    assert!(err.contains("cargo-1.99.1"), "{err}");
}

#[test]
fn cli_a1_wrapper_only_exits_1() {
    let out = run_listing("a1-rustc-wrapper-1.99.1.txt");
    assert_eq!(out.status.code(), Some(1), "wrapper-only miss is a fail");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("rustc-wrapper"), "{err}");
    assert!(err.contains(A1_RUSTC_WRAPPER_1_99_1), "{err}");
}

#[test]
fn cli_a1_rustc_only_exits_1() {
    let out = run_listing("a1-rustc-1.99.1.txt");
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains(A1_RUSTC_1_99_1), "{err}");
}

#[test]
fn cli_a1_cargo_only_exits_1() {
    let out = run_listing("a1-cargo-1.99.1.txt");
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains(A1_CARGO_1_99_1), "{err}");
}

#[test]
fn cli_spoof_1_100_1_wrong_hash_exits_1() {
    let out = run_listing("spoof-1.100.1-wrong-hash.txt");
    assert_eq!(
        out.status.code(),
        Some(1),
        "1.100.1 names with a different hash must fail identity"
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains(SPOOF_RUSTC_1_100_1), "{err}");
}

#[test]
fn cli_floor_1_101_0_exits_0() {
    let out = run_listing("floor-1.101.0.txt");
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn cli_rejects_1_100_1_listing_when_floor_is_1_101_0() {
    assert_eq!(
        FLOOR_VERSION, "1.101.0",
        "floor must be 1.101.0 so a 1.100.1 listing is below-floor"
    );
    let out = bin_cmd()
        .arg("--listing")
        .arg(testdata().join("floor-1.100.1.txt"))
        .arg("--allowed")
        .arg(testdata().join("allowed-1.101.0.txt"))
        .output()
        .expect("run floor-check");
    assert_eq!(
        out.status.code(),
        Some(1),
        "1.100.1 listing must fail when floor is 1.101.0; stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("rustc-1.100.1"), "{err}");
    assert!(err.contains("rustc-wrapper-1.100.1"), "{err}");
    assert!(err.contains("cargo-1.100.1"), "{err}");
}

#[test]
fn cli_unrelated_exits_0() {
    let out = run_listing("unrelated.txt");
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn cli_prefix_pin_nested_bin_exits_0() {
    let out = run_listing("prefix-pin-1.101.0.txt");
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn cli_mixed_wrapper_1_99_1_exits_1() {
    let out = run_listing("mixed-wrapper-1.99.1.txt");
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains(A1_RUSTC_WRAPPER_1_99_1), "{err}");
}

#[test]
fn cli_why_depends_wrapper_exits_1() {
    let out = run_listing("why-depends-wrapper.txt");
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains(A1_RUSTC_WRAPPER_1_99_1), "{err}");
    assert!(err.contains(A1_RUSTC_1_99_1), "{err}");
    assert!(err.contains(A1_CARGO_1_99_1), "{err}");
}

#[test]
fn cli_path_info_json_wrapper_exits_1() {
    let out = run_listing("path-info-json-wrapper.txt");
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains(A1_RUSTC_WRAPPER_1_99_1), "{err}");
}

#[test]
fn cli_positional_listing_a1_exits_1() {
    let out = bin_cmd()
        .arg(testdata().join("a1-jyzy9hc-1.99.1.txt"))
        .arg("--allowed")
        .arg(testdata().join("allowed-1.101.0.txt"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains(A1_RUSTC_WRAPPER_1_99_1), "{err}");
}

#[test]
fn cli_stdin_listing_floor_exits_0() {
    let listing = std::fs::read(testdata().join("floor-1.101.0.txt")).unwrap();
    let mut child = bin_cmd()
        .arg("--allowed")
        .arg(testdata().join("allowed-1.101.0.txt"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut stdin = child.stdin.take().expect("stdin");
        stdin.write_all(&listing).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn cli_nix_out_stamp_on_pass() {
    let tmp = std::env::temp_dir().join(format!(
        "surmount-rustc-floor-out-{}-{}",
        std::process::id(),
        FLOOR_VERSION
    ));
    let _ = std::fs::remove_file(&tmp);
    let out = nix_builder_cmd()
        .arg("--listing")
        .arg(testdata().join("floor-1.101.0.txt"))
        .arg("--allowed")
        .arg(testdata().join("allowed-1.101.0.txt"))
        .env("out", &tmp)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stamp = std::fs::read_to_string(&tmp).expect("nix out stamp");
    assert_eq!(stamp, "rustc-floor-ok\n");
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn cli_nix_out_not_written_on_fail() {
    let tmp = std::env::temp_dir().join(format!(
        "surmount-rustc-floor-out-fail-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&tmp);
    let out = nix_builder_cmd()
        .arg("--listing")
        .arg(testdata().join("a1-rustc-wrapper-1.99.1.txt"))
        .arg("--allowed")
        .arg(testdata().join("allowed-1.101.0.txt"))
        .env("out", &tmp)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(!tmp.exists(), "must not stamp $out on a floor fail");
}

/// Unique remaining on c56053c: cargo tests passed, then installPhase
/// `mkdir: cannot create directory '...-surmount-rustc-floor-check-test-0.1.0': File exists`.
/// Cargo test sets `$CARGO` and `$out`. The ELF must not stamp `$out` then.
#[test]
fn cli_pass_does_not_stamp_out_when_cargo_is_set() {
    let tmp = std::env::temp_dir().join(format!(
        "surmount-rustc-floor-inherited-out-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&tmp);
    let _ = std::fs::remove_dir_all(&tmp);
    let out = bin_cmd()
        .arg("--listing")
        .arg(testdata().join("floor-1.101.0.txt"))
        .arg("--allowed")
        .arg(testdata().join("allowed-1.101.0.txt"))
        .env("out", &tmp)
        .env("CARGO", "cargo-test")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !tmp.exists(),
        "must not stamp $out while $CARGO is set (crane installPhase mkdir File exists)"
    );
}

fn run_graph(listing: &str) -> std::process::Output {
    bin_cmd()
        .arg("--listing")
        .arg(testdata().join(listing))
        .arg("--allowed")
        .arg(testdata().join("allowed-graph-1.101.0.txt"))
        .output()
        .expect("run floor-check")
}

#[test]
fn help_names_every_tool_and_the_build_graph() {
    let out = bin_cmd().arg("--help").output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    for needle in [
        "clippy",
        "rustfmt",
        "auditable-cargo",
        ".drv",
        "exportReferencesGraph",
    ] {
        assert!(stdout.contains(needle), "{needle}: {stdout}");
    }
}

#[test]
fn cli_new_tools_1_99_1_exits_1() {
    let out = run_listing("tools-1.99.1.txt");
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    for p in [
        FAKE_CLIPPY_1_99_1,
        FAKE_RUSTFMT_1_99_1,
        FAKE_AUDITABLE_CARGO_1_99_1,
    ] {
        assert!(err.contains(p), "{p}: {err}");
    }
}

#[test]
fn cli_new_tools_1_101_0_pins_exit_0() {
    let out = run_listing("tools-1.101.0.txt");
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn cli_build_graph_1_99_1_exits_1() {
    let out = run_graph("drv-graph-1.99.1.txt");
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    for p in [
        TRACE_RUSTC_1_99_1_DRV,
        TRACE_CLIPPY_1_99_1_DRV,
        TRACE_RUSTFMT_1_99_1_DRV,
        TRACE_AUDITABLE_CARGO_1_99_1_DRV,
    ] {
        assert!(err.contains(p), "{p}: {err}");
    }
    assert!(err.contains("clippy 1.99.1 "), "{err}");
}

#[test]
fn cli_build_graph_1_101_0_exits_0() {
    let out = run_graph("drv-graph-1.101.0.txt");
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn cli_drv_graph_missing_toplevel_drv_exits_1_and_names_it() {
    let missing = "/nix/store/00000000000000000000000000000000-missing-toplevel.drv";
    let out = bin_cmd()
        .arg("--drv-graph")
        .arg(missing)
        .arg("--pinned-drv")
        .arg("/nix/store/00000000000000000000000000000001-rustc-1.100.1.drv")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains(missing), "{err}");
    assert!(!err.contains("not implemented"), "{err}");
}

#[test]
fn help_names_drv_graph_mode() {
    let out = bin_cmd().arg("--help").output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("--drv-graph"), "{stdout}");
    assert!(stdout.contains("--pinned-drv"), "{stdout}");
}

/// `--help` must match floor_violations: toolchain `--allowed` is store-path
/// identity; compiled apps (lzbt-systemd and siblings) pass by rustc 1.101.0
/// provenance, not by putting every app path in `--allowed`.
#[test]
fn cli_help_describes_toolchain_allowed_and_compiled_app_provenance() {
    let out = bin_cmd().arg("--help").output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("store-path identity"),
        "toolchain --allowed is store-path identity: {stdout}"
    );
    assert!(
        stdout.contains("-doc") && stdout.contains("-man"),
        "1.101.0 multi-output suffix meets the floor: {stdout}"
    );
    assert!(
        stdout.contains("compiled app") || stdout.contains("Compiled apps"),
        "help must name compiled apps: {stdout}"
    );
    assert!(
        stdout.contains("lzbt-systemd") && stdout.contains("app version"),
        "lzbt-systemd store-path version is the app version: {stdout}"
    );
    assert!(
        stdout.contains("rustc/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25"),
        "pass is rustc 1.101.0 provenance identity: {stdout}"
    );
    assert!(
        stdout.contains("provenance"),
        "compiled apps pass by rustc provenance: {stdout}"
    );
    assert!(
        stdout.contains("path scan") || stdout.contains("app path"),
        "provenance includes app path scan: {stdout}"
    );
    assert!(
        stdout.contains(".drv edge") || stdout.contains(".drv"),
        "provenance includes a .drv edge: {stdout}"
    );
    assert!(
        stdout.contains("sibling") && stdout.contains("not provenance"),
        "a sibling rustc on the listing is not provenance: {stdout}"
    );
    let stale = "lzbt-systemd, nanoda_bin, con-ron, or leantar store path\n(bootstrap names included) is not in --allowed";
    assert!(
        !stdout.contains(stale),
        "must not require every lzbt-systemd path in --allowed: {stdout}"
    );
}

#[test]
fn cli_rustc_1_100_1_doc_exits_1() {
    let out = run_listing("rustc-1.100.1-doc.txt");
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("rustc-1.100.1-doc"),
        "rustc-1.100.1-doc is below-floor 1.101.0: {err}"
    );
}

#[test]
fn cli_rustc_1_100_1_man_exits_1() {
    let out = run_listing("rustc-1.100.1-man.txt");
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("rustc-1.100.1-man"),
        "rustc-1.100.1-man is below-floor 1.101.0: {err}"
    );
}

#[test]
fn cli_rustc_1_101_0_doc_exits_0() {
    let out = run_listing("rustc-1.101.0-doc.txt");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "rustc-1.101.0-doc must pass: {err}");
}

#[test]
fn cli_rustc_1_101_0_man_exits_0() {
    let out = run_listing("rustc-1.101.0-man.txt");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "rustc-1.101.0-man must pass: {err}");
}

#[test]
fn cli_rustc_1_99_1_doc_exits_1() {
    let out = run_listing("rustc-1.99.1-doc.txt");
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("rustc-1.99.1-doc"), "{err}");
}

#[test]
fn cli_lzbt_systemd_1_2_0_with_1_100_1_edge_exits_1() {
    let out = run_listing("lzbt-systemd-1.2.0-graph-1.100.1.txt");
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("lzbt-systemd-1.2.0") || err.contains("rustc-1.100.1"),
        "lzbt-systemd-1.2.0 built with rustc 1.100.1 is below-floor 1.101.0: {err}"
    );
}

#[test]
fn cli_lzbt_systemd_1_2_0_with_1_101_0_edge_exits_0() {
    let out = run_listing("lzbt-systemd-1.2.0-graph-1.101.0.txt");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "lzbt-systemd-1.2.0 built with rustc 1.101.0 must pass: {err}"
    );
}

#[test]
fn cli_lzbt_systemd_1_2_0_with_1_99_1_edge_exits_1() {
    let out = run_listing("lzbt-systemd-1.2.0-graph-1.99.1.txt");
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("lzbt-systemd-1.2.0"), "{err}");
}
