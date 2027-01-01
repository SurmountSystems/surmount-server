//! `splora-web` fetchCargoVendor `cargoHash` must match vendor unique
//! remaining vendor-staging `got` for pin 79e0cae. Fail closed if
//! specified is still the leftover 3081120 hash that vended leptos
//! 0.8.23 while frontend/web toml/lock require leptos =0.8.20.
//!
//! Unique remaining this dest-contract would have caught (quoted vendor
//! prefetch of horizon tree at /tmp/hb1-splora-leptos-prefetch, EXIT=1):
//!
//! ```text
//! error: hash mismatch in fixed-output derivation '/nix/store/1jywxa1byq666nx7j35dlw9ckx7n2bh6-splora-web-0.1.0-vendor-staging.drv':
//!          specified: sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=
//!             got:    sha256-gHq5auhUfJUR/7mt8j7Gx6cQ+hdD9SkI+Bw0otW4Qw0=
//! error: Cannot build '/nix/store/yihjsb0nq2iwrh8rld80kpxwzq4raxpm-splora-web-0.1.0-vendor.drv'.
//!        Reason: 1 dependency failed.
//! ```
//!
//! Leftover sha256-KFOoKBGDxrrdfweDhVbhTzuptzRRMKIZQhUl9wwMRHc= reused a
//! vendor-staging Cargo.lock with leptos 0.8.23 (651 packages). That is
//! not the 79e0cae frontend/web lock (leptos 0.8.20, 400 packages).
//! Dependents of a failed root are not extra roots. Do not invent a hash.
//! Do not edit the Splora git tree. Do not set `require-sigs` false.
//! Do not wrap `pkgs.openssh`. Do not use flake ref
//! `path:/mnt/hdd/projects/server`.

const PIN: &str = include_str!("../../../nix/packages/splora-web.nix");

const UNIQUE_REMAINING: &str = concat!(
    "hash mismatch in fixed-output derivation ",
    "'/nix/store/1jywxa1byq666nx7j35dlw9ckx7n2bh6-splora-web-0.1.0-vendor-staging.drv'"
);

const STALE_SPECIFIED: &str = "sha256-KFOoKBGDxrrdfweDhVbhTzuptzRRMKIZQhUl9wwMRHc=";
const QUOTED_GOT: &str = "sha256-gHq5auhUfJUR/7mt8j7Gx6cQ+hdD9SkI+Bw0otW4Qw0=";

#[test]
fn splora_web_cargo_hash_matches_quoted_vendor_staging_got() {
    assert_eq!(
        UNIQUE_REMAINING,
        concat!(
            "hash mismatch in fixed-output derivation ",
            "'/nix/store/1jywxa1byq666nx7j35dlw9ckx7n2bh6-splora-web-0.1.0-vendor-staging.drv'"
        )
    );
    assert_eq!(
        STALE_SPECIFIED,
        "sha256-KFOoKBGDxrrdfweDhVbhTzuptzRRMKIZQhUl9wwMRHc="
    );
    assert_eq!(
        QUOTED_GOT,
        "sha256-gHq5auhUfJUR/7mt8j7Gx6cQ+hdD9SkI+Bw0otW4Qw0="
    );

    let stale_assignment = format!("cargoHash = \"{STALE_SPECIFIED}\";");
    let got_assignment = format!("cargoHash = \"{QUOTED_GOT}\";");

    assert!(
        !PIN.contains(&stale_assignment),
        "splora-web cargoHash must not still specify {STALE_SPECIFIED} while unique remaining got is {QUOTED_GOT}; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        PIN.contains(&got_assignment),
        "splora-web cargoHash must be the quoted vendor-staging got {QUOTED_GOT}; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !PIN.contains("lib.fakeHash"),
        "splora-web cargoHash must not stay lib.fakeHash after prefetch; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !PIN.contains("require-sigs"),
        "do not set require-sigs false as the product fix: {PIN}"
    );
    assert!(
        !PIN.contains("pkgs.openssh"),
        "do not wrap pkgs.openssh: {PIN}"
    );
    assert!(
        !PIN.contains("path:/mnt/hdd/projects/server"),
        "forbidden vendor checkout flake ref path:/mnt/hdd/projects/server"
    );
}
