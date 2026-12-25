//! Dest-tests: A1 1.99.1 paths fail identity; fixture 1.101.0 pins pass.
//! rustc-1.100.1 is below-floor. A 1.101.0 name with a different hash also fails.

use std::path::PathBuf;

use surmount_rustc_floor_check::{
    A1_CARGO_1_99_1, A1_RUSTC_1_99_1, A1_RUSTC_WRAPPER_1_99_1, DrvNode,
    FAKE_AUDITABLE_CARGO_1_99_1, FAKE_CARGO_1_99_1_DRV, FAKE_CLIPPY_1_99_1, FAKE_CON_RON_1_94_0,
    FAKE_LEANTAR_1_96_0, FAKE_LZBT_SYSTEMD_1_98_1, FAKE_NANODA_BIN_1_94_0, FAKE_RUSTC_1_99_1_DOC,
    FAKE_RUSTFMT_1_99_1, FIXTURE_AUDITABLE_CARGO_1_101_0, FIXTURE_AUDITABLE_CARGO_1_101_0_DRV,
    FIXTURE_CARGO_1_101_0, FIXTURE_CARGO_1_101_0_DRV, FIXTURE_CARGO_BOOTSTRAP_1_101_0_DRV,
    FIXTURE_CLIPPY_1_101_0, FIXTURE_CLIPPY_1_101_0_DRV, FIXTURE_LZBT_SYSTEMD_1_2_0,
    FIXTURE_LZBT_SYSTEMD_1_100_1, FIXTURE_RUSTC_1_100_1, FIXTURE_RUSTC_1_100_1_DOC,
    FIXTURE_RUSTC_1_100_1_MAN, FIXTURE_RUSTC_1_101_0, FIXTURE_RUSTC_1_101_0_DOC,
    FIXTURE_RUSTC_1_101_0_DRV, FIXTURE_RUSTC_1_101_0_MAN, FIXTURE_RUSTC_WRAPPER_1_100_1_DOC,
    FIXTURE_RUSTC_WRAPPER_1_100_1_MAN, FIXTURE_RUSTC_WRAPPER_1_101_0,
    FIXTURE_RUSTC_WRAPPER_1_101_0_DOC, FIXTURE_RUSTC_WRAPPER_1_101_0_MAN, FIXTURE_RUSTFMT_1_101_0,
    FIXTURE_WRAPPER_OF_PINNED_CARGO_1_101_0_DRV, FLOOR_VERSION, RUSTC_1_100_1_IDENTITY,
    RUSTC_1_101_0_IDENTITY, RUSTC_BELOW_FLOOR_IDENTITY, SPOOF_CARGO_1_100_1,
    SPOOF_CLIPPY_1_100_1_DRV, SPOOF_LZBT_SYSTEMD_1_100_1, SPOOF_RUSTC_1_100_1,
    SPOOF_RUSTC_WRAPPER_1_100_1, SPOOF_WRAPPER_OF_1_99_1_CARGO_DRV,
    TRACE_AUDITABLE_CARGO_1_99_1_DRV, TRACE_AUDITABLE_CARGO_BOOTSTRAP_1_99_1_DRV,
    TRACE_CARGO_1_99_1_DRV, TRACE_CARGO_BOOTSTRAP_1_99_1_DRV, TRACE_CLIPPY_1_99_1_DRV,
    TRACE_RUSTC_1_99_1_DRV, TRACE_RUSTC_BOOTSTRAP_1_99_1_DRV,
    TRACE_RUSTC_BOOTSTRAP_WRAPPER_1_99_1_DRV, TRACE_RUSTC_WRAPPER_1_99_1_DRV,
    TRACE_RUSTFMT_1_99_1_DRV, TRACE_TOPLEVEL_DRV, Tool, allowed_set_from_text, check_listing_text,
    classify, drv_graph, drv_refs, fixture_allowed, floor_violations, listing_meets_floor,
    parse_references_graph, read_listing_file, render_references_graph, rustc_identities_in_bytes,
    store_path_is_allowed,
};

fn testdata() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata")
}

fn load(name: &str) -> String {
    let p = testdata().join(name);
    read_listing_file(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn allowed() -> std::collections::HashSet<String> {
    fixture_allowed()
}

#[test]
fn a1_jyzy9hc_three_1_99_1_names_fail_floor() {
    let text = load("a1-jyzy9hc-1.99.1.txt");
    assert!(
        text.contains(A1_RUSTC_1_99_1),
        "fixture must contain exact A1 rustc-1.99.1"
    );
    assert!(
        text.contains(A1_RUSTC_WRAPPER_1_99_1),
        "fixture must contain exact A1 rustc-wrapper-1.99.1"
    );
    assert!(
        text.contains(A1_CARGO_1_99_1),
        "fixture must contain exact A1 cargo-1.99.1"
    );
    let pin = allowed();
    let hits = floor_violations(&text, &pin);
    let tools: Vec<_> = hits.iter().map(|h| h.tool).collect();
    assert!(
        tools.contains(&Tool::Rustc),
        "must fail rustc-1.99.1: {hits:?}"
    );
    assert!(
        tools.contains(&Tool::RustcWrapper),
        "must fail rustc-wrapper-1.99.1: {hits:?}"
    );
    assert!(
        tools.contains(&Tool::Cargo),
        "must fail cargo-1.99.1: {hits:?}"
    );
    assert!(listing_meets_floor(&text, &pin).is_err());
}

#[test]
fn a1_rustc_wrapper_1_99_1_alone_fails_floor() {
    let text = load("a1-rustc-wrapper-1.99.1.txt");
    assert!(
        text.contains(A1_RUSTC_WRAPPER_1_99_1),
        "wrapper dest-test must see the A1 rustc-wrapper-1.99.1 name"
    );
    assert!(
        !text.contains("rustc-1.99.1"),
        "wrapper-only fixture must not also list rustc-1.99.1"
    );
    let pin = allowed();
    let hits = floor_violations(&text, &pin);
    assert_eq!(hits.len(), 1, "only wrapper should fail: {hits:?}");
    assert_eq!(hits[0].tool, Tool::RustcWrapper);
    assert_eq!(hits[0].path, A1_RUSTC_WRAPPER_1_99_1);
    assert!(check_listing_text(&text, &pin).is_err());
}

#[test]
fn a1_rustc_1_99_1_alone_fails_floor() {
    let text = load("a1-rustc-1.99.1.txt");
    assert!(text.contains(A1_RUSTC_1_99_1));
    let hits = floor_violations(&text, &allowed());
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].tool, Tool::Rustc);
    assert_eq!(hits[0].path, A1_RUSTC_1_99_1);
}

