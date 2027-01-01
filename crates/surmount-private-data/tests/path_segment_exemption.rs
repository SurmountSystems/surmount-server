//! Dest-contracts: high-entropy skip is per path segment, not slash count.
//!
//! Synthetic values only. Hits print class + path, not the payload.

use std::fs;
use std::path::PathBuf;

use surmount_private_data::{Gate, Hit, format_hit, scan_named};

fn crate_testdata() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("testdata")
}

fn load(name: &str) -> (String, Vec<u8>) {
    let p = crate_testdata().join(name);
    let bytes = fs::read(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()));
    (name.to_string(), bytes)
}

fn classes(hits: &[Hit]) -> Vec<&str> {
    hits.iter().map(|h| h.class).collect()
}

/// 56 mixed-case base64-shaped bytes with digits. Two halves so this dest-test
/// source is not itself a 56-byte high-entropy blob.
fn synth_56() -> String {
    let a = "nQ8vL2wK9sR4tY7uI0oP3aZ6bX1c";
    let b = "V5dN8mJ2hG4fD7sAq9WxZq81mXk0";
    format!("{a}{b}")
}

fn synth_40_hex() -> &'static str {
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
}

fn assert_real_fixtures_still_match() {
    let (name, bytes) = load("bad-high-entropy.txt");
    let hits = scan_named(&name, &bytes, Gate::Paths);
    assert!(classes(&hits).contains(&"high-entropy-blob"), "{hits:?}");
    let rendered = hits.iter().map(format_hit).collect::<Vec<_>>().join("\n");
    assert!(
        !rendered.contains("nQ8vL2wK9sR4tY7uI0oP3aZ6bX1cV5dN8mJ2hG4fD7sAq9Wx"),
        "{rendered}"
    );

    let (name, bytes) = load("bad-token-aws-secret.txt");
    let hits = scan_named(&name, &bytes, Gate::Paths);
    assert!(
        classes(&hits).contains(&"aws-secret-access-key-shape"),
        "{hits:?}"
    );

    let assign = "password = \"Zq81mXk0Pw\"\n";
    let hits = scan_named("note.txt", assign.as_bytes(), Gate::Paths);
    assert!(classes(&hits).contains(&"secret-assignment"), "{hits:?}");
}

#[test]
fn ordinary_unix_path_segments_are_not_high_entropy() {
    let maildir = "\"/var/lib/surmount/import/maildir/1042/1042/Maildir\"";
    let hits = scan_named("note.txt", maildir.as_bytes(), Gate::Paths);
    assert!(
        !classes(&hits).contains(&"high-entropy-blob"),
        "ordinary Unix path segments are not a secret: {hits:?}"
    );
    assert_real_fixtures_still_match();
}

#[test]
fn github_blob_url_with_ordinary_segments_is_not_high_entropy() {
    let blob = "https://github.com/NixOS/nixpkgs/blob/2786a2a72088ecf32aea5b3ec52099e6a7cff78f/pkgs/development/libraries/glibc/common.nix";
    let hits = scan_named("nix/glibc-2.44-overlay.nix", blob.as_bytes(), Gate::Paths);
    assert!(
        !classes(&hits).contains(&"high-entropy-blob"),
        "GitHub blob URL with ordinary path segments is not a secret: {hits:?}"
    );
    assert_real_fixtures_still_match();
}

#[test]
fn unix_path_with_secret_shaped_segment_is_high_entropy() {
    let blob = synth_56();
    let path = format!("\"/run/secrets/svc/{blob}\"");
    let hits = scan_named("note.txt", path.as_bytes(), Gate::Paths);
    assert!(
        classes(&hits).contains(&"high-entropy-blob"),
        "secret-shaped Unix path segment must match: {hits:?}"
    );
    assert_real_fixtures_still_match();
}

#[test]
fn github_raw_url_with_secret_shaped_segment_is_high_entropy() {
    let blob = synth_56();
    let rev = synth_40_hex();
    let url = format!("\"https://github.com/o/r/raw/{rev}/{blob}\"");
    let hits = scan_named("note.txt", url.as_bytes(), Gate::Paths);
    assert!(
        classes(&hits).contains(&"high-entropy-blob"),
        "secret-shaped GitHub URL segment after the rev must match: {hits:?}"
    );
    assert_real_fixtures_still_match();
}
