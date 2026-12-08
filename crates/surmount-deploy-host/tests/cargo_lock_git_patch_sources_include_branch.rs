//! Workspace `Cargo.lock` git patch sources must carry `branch=` so Nix
//! `fetchGit` does not probe HEAD. Keep the four current revs. Do not drop
//! `[patch.crates-io]` git sources to silence a HEAD-ref warning.
//!
//! Unique remaining this dest-contract would have caught (quoted extra-disk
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

struct GitPatchSource {
    url: &'static str,
    rev: &'static str,
}

const SOURCES: [GitPatchSource; 4] = [
    GitPatchSource {
        url: "https://github.com/rustls/rustls",
        rev: "f04804fa13341a9b1dc02b5d1dd8a746f2c4b7fb",
    },
    GitPatchSource {
        url: "https://github.com/RustCrypto/utils",
        rev: "88d6e90d4cfd2fc3333d00e13c99241507d2138f",
    },
    GitPatchSource {
        url: "https://github.com/rustls/webpki",
        rev: "8ecdcc76f56b68fda67a6adf7976f5eed5006a4c",
    },
    GitPatchSource {
        url: "https://github.com/rustls/webpki-roots",
        rev: "7ebfa0b377fd0c7e0a2848f9d9b2867a4c2198cf",
    },
];

fn assert_git_source_has_branch_and_rev(lock: &str, url: &str, rev: &str) {
    let mut n = 0usize;
    for line in lock.lines() {
        let t = line.trim();
        // Match the git URL as a source identity, not a prefix. `rustls/webpki`
        // must not match `rustls/webpki-roots`.
        let git_src = format!("git+{url}?");
        if !(t.starts_with("source = \"git+") && t.contains(&git_src)) {
            continue;
        }
        n += 1;
        assert!(
            t.contains("branch="),
            "Cargo.lock source for {url} must contain branch= so Nix fetchGit does not probe HEAD; unique remaining {UNIQUE_REMAINING}: {t}"
        );
        // Cargo encodes the locked commit as the URL fragment when toml uses
        // branch= (it forbids branch+rev on one git table). Crane still passes
        // that fragment to fetchGit as rev.
        assert!(
            t.contains(rev),
            "Cargo.lock source for {url} must keep locked rev {rev}; unique remaining {UNIQUE_REMAINING}: {t}"
        );
    }
    assert!(
        n > 0,
        "Cargo.lock must still have git source {url}; do not drop [patch.crates-io] git sources; unique remaining {UNIQUE_REMAINING}"
    );
}

#[test]
fn cargo_lock_git_patch_sources_include_branch_and_keep_revs() {
    for src in SOURCES {
        assert_git_source_has_branch_and_rev(LOCK, src.url, src.rev);
    }
}