#[test]
fn a1_cargo_1_99_1_alone_fails_floor() {
    let text = load("a1-cargo-1.99.1.txt");
    assert!(text.contains(A1_CARGO_1_99_1));
    let hits = floor_violations(&text, &allowed());
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].tool, Tool::Cargo);
    assert_eq!(hits[0].path, A1_CARGO_1_99_1);
}

#[test]
fn floor_1_100_1_rustc_cargo_and_wrapper_fail_below_floor() {
    let text = load("floor-1.100.1.txt");
    let pin = allowed();
    assert!(text.contains("rustc-1.100.1"));
    assert!(text.contains("rustc-wrapper-1.100.1"));
    assert!(text.contains("cargo-1.100.1"));
    assert!(
        listing_meets_floor(&text, &pin).is_err(),
        "fixture 1.100.1 pins are below-floor 1.101.0: {:?}",
        floor_violations(&text, &pin)
    );
}

#[test]
fn floor_1_101_0_rustc_cargo_and_wrapper_pass() {
    let text = load("floor-1.101.0.txt");
    let pin = allowed();
    assert!(text.contains("rustc-1.101.0"));
    assert!(text.contains("rustc-wrapper-1.101.0"));
    assert!(text.contains("cargo-1.101.0"));
    assert!(
        listing_meets_floor(&text, &pin).is_ok(),
        "fixture 1.101.0 pins must pass: {:?}",
        floor_violations(&text, &pin)
    );
}

#[test]
fn floor_rejects_rustc_1_100_1_when_floor_is_1_101_0() {
    assert_eq!(
        FLOOR_VERSION, "1.101.0",
        "floor must be 1.101.0 so rustc-1.100.1 is below-floor"
    );
    let text = load("floor-1.100.1.txt");
    assert!(
        text.contains("rustc-1.100.1"),
        "fixture must contain rustc-1.100.1"
    );
    let pin = allowed_file("allowed-1.101.0.txt");
    let hits = floor_violations(&text, &pin);
    assert!(
        listing_meets_floor(&text, &pin).is_err(),
        "1.100.1 listing must fail when floor is 1.101.0: {hits:?}"
    );
    let tools: Vec<_> = hits.iter().map(|h| h.tool).collect();
    assert!(
        tools.contains(&Tool::Rustc),
        "must reject rustc-1.100.1: {hits:?}"
    );
    assert!(
        tools.contains(&Tool::RustcWrapper),
        "must reject rustc-wrapper-1.100.1: {hits:?}"
    );
    assert!(
        tools.contains(&Tool::Cargo),
        "must reject cargo-1.100.1: {hits:?}"
    );
}

#[test]
fn unrelated_store_paths_are_ignored() {
    let text = load("unrelated.txt");
    let pin = allowed();
    assert!(text.contains("glibc-2.40-66"));
    assert!(text.contains("rustc-src-1.99.1"));
    assert!(text.contains("cargo-audit-0.21.0"));
    assert!(
        listing_meets_floor(&text, &pin).is_ok(),
        "unrelated must be ignored: {:?}",
        floor_violations(&text, &pin)
    );
}

#[test]
fn mixed_1_100_1_with_a1_wrapper_fails_on_wrapper() {
    let text = load("mixed-wrapper-1.99.1.txt");
    let hits = floor_violations(&text, &allowed());
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].tool, Tool::RustcWrapper);
    assert_eq!(hits[0].path, A1_RUSTC_WRAPPER_1_99_1);
}

#[test]
fn why_depends_indent_line_catches_a1_wrapper() {
    let text = load("why-depends-wrapper.txt");
    let hits = floor_violations(&text, &allowed());
    let tools: Vec<_> = hits.iter().map(|h| h.tool).collect();
    assert!(tools.contains(&Tool::RustcWrapper), "{hits:?}");
    assert!(tools.contains(&Tool::Rustc), "{hits:?}");
    assert!(tools.contains(&Tool::Cargo), "{hits:?}");
}

#[test]
fn path_info_json_catches_a1_wrapper() {
    let text = load("path-info-json-wrapper.txt");
    let hits = floor_violations(&text, &allowed());
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].tool, Tool::RustcWrapper);
    assert_eq!(hits[0].path, A1_RUSTC_WRAPPER_1_99_1);
}

#[test]
fn classify_wrapper_before_rustc() {
    let (tool, ver) = classify("rustc-wrapper-1.99.1").expect("wrapper");
    assert_eq!(tool, Tool::RustcWrapper);
    assert_eq!(ver, "1.99.1");
}

