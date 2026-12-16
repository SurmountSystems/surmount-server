//! Dest-tests: A1 1.99.1 paths fail identity; fixture 1.100.1 pins pass.
//! A rustc-1.100.1 name with a different store hash than the pin also fails.

use std::path::PathBuf;

use surmount_rustc_floor_check::{
    A1_CARGO_1_99_1, A1_RUSTC_1_99_1, A1_RUSTC_WRAPPER_1_99_1, FIXTURE_CARGO_1_100_1,
    FIXTURE_RUSTC_1_100_1, FIXTURE_RUSTC_WRAPPER_1_100_1, SPOOF_CARGO_1_100_1, SPOOF_RUSTC_1_100_1,
    SPOOF_RUSTC_WRAPPER_1_100_1, Tool, check_listing_text, classify, fixture_allowed,
    floor_violations, listing_meets_floor, read_listing_file, store_path_is_allowed,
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
fn floor_1_100_1_rustc_cargo_and_wrapper_pass() {
    let text = load("floor-1.100.1.txt");
    let pin = allowed();
    assert!(text.contains("rustc-1.100.1"));
    assert!(text.contains("rustc-wrapper-1.100.1"));
    assert!(text.contains("cargo-1.100.1"));
    assert!(
        listing_meets_floor(&text, &pin).is_ok(),
        "fixture 1.100.1 pins must pass: {:?}",
        floor_violations(&text, &pin)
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
    assert!(store_path_is_allowed(FIXTURE_RUSTC_1_100_1, &pin));
    assert!(!store_path_is_allowed(A1_RUSTC_1_99_1, &pin));
    assert!(!store_path_is_allowed(A1_CARGO_1_99_1, &pin));
    assert!(!store_path_is_allowed(A1_RUSTC_WRAPPER_1_99_1, &pin));
    assert!(!store_path_is_allowed(SPOOF_RUSTC_1_100_1, &pin));
}

#[test]
fn prefix_pin_nested_bin_listing_passes_floor() {
    let text = load("prefix-pin-1.100.1.txt");
    assert!(text.contains(&format!("{FIXTURE_RUSTC_1_100_1}/bin/rustc")));
    assert!(text.contains(&format!("{FIXTURE_RUSTC_WRAPPER_1_100_1}/bin/rustc")));
    assert!(text.contains(&format!("{FIXTURE_CARGO_1_100_1}/bin/cargo")));
    let pin = allowed();
    assert!(
        listing_meets_floor(&text, &pin).is_ok(),
        "nested /bin under fixture pins must pass: {:?}",
        floor_violations(&text, &pin)
    );
}
