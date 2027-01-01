//! Every workspace `Cargo.lock` git source must carry `branch=` so Nix
//! `fetchGit` does not probe HEAD. Do not drop a `[patch.crates-io]` git
//! source to silence a HEAD-ref warning.
//!
//! On 2026-12-10 the rustls, ctutils, rustls-webpki and webpki-root-certs
//! git patches left the lock because crates.io publishes releases at or
//! above each advisory floor (see the root Cargo.toml). Those crates must
//! now come from the registry, not from a git branch.
//!
//! Unique remaining this dest-contract would have caught (quoted vendor
//! EXIT=0 logs that still printed the Operator paste):
//! `warning: could not read HEAD ref from repo at 'https://github.com/rustls/webpki-roots', using 'master'`
//!
//! Do not expand to other warnings in the same transcript. Do not vendor
//! those git trees into this repo.

const LOCK: &str = include_str!("../../../Cargo.lock");

const UNIQUE_REMAINING: &str = concat!(
    "warning: could not read HEAD ref from repo at ",
    "'https://github.com/rustls/webpki-roots', using 'master'"
);

/// Crate name and the lowest registry version that clears its advisory.
const REGISTRY_FLOORS: [(&str, &str); 4] = [
    ("rustls", "0.23.46"),
    ("ctutils", "0.4.4"),
    ("rustls-webpki", "0.103.16"),
    ("webpki-root-certs", "1.0.10"),
];

const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";

fn version_tuple(v: &str) -> Vec<u64> {
    v.split(['.', '-'])
        .take(3)
        .map(|p| p.parse::<u64>().expect("numeric version part"))
        .collect()
}

#[test]
fn cargo_lock_git_sources_include_branch() {
    for line in LOCK.lines() {
        let t = line.trim();
        if !t.starts_with("source = \"git+") {
            continue;
        }
        assert!(
            t.contains("branch="),
            "Cargo.lock git source must contain branch= so Nix fetchGit does not probe HEAD; unique remaining {UNIQUE_REMAINING}: {t}"
        );
        // Cargo encodes the locked commit as the URL fragment when toml
        // uses branch=. Crane passes that fragment to fetchGit as rev.
        let rev = t.rsplit('#').next().unwrap_or("").trim_end_matches('"');
        assert!(
            rev.len() == 40 && rev.chars().all(|c| c.is_ascii_hexdigit()),
            "Cargo.lock git source must keep a locked 40-hex rev fragment: {t}"
        );
    }
}

#[test]
fn former_git_patch_crates_come_from_registry_at_or_above_advisory_floor() {
    let blocks: Vec<&str> = LOCK.split("[[package]]").collect();
    for (name, floor) in REGISTRY_FLOORS {
        let needle = format!("\nname = \"{name}\"\n");
        let matching: Vec<&&str> = blocks.iter().filter(|b| b.contains(&needle)).collect();
        assert!(!matching.is_empty(), "Cargo.lock must still contain {name}");
        for block in matching {
            let version = block
                .lines()
                .find_map(|l| l.strip_prefix("version = \""))
                .map(|v| v.trim_end_matches('"'))
                .expect("version line");
            assert!(
                block.contains(&format!("source = \"{CRATES_IO}\"")),
                "{name} {version} must come from crates.io, not a git patch"
            );
            assert!(
                version_tuple(version) >= version_tuple(floor),
                "{name} {version} is below advisory floor {floor}"
            );
        }
    }
}