#[test]
fn spoof_1_100_1_wrong_hash_fails_identity() {
    let text = load("spoof-1.100.1-wrong-hash.txt");
    assert!(text.contains("rustc-1.100.1"));
    assert!(text.contains("rustc-wrapper-1.100.1"));
    assert!(text.contains("cargo-1.100.1"));
    let pin = allowed();
    let hits = floor_violations(&text, &pin);
    assert_eq!(hits.len(), 3, "wrong hashes must fail identity: {hits:?}");
    let paths: Vec<_> = hits.iter().map(|h| h.path.as_str()).collect();
    assert!(paths.contains(&SPOOF_RUSTC_1_100_1), "{hits:?}");
    assert!(paths.contains(&SPOOF_RUSTC_WRAPPER_1_100_1), "{hits:?}");
    assert!(paths.contains(&SPOOF_CARGO_1_100_1), "{hits:?}");
    assert!(listing_meets_floor(&text, &pin).is_err());
}

#[test]
fn store_path_identity_rejects_1_99_1_and_spoof_hash() {
    let pin = allowed();
    assert!(store_path_is_allowed(FIXTURE_RUSTC_1_101_0, &pin));
    assert!(!store_path_is_allowed(FIXTURE_RUSTC_1_100_1, &pin));
    assert!(!store_path_is_allowed(A1_RUSTC_1_99_1, &pin));
    assert!(!store_path_is_allowed(A1_CARGO_1_99_1, &pin));
    assert!(!store_path_is_allowed(A1_RUSTC_WRAPPER_1_99_1, &pin));
    assert!(!store_path_is_allowed(SPOOF_RUSTC_1_100_1, &pin));
}

#[test]
fn prefix_pin_nested_bin_listing_passes_floor() {
    let text = load("prefix-pin-1.101.0.txt");
    assert!(text.contains(&format!("{FIXTURE_RUSTC_1_101_0}/bin/rustc")));
    assert!(text.contains(&format!("{FIXTURE_RUSTC_WRAPPER_1_101_0}/bin/rustc")));
    assert!(text.contains(&format!("{FIXTURE_CARGO_1_101_0}/bin/cargo")));
    let pin = allowed();
    assert!(
        listing_meets_floor(&text, &pin).is_ok(),
        "nested /bin under fixture pins must pass: {:?}",
        floor_violations(&text, &pin)
    );
}

// Build-time .drv graph and clippy/rustfmt/auditable-cargo floor.

fn allowed_file(name: &str) -> std::collections::HashSet<String> {
    allowed_set_from_text(&load(name))
}

#[test]
fn clippy_1_99_1_basename_is_flagged() {
    let (tool, ver) = classify("clippy-1.99.1").expect("clippy-1.99.1 must be classified");
    assert_eq!(tool, Tool::Clippy);
    assert_eq!(ver, "1.99.1");
}

#[test]
fn rustfmt_1_99_1_basename_is_flagged() {
    let (tool, ver) = classify("rustfmt-1.99.1").expect("rustfmt-1.99.1 must be classified");
    assert_eq!(tool, Tool::Rustfmt);
    assert_eq!(ver, "1.99.1");
}

#[test]
fn auditable_cargo_1_99_1_basename_is_flagged_as_auditable_cargo() {
    let (tool, ver) =
        classify("auditable-cargo-1.99.1").expect("auditable-cargo-1.99.1 must be classified");
    assert_eq!(tool, Tool::AuditableCargo);
    assert_eq!(ver, "1.99.1");
}

#[test]
fn bootstrap_1_99_1_toolchain_basenames_are_flagged() {
    for (name, want) in [
        ("rustc-bootstrap-1.99.1", Tool::Rustc),
        ("rustc-bootstrap-wrapper-1.99.1", Tool::RustcWrapper),
        ("cargo-bootstrap-1.99.1", Tool::Cargo),
        ("auditable-cargo-bootstrap-1.99.1", Tool::AuditableCargo),
    ] {
        let (tool, ver) = classify(name).unwrap_or_else(|| panic!("{name} must be classified"));
        assert_eq!(tool, want, "{name}");
        assert_eq!(ver, "1.99.1", "{name}");
    }
}

#[test]
fn drv_suffix_is_not_part_of_reported_version() {
    for (name, want) in [
        ("rustc-1.99.1.drv", Tool::Rustc),
        ("clippy-1.99.1.drv", Tool::Clippy),
        ("rustfmt-1.99.1.drv", Tool::Rustfmt),
        ("auditable-cargo-1.99.1.drv", Tool::AuditableCargo),
    ] {
        let (tool, ver) = classify(name).unwrap_or_else(|| panic!("{name} must be classified"));
        assert_eq!(tool, want, "{name}");
        assert_eq!(ver, "1.99.1", "{name}");
    }
}

#[test]
fn cargo_auditable_tool_and_unrelated_names_are_ignored() {
    for name in [
        "cargo-auditable-0.7.7",
        "cargo-auditable-bootstrap-0.7.7",
        "cargo-auditable-0.7.7.drv",
        "clippy-driver",
        "rustfmt-src-1.99.1",
        "rust-1.99.1-x86_64-unknown-linux-gnu.tar.gz.drv",
    ] {
        assert_eq!(classify(name), None, "{name}");
    }
}

#[test]
fn new_tools_1_99_1_listing_fails_floor() {
    let text = load("tools-1.99.1.txt");
    let hits = floor_violations(&text, &allowed_file("allowed-1.101.0.txt"));
    let tools: Vec<_> = hits.iter().map(|h| h.tool).collect();
    assert_eq!(hits.len(), 3, "{hits:?}");
    assert!(tools.contains(&Tool::Clippy), "{hits:?}");
    assert!(tools.contains(&Tool::Rustfmt), "{hits:?}");
    assert!(tools.contains(&Tool::AuditableCargo), "{hits:?}");
    let paths: Vec<_> = hits.iter().map(|h| h.path.as_str()).collect();
    assert!(paths.contains(&FAKE_CLIPPY_1_99_1), "{hits:?}");
    assert!(paths.contains(&FAKE_RUSTFMT_1_99_1), "{hits:?}");
    assert!(paths.contains(&FAKE_AUDITABLE_CARGO_1_99_1), "{hits:?}");
}

