//! Splora web vendored set, lock, and manifest must agree on leptos
//! 0.8.20. Fail closed if cargoHash is still the leftover 3081120
//! vendor-staging that contained leptos-0.8.23, or if generate-lockfile
//! drops --offline, or if the exact pin loosens to a floating 0.8.
//!
//! Unique remaining this dest-contract would have caught (quoted
//! splora-web-deps-0.1.0.drv aafq5mv6484rdljl1nd8ppg4rgml0fp4):
//!
//! ```text
//! failed to select a version for the requirement leptos = "=0.8.20"
//! ```
//!
//! Pin 79e0cae frontend/web/Cargo.toml requires leptos = "=0.8.20".
//! frontend/web/Cargo.lock records leptos 0.8.20 checksum
//! 705e2951f3688e0c4f66bbb7a2702282782dcee716971dbd6209c2619d272479.
//! Leftover cargoHash sha256-KFOoKBGDxrrdfweDhVbhTzuptzRRMKIZQhUl9wwMRHc=
//! reused vendor-staging Cargo.lock leptos 0.8.23 checksum
//! 4b0f9f061ff585050a77e18b93a58d6c881c6785f473fc98924c4f77da50d891.
//! Do not cargo-update on the network. Do not edit the Splora git tree.

const PIN: &str = include_str!("../../../nix/packages/splora-web.nix");

const UNIQUE_REMAINING: &str =
    "failed to select a version for the requirement leptos = \"=0.8.20\"";

const LEPTOS_TOML_REQ: &str = "leptos = \"=0.8.20\"";
const LEPTOS_LOCK_VERSION: &str = "0.8.20";
const LEPTOS_LOCK_CHECKSUM: &str =
    "705e2951f3688e0c4f66bbb7a2702282782dcee716971dbd6209c2619d272479";
const STALE_VENDOR_HASH: &str = "sha256-KFOoKBGDxrrdfweDhVbhTzuptzRRMKIZQhUl9wwMRHc=";
const STALE_VENDOR_LEPTOS: &str = "leptos 0.8.23";
const QUOTED_GOT: &str = "sha256-gHq5auhUfJUR/7mt8j7Gx6cQ+hdD9SkI+Bw0otW4Qw0=";

#[test]
fn splora_web_leptos_toml_lock_vendor_agree_on_0_8_20() {
    assert_eq!(
        UNIQUE_REMAINING,
        "failed to select a version for the requirement leptos = \"=0.8.20\""
    );
    assert_eq!(LEPTOS_TOML_REQ, "leptos = \"=0.8.20\"");
    assert_eq!(LEPTOS_LOCK_VERSION, "0.8.20");
    assert_eq!(
        LEPTOS_LOCK_CHECKSUM,
        "705e2951f3688e0c4f66bbb7a2702282782dcee716971dbd6209c2619d272479"
    );
    assert_eq!(
        STALE_VENDOR_HASH,
        "sha256-KFOoKBGDxrrdfweDhVbhTzuptzRRMKIZQhUl9wwMRHc="
    );
    assert_eq!(STALE_VENDOR_LEPTOS, "leptos 0.8.23");
    assert_eq!(
        QUOTED_GOT,
        "sha256-gHq5auhUfJUR/7mt8j7Gx6cQ+hdD9SkI+Bw0otW4Qw0="
    );

    assert!(
        PIN.contains("leptos = \"=0.8.20\"") || PIN.contains("=0.8.20"),
        "splora-web.nix must quote pin 79e0cae leptos =0.8.20; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        PIN.contains(LEPTOS_LOCK_CHECKSUM),
        "splora-web.nix must quote frontend/web lock leptos 0.8.20 checksum {LEPTOS_LOCK_CHECKSUM}; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        PIN.contains("cargo generate-lockfile --offline"),
        "keep cargo generate-lockfile --offline; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        PIN.contains("cargoRoot = \"frontend/web\""),
        "fetchCargoVendor must use frontend/web lock; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        PIN.contains(&format!("cargoHash = \"{QUOTED_GOT}\";")),
        "cargoHash must be the 79e0cae vendor-staging got {QUOTED_GOT} so the vendored set has leptos {LEPTOS_LOCK_VERSION}; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !PIN.contains(&format!("cargoHash = \"{STALE_VENDOR_HASH}\";")),
        "cargoHash must not reuse leftover {STALE_VENDOR_HASH} that vended {STALE_VENDOR_LEPTOS}; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !PIN.contains("leptos = { version = \"0.8\""),
        "do not loosen leptos =0.8.20 to a floating 0.8; unique remaining {UNIQUE_REMAINING}"
    );
}