#[test]
fn pinned_clippy_rustfmt_auditable_cargo_1_101_0_pass_identity() {
    let text = load("tools-1.101.0.txt");
    let pin = allowed_file("allowed-1.101.0.txt");
    assert!(pin.contains(FIXTURE_CLIPPY_1_101_0));
    assert!(pin.contains(FIXTURE_RUSTFMT_1_101_0));
    assert!(pin.contains(FIXTURE_AUDITABLE_CARGO_1_101_0));
    assert!(
        listing_meets_floor(&text, &pin).is_ok(),
        "{:?}",
        floor_violations(&text, &pin)
    );
    assert!(
        listing_meets_floor(&format!("{FAKE_CLIPPY_1_99_1}\n"), &pin).is_err(),
        "clippy-1.99.1 is not a pin"
    );
}

#[test]
fn below_floor_binaries_are_classified() {
    for (name, want, ver) in [
        ("lzbt-systemd-1.98.1", Tool::LzbtSystemd, "1.98.1"),
        ("nanoda_bin-1.94.0", Tool::NanodaBin, "1.94.0"),
        ("con-ron-1.94.0", Tool::ConRon, "1.94.0"),
        ("leantar-1.96.0", Tool::Leantar, "1.96.0"),
        ("lzbt-systemd-1.100.1", Tool::LzbtSystemd, "1.100.1"),
        ("lzbt-systemd-1.98.1.drv", Tool::LzbtSystemd, "1.98.1"),
        ("nanoda_bin-1.94.0.drv", Tool::NanodaBin, "1.94.0"),
        ("con-ron-1.94.0.drv", Tool::ConRon, "1.94.0"),
        ("leantar-1.96.0.drv", Tool::Leantar, "1.96.0"),
    ] {
        let (tool, got) = classify(name).unwrap_or_else(|| panic!("{name} must be classified"));
        assert_eq!(tool, want, "{name}");
        assert_eq!(got, ver, "{name}");
    }
}

#[test]
fn rust_analyzer_rustc_demangler_and_rustfilt_are_ignored() {
    for name in [
        "rust-analyzer-1.94.0",
        "rustc-demangler-0.1.24",
        "rustfilt-0.2.1",
    ] {
        assert_eq!(classify(name), None, "{name}");
    }
}

#[test]
fn below_floor_four_listing_fails_floor() {
    let text = load("below-floor-four.txt");
    assert!(
        text.contains(FAKE_LZBT_SYSTEMD_1_98_1),
        "fixture must contain exact lzbt-systemd-1.98.1"
    );
    assert!(
        text.contains(FAKE_NANODA_BIN_1_94_0),
        "fixture must contain exact nanoda_bin-1.94.0"
    );
    assert!(
        text.contains(FAKE_CON_RON_1_94_0),
        "fixture must contain exact con-ron-1.94.0"
    );
    assert!(
        text.contains(FAKE_LEANTAR_1_96_0),
        "fixture must contain exact leantar-1.96.0"
    );
    let pin = allowed_file("allowed-lzbt-systemd-1.100.1.txt");
    let hits = floor_violations(&text, &pin);
    assert_eq!(hits.len(), 4, "{hits:?}");
    let tools: Vec<_> = hits.iter().map(|h| h.tool).collect();
    assert!(tools.contains(&Tool::LzbtSystemd), "{hits:?}");
    assert!(tools.contains(&Tool::NanodaBin), "{hits:?}");
    assert!(tools.contains(&Tool::ConRon), "{hits:?}");
    assert!(tools.contains(&Tool::Leantar), "{hits:?}");
    let paths: Vec<_> = hits.iter().map(|h| h.path.as_str()).collect();
    assert!(paths.contains(&FAKE_LZBT_SYSTEMD_1_98_1), "{hits:?}");
    assert!(paths.contains(&FAKE_NANODA_BIN_1_94_0), "{hits:?}");
    assert!(paths.contains(&FAKE_CON_RON_1_94_0), "{hits:?}");
    assert!(paths.contains(&FAKE_LEANTAR_1_96_0), "{hits:?}");
    assert!(listing_meets_floor(&text, &pin).is_err());
}

#[test]
fn below_floor_names_absent_listing_passes_floor() {
    let text = load("below-floor-absent.txt");
    assert!(
        !text.contains("lzbt-systemd"),
        "absent listing must not name lzbt-systemd"
    );
    assert!(
        !text.contains("nanoda_bin"),
        "absent listing must not name nanoda_bin"
    );
    assert!(
        !text.contains("con-ron"),
        "absent listing must not name con-ron"
    );
    assert!(
        !text.contains("leantar-"),
        "absent listing must not name leantar"
    );
    assert!(text.contains("lean-4.36.0"), "{text}");
    assert!(text.contains("lake-4.36.0"), "{text}");
    assert!(text.contains("leanc-4.36.0"), "{text}");
    assert!(text.contains("leanmake-4.36.0"), "{text}");
    let pin = allowed_file("allowed-lzbt-systemd-1.100.1.txt");
    assert!(
        listing_meets_floor(&text, &pin).is_ok(),
        "listing without the four names must pass: {:?}",
        floor_violations(&text, &pin)
    );
}

#[test]
fn lzbt_systemd_1_100_1_only_listing_passes_floor() {
    let text = load("lzbt-systemd-1.100.1.txt");
    assert!(
        text.contains(FIXTURE_LZBT_SYSTEMD_1_100_1),
        "fixture must contain exact lzbt-systemd-1.100.1 pin"
    );
    assert!(
        !text.contains("lzbt-systemd-1.98.1"),
        "1.100.1-only listing must not include 1.98.1"
    );
    assert!(!text.contains("nanoda_bin"), "{text}");
    assert!(!text.contains("con-ron"), "{text}");
    assert!(!text.contains("leantar-"), "{text}");
    let pin = allowed_file("allowed-lzbt-systemd-1.100.1.txt");
    assert!(pin.contains(FIXTURE_LZBT_SYSTEMD_1_100_1));
    assert!(
        listing_meets_floor(&text, &pin).is_ok(),
        "1.100.1 lzbt-systemd pin must pass: {:?}",
        floor_violations(&text, &pin)
    );
}

#[test]
fn spoof_lzbt_systemd_1_100_1_wrong_hash_fails_identity() {
    let pin = allowed_file("allowed-lzbt-systemd-1.100.1.txt");
    let text = format!("{SPOOF_LZBT_SYSTEMD_1_100_1}\n");
    let hits = floor_violations(&text, &pin);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].tool, Tool::LzbtSystemd);
    assert_eq!(hits[0].path, SPOOF_LZBT_SYSTEMD_1_100_1);
    assert_eq!(hits[0].version, "1.100.1");
    assert!(listing_meets_floor(&text, &pin).is_err());
}

#[test]
fn build_graph_with_1_99_1_drvs_fails_floor() {
    let text = load("drv-graph-1.99.1.txt");
    assert!(text.contains(TRACE_TOPLEVEL_DRV));
    let hits = floor_violations(&text, &allowed_file("allowed-graph-1.101.0.txt"));
    let paths: Vec<_> = hits.iter().map(|h| h.path.as_str()).collect();
    for want in [
        TRACE_RUSTC_1_99_1_DRV,
        TRACE_RUSTC_WRAPPER_1_99_1_DRV,
        TRACE_CARGO_1_99_1_DRV,
        TRACE_CLIPPY_1_99_1_DRV,
        TRACE_RUSTFMT_1_99_1_DRV,
        TRACE_AUDITABLE_CARGO_1_99_1_DRV,
        TRACE_RUSTC_BOOTSTRAP_1_99_1_DRV,
        TRACE_RUSTC_BOOTSTRAP_WRAPPER_1_99_1_DRV,
        TRACE_CARGO_BOOTSTRAP_1_99_1_DRV,
        TRACE_AUDITABLE_CARGO_BOOTSTRAP_1_99_1_DRV,
    ] {
        assert!(paths.contains(&want), "{want} must fail: {hits:?}");
    }
    assert!(
        hits.iter()
            .all(|h| h.version == "1.99.1" || h.version == "1.99.1-src.tar.gz"),
        "every build-graph hit is 1.99.1 without .drv: {hits:?}"
    );
    // 15 toolchain drvs plus the rustc-1.99.1-src.tar.gz source FOD. The
    // rust-1.99.1 dist tarball name is not a tool prefix.
    assert_eq!(hits.len(), 16, "{hits:?}");
}

#[test]
fn build_graph_of_pinned_drvs_passes_floor() {
    let text = load("drv-graph-1.101.0.txt");
    let pin = allowed_file("allowed-graph-1.101.0.txt");
    assert!(pin.contains(FIXTURE_RUSTC_1_101_0_DRV));
    assert!(pin.contains(FIXTURE_CLIPPY_1_101_0_DRV));
    assert!(pin.contains(FIXTURE_AUDITABLE_CARGO_1_101_0_DRV));
    assert!(pin.contains(FIXTURE_CARGO_BOOTSTRAP_1_101_0_DRV));
    assert!(
        listing_meets_floor(&text, &pin).is_ok(),
        "{:?}",
        floor_violations(&text, &pin)
    );
}

#[test]
fn build_graph_1_100_1_drv_with_unpinned_hash_fails_identity() {
    let pin = allowed_file("allowed-graph-1.101.0.txt");
    let text = format!("{SPOOF_CLIPPY_1_100_1_DRV}\n\n0\n");
    let hits = floor_violations(&text, &pin);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].tool, Tool::Clippy);
    assert_eq!(hits[0].path, SPOOF_CLIPPY_1_100_1_DRV);
}

#[test]
fn references_graph_parses_export_references_graph_format() {
    let text = load("drv-graph-wrapper-pinned.txt");
    let g = parse_references_graph(&text).expect("exportReferencesGraph format");
    assert_eq!(g.len(), 4, "{g:?}");
    let refs = g
        .get(FIXTURE_WRAPPER_OF_PINNED_CARGO_1_101_0_DRV)
        .expect("wrapper entry");
    assert!(refs.contains(&FIXTURE_CARGO_1_101_0_DRV), "{refs:?}");
}

#[test]
fn references_graph_rejects_a_plain_listing() {
    assert!(parse_references_graph(&load("floor-1.100.1.txt")).is_none());
    assert!(parse_references_graph(&load("why-depends-wrapper.txt")).is_none());
}

#[test]
fn auditable_cargo_wrapper_of_pinned_cargo_passes_build_graph() {
    let text = load("drv-graph-wrapper-pinned.txt");
    let pin = allowed_file("allowed-graph-1.101.0.txt");
    assert!(!pin.contains(FIXTURE_WRAPPER_OF_PINNED_CARGO_1_101_0_DRV));
    assert!(pin.contains(FIXTURE_CARGO_1_101_0_DRV));
    assert!(
        listing_meets_floor(&text, &pin).is_ok(),
        "a wrapper whose every toolchain input is pinned passes: {:?}",
        floor_violations(&text, &pin)
    );
}

#[test]
fn auditable_cargo_wrapper_of_1_99_1_cargo_fails_build_graph() {
    let text = load("drv-graph-wrapper-1.99.1.txt");
    let hits = floor_violations(&text, &allowed_file("allowed-graph-1.101.0.txt"));
    let paths: Vec<_> = hits.iter().map(|h| h.path.as_str()).collect();
    assert!(
        paths.contains(&SPOOF_WRAPPER_OF_1_99_1_CARGO_DRV),
        "{hits:?}"
    );
    assert!(paths.contains(&FAKE_CARGO_1_99_1_DRV), "{hits:?}");
    assert_eq!(hits.len(), 2, "{hits:?}");
}

#[test]
fn auditable_cargo_wrapper_is_not_exempt_in_a_plain_listing() {
    let pin = allowed_file("allowed-graph-1.101.0.txt");
    let text =
        format!("{FIXTURE_WRAPPER_OF_PINNED_CARGO_1_101_0_DRV}\n{FIXTURE_CARGO_1_101_0_DRV}\n");
    let hits = floor_violations(&text, &pin);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].path, FIXTURE_WRAPPER_OF_PINNED_CARGO_1_101_0_DRV);
}

// Build-time .drv graph walked from the .drv files themselves (the ELF
// is the builder; the toplevel .drv closure is in its sandbox).

const LIBRSVG_DRV: &str = "/nix/store/oooooooooooooooooooooooooooooooo-librsvg-2.63.4.drv";
const TOP_DRV: &str = "/nix/store/xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-nixos-system-surmount-1-27.05.20261214.f56b719.drv";
const PIN_WRAPPER_DRV: &str =
    "/nix/store/xq58d0dg0lxf9mj9602nlrid62g27k4h-rustc-wrapper-1.100.1.drv";
const PIN_RUSTC_DRV: &str = "/nix/store/kad7s2r639gq19xl2acjlb3whag6d6cv-rustc-1.100.1.drv";
const PIN_BOOTSTRAP_DRV: &str =
    "/nix/store/q3c5br1z7733gb67g07rs4alxfy89x59-rustc-bootstrap-1.100.1.drv";

fn aterm(inputs: &[&str]) -> String {
    let ins: Vec<String> = inputs
        .iter()
        .map(|p| format!("(\"{p}\",[\"out\"])"))
        .collect();
    format!(
        "Derive([(\"out\",\"/nix/store/oooooooooooooooooooooooooooooooo-out\",\"\",\"\")],[{}],[],\"x86_64-linux\",\"b\",[],[])",
        ins.join(",")
    )
}

fn fake_store() -> std::collections::HashMap<String, String> {
    std::collections::HashMap::from([
        (TOP_DRV.to_string(), aterm(&[LIBRSVG_DRV])),
        (LIBRSVG_DRV.to_string(), load("librsvg-1.99.1-drv.txt")),
        (
            TRACE_AUDITABLE_CARGO_1_99_1_DRV.to_string(),
            aterm(&[TRACE_CARGO_1_99_1_DRV]),
        ),
        (TRACE_CARGO_1_99_1_DRV.to_string(), aterm(&[])),
        (PIN_WRAPPER_DRV.to_string(), aterm(&[PIN_RUSTC_DRV])),
        (PIN_RUSTC_DRV.to_string(), aterm(&[PIN_BOOTSTRAP_DRV])),
        (PIN_BOOTSTRAP_DRV.to_string(), aterm(&[])),
    ])
}

fn reader(
    store: std::collections::HashMap<String, String>,
) -> impl FnMut(&str) -> Result<String, surmount_rustc_floor_check::FloorError> {
    move |p: &str| {
        store
            .get(p)
            .cloned()
            .ok_or_else(|| surmount_rustc_floor_check::FloorError {
                message: format!("missing {p}"),
                exit_code: 1,
            })
    }
}

#[test]
fn drv_refs_reads_input_drvs_from_aterm() {
    let text = load("librsvg-1.99.1-drv.txt");
    let refs = drv_refs(&text);
    assert_eq!(
        refs,
        vec![
            TRACE_AUDITABLE_CARGO_1_99_1_DRV,
            PIN_WRAPPER_DRV,
            PIN_RUSTC_DRV
        ],
        "inputDrvs, then .drv input srcs, each once; outputs and plain srcs are not refs"
    );
}

#[test]
fn drv_graph_walks_input_drvs_transitively() {
    let nodes = drv_graph(&[TOP_DRV.to_string()], reader(fake_store())).unwrap();
    let paths: Vec<_> = nodes.iter().map(|n| n.path.as_str()).collect();
    for want in [
        TOP_DRV,
        LIBRSVG_DRV,
        TRACE_AUDITABLE_CARGO_1_99_1_DRV,
        TRACE_CARGO_1_99_1_DRV,
        PIN_WRAPPER_DRV,
        PIN_RUSTC_DRV,
        PIN_BOOTSTRAP_DRV,
    ] {
        assert!(paths.contains(&want), "{want}: {paths:?}");
    }
    assert_eq!(nodes.len(), 7, "each .drv once: {paths:?}");
    assert_eq!(nodes[0].path, TOP_DRV);
    assert_eq!(nodes[0].refs, vec![LIBRSVG_DRV.to_string()]);
}

#[test]
fn drv_graph_missing_drv_is_an_error() {
    let mut store = fake_store();
    store.remove(TRACE_CARGO_1_99_1_DRV);
    let err = drv_graph(&[TOP_DRV.to_string()], reader(store)).unwrap_err();
    assert!(
        err.message.contains(TRACE_CARGO_1_99_1_DRV),
        "{}",
        err.message
    );
}

#[test]
fn rendered_drv_graph_of_1_99_1_toplevel_fails_floor() {
    let top = drv_graph(&[TOP_DRV.to_string()], reader(fake_store())).unwrap();
    let pinned = drv_graph(&[PIN_WRAPPER_DRV.to_string()], reader(fake_store())).unwrap();
    let text = render_references_graph(&top);
    let allowed = allowed_set_from_text(&render_references_graph(&pinned));
    assert!(allowed.contains(PIN_BOOTSTRAP_DRV), "{allowed:?}");
    let hits = floor_violations(&text, &allowed);
    let paths: Vec<_> = hits.iter().map(|h| h.path.as_str()).collect();
    assert_eq!(
        paths,
        vec![TRACE_AUDITABLE_CARGO_1_99_1_DRV, TRACE_CARGO_1_99_1_DRV],
        "{hits:?}"
    );
}

#[test]
fn rendered_drv_graph_of_pinned_toolchain_passes_floor() {
    let pinned = drv_graph(&[PIN_WRAPPER_DRV.to_string()], reader(fake_store())).unwrap();
    let text = render_references_graph(&pinned);
    assert!(parse_references_graph(&text).is_some(), "{text}");
    let allowed = allowed_set_from_text(&text);
    assert!(listing_meets_floor(&text, &allowed).is_ok());
}

#[test]
fn rendered_drv_graph_round_trips_through_the_parser() {
    let nodes = vec![
        DrvNode {
            path: PIN_WRAPPER_DRV.to_string(),
            refs: vec![PIN_RUSTC_DRV.to_string()],
        },
        DrvNode {
            path: PIN_RUSTC_DRV.to_string(),
            refs: vec![],
        },
    ];
    let text = render_references_graph(&nodes);
    let g = parse_references_graph(&text).expect("graph");
    assert_eq!(g.get(PIN_WRAPPER_DRV), Some(&vec![PIN_RUSTC_DRV]));
    assert_eq!(g.get(PIN_RUSTC_DRV), Some(&vec![]));
}

// Toolchain multi-output 1.101.0 vs compiled-app provenance.

#[test]
fn classify_rustc_1_100_1_doc_and_man_as_rustc() {
    let (tool, ver) = classify("rustc-1.100.1-doc").expect("doc");
    assert_eq!(tool, Tool::Rustc);
    assert_eq!(ver, "1.100.1-doc");
    let (tool, ver) = classify("rustc-1.100.1-man").expect("man");
    assert_eq!(tool, Tool::Rustc);
    assert_eq!(ver, "1.100.1-man");
    let (tool, ver) = classify("rustc-wrapper-1.100.1-doc").expect("wrapper-doc");
    assert_eq!(tool, Tool::RustcWrapper);
    assert_eq!(ver, "1.100.1-doc");
}

#[test]
fn classify_lzbt_systemd_1_2_0_as_compiled_app_version() {
    let (tool, ver) = classify("lzbt-systemd-1.2.0").expect("lzbt-systemd-1.2.0");
    assert_eq!(tool, Tool::LzbtSystemd);
    assert_eq!(ver, "1.2.0");
}

#[test]
fn rustc_1_100_1_doc_fails_floor() {
    let text = load("rustc-1.100.1-doc.txt");
    assert!(
        text.contains(FIXTURE_RUSTC_1_100_1_DOC),
        "fixture must contain rustc-1.100.1-doc"
    );
    let pin = allowed();
    assert!(
        listing_meets_floor(&text, &pin).is_err(),
        "rustc-1.100.1-doc is below-floor 1.101.0: {:?}",
        floor_violations(&text, &pin)
    );
}

#[test]
fn rustc_1_100_1_man_fails_floor() {
    let text = load("rustc-1.100.1-man.txt");
    assert!(
        text.contains(FIXTURE_RUSTC_1_100_1_MAN),
        "fixture must contain rustc-1.100.1-man"
    );
    let pin = allowed();
    assert!(
        listing_meets_floor(&text, &pin).is_err(),
        "rustc-1.100.1-man is below-floor 1.101.0: {:?}",
        floor_violations(&text, &pin)
    );
}

#[test]
fn rustc_1_101_0_doc_passes_floor() {
    let text = load("rustc-1.101.0-doc.txt");
    assert!(
        text.contains(FIXTURE_RUSTC_1_101_0_DOC),
        "fixture must contain rustc-1.101.0-doc"
    );
    let pin = allowed();
    assert!(
        listing_meets_floor(&text, &pin).is_ok(),
        "rustc-1.101.0-doc must pass: {:?}",
        floor_violations(&text, &pin)
    );
}

#[test]
fn rustc_1_101_0_man_passes_floor() {
    let text = load("rustc-1.101.0-man.txt");
    assert!(
        text.contains(FIXTURE_RUSTC_1_101_0_MAN),
        "fixture must contain rustc-1.101.0-man"
    );
    let pin = allowed();
    assert!(
        listing_meets_floor(&text, &pin).is_ok(),
        "rustc-1.101.0-man must pass: {:?}",
        floor_violations(&text, &pin)
    );
}

#[test]
fn rustc_wrapper_1_100_1_doc_and_man_fail_floor() {
    let pin = allowed();
    let text =
        format!("{FIXTURE_RUSTC_WRAPPER_1_100_1_DOC}\n{FIXTURE_RUSTC_WRAPPER_1_100_1_MAN}\n");
    assert!(
        listing_meets_floor(&text, &pin).is_err(),
        "rustc-wrapper-1.100.1-doc and -man are below-floor 1.101.0: {:?}",
        floor_violations(&text, &pin)
    );
}

#[test]
fn rustc_wrapper_1_101_0_doc_and_man_pass_floor() {
    let pin = allowed();
    let text =
        format!("{FIXTURE_RUSTC_WRAPPER_1_101_0_DOC}\n{FIXTURE_RUSTC_WRAPPER_1_101_0_MAN}\n");
    assert!(
        listing_meets_floor(&text, &pin).is_ok(),
        "rustc-wrapper-1.101.0-doc and -man must pass: {:?}",
        floor_violations(&text, &pin)
    );
}

#[test]
fn rustc_1_99_1_doc_fails_floor() {
    let text = load("rustc-1.99.1-doc.txt");
    assert!(
        text.contains(FAKE_RUSTC_1_99_1_DOC),
        "fixture must contain rustc-1.99.1-doc"
    );
    let pin = allowed();
    let hits = floor_violations(&text, &pin);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].tool, Tool::Rustc);
    assert_eq!(hits[0].path, FAKE_RUSTC_1_99_1_DOC);
    assert_eq!(hits[0].version, "1.99.1-doc");
    assert!(listing_meets_floor(&text, &pin).is_err());
}

#[test]
fn lzbt_systemd_1_2_0_built_with_1_100_1_fails_floor() {
    let text = load("lzbt-systemd-1.2.0-graph-1.100.1.txt");
    assert!(
        text.contains(FIXTURE_LZBT_SYSTEMD_1_2_0),
        "fixture must contain lzbt-systemd-1.2.0"
    );
    assert!(
        text.contains(FIXTURE_RUSTC_1_100_1),
        "graph must name rustc-1.100.1 as an edge of that app"
    );
    let pin = allowed();
    assert!(
        listing_meets_floor(&text, &pin).is_err(),
        "lzbt-systemd-1.2.0 with rustc 1.100.1 provenance is below-floor 1.101.0: {:?}",
        floor_violations(&text, &pin)
    );
}

#[test]
fn lzbt_systemd_1_2_0_built_with_1_101_0_passes_floor() {
    let text = load("lzbt-systemd-1.2.0-graph-1.101.0.txt");
    assert!(
        text.contains(FIXTURE_LZBT_SYSTEMD_1_2_0),
        "fixture must contain lzbt-systemd-1.2.0"
    );
    assert!(
        text.contains(FIXTURE_RUSTC_1_101_0),
        "graph must name the pinned rustc-1.101.0 as an edge of that app"
    );
    let g = parse_references_graph(&text).expect("app provenance graph");
    let refs = g
        .get(FIXTURE_LZBT_SYSTEMD_1_2_0)
        .expect("lzbt-systemd-1.2.0 node");
    assert!(
        refs.contains(&FIXTURE_RUSTC_1_101_0),
        "provenance is the app's rustc edge, not a sibling: {refs:?}"
    );
    let pin = allowed();
    assert!(
        listing_meets_floor(&text, &pin).is_ok(),
        "lzbt-systemd-1.2.0 with rustc 1.101.0 provenance must pass: {:?}",
        floor_violations(&text, &pin)
    );
}

#[test]
fn lzbt_systemd_1_2_0_built_with_below_floor_fails_floor() {
    let text = load("lzbt-systemd-1.2.0-graph-1.99.1.txt");
    assert!(text.contains(FIXTURE_LZBT_SYSTEMD_1_2_0));
    assert!(text.contains(A1_RUSTC_1_99_1));
    assert!(
        text.contains(FIXTURE_RUSTC_1_100_1),
        "listing also has rustc-1.100.1 as a sibling; that must not pass the app"
    );
    let g = parse_references_graph(&text).expect("app provenance graph");
    let refs = g
        .get(FIXTURE_LZBT_SYSTEMD_1_2_0)
        .expect("lzbt-systemd-1.2.0 node");
    assert!(
        refs.contains(&A1_RUSTC_1_99_1),
        "app edge is rustc-1.99.1: {refs:?}"
    );
    assert!(
        !refs.contains(&FIXTURE_RUSTC_1_100_1),
        "app must not reference the sibling rustc-1.100.1: {refs:?}"
    );
    let pin = allowed();
    let hits = floor_violations(&text, &pin);
    let paths: Vec<_> = hits.iter().map(|h| h.path.as_str()).collect();
    assert!(
        paths.contains(&FIXTURE_LZBT_SYSTEMD_1_2_0),
        "lzbt-systemd-1.2.0 built with rustc below 1.100.1 must fail: {hits:?}"
    );
    assert!(listing_meets_floor(&text, &pin).is_err());
}

#[test]
fn sibling_rustc_1_100_1_in_a_plain_listing_does_not_pass_lzbt_1_2_0() {
    let text = load("lzbt-systemd-1.2.0-sibling-1.100.1.txt");
    assert!(text.contains(FIXTURE_LZBT_SYSTEMD_1_2_0));
    assert!(text.contains(FIXTURE_RUSTC_1_100_1));
    assert!(
        parse_references_graph(&text).is_none(),
        "plain listing is not a provenance graph"
    );
    let pin = allowed();
    let hits = floor_violations(&text, &pin);
    let paths: Vec<_> = hits.iter().map(|h| h.path.as_str()).collect();
    assert!(
        paths.contains(&FIXTURE_LZBT_SYSTEMD_1_2_0),
        "a sibling rustc-1.100.1 must not prove the app: {hits:?}"
    );
}

#[test]
fn rustc_identities_in_bytes_finds_1_100_1_commit() {
    let bytes = std::fs::read(testdata().join("lzbt-systemd-1.2.0-rustc-1.100.1.bin"))
        .expect("1.100.1 identity fixture");
    let ids = rustc_identities_in_bytes(&bytes);
    assert_eq!(ids, vec![RUSTC_1_100_1_IDENTITY.to_string()]);
}

#[test]
fn rustc_identities_in_bytes_finds_below_floor_commit() {
    let bytes = std::fs::read(testdata().join("lzbt-systemd-1.2.0-below-floor.bin"))
        .expect("below-floor identity fixture");
    let ids = rustc_identities_in_bytes(&bytes);
    assert_eq!(ids, vec![RUSTC_BELOW_FLOOR_IDENTITY.to_string()]);
    assert_ne!(ids[0], RUSTC_1_100_1_IDENTITY);
    assert_ne!(ids[0], RUSTC_1_101_0_IDENTITY);
}

#[test]
fn rustc_identities_in_bytes_finds_1_101_0_commit() {
    let bytes = std::fs::read(testdata().join("lzbt-systemd-1.2.0-rustc-1.101.0.bin"))
        .expect("1.101.0 identity fixture");
    let ids = rustc_identities_in_bytes(&bytes);
    assert_eq!(ids, vec![RUSTC_1_101_0_IDENTITY.to_string()]);
}
