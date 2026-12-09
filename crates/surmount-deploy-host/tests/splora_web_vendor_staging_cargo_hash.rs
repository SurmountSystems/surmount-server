//! `splora-web` fetchCargoVendor `cargoHash` must match extra-disk unique
//! remaining vendor-staging `got`. Fail closed if specified is still the
//! stale pin while unique remaining is the quoted `got`.
//!
//! Unique remaining this dest-contract would have caught (quoted extra-disk
//! recapture START=`2026-12-08T18:18:47Z` END=`2026-12-08T18:21:35Z` EXIT=1):
//!
//! ```text
//! error: hash mismatch in fixed-output derivation '/nix/store/3rj0v8afx6spnpgyi6s83a13y92h166x-splora-web-0.1.0-vendor-staging.drv':
//!          specified: sha256-q/rqgB0undzxBu+Mpxi5tKPcqMoZjtHj5w6wwc7taiA=
//!             got:    sha256-KFOoKBGDxrrdfweDhVbhTzuptzRRMKIZQhUl9wwMRHc=
//! error: Cannot build '/nix/store/w93gza3gkyk3s3205ghg8212xgd7qn6s-splora-web-0.1.0-vendor.drv'.
//!        Reason: 1 dependency failed.
//! ```
//!
//! Dependents of a failed root are not extra roots. Do not invent a hash.
//! Do not edit the Splora git tree. Splora flake url stays 3081120 unless
//! the pin site already names another rev. Do not set `require-sigs` false.
//! Do not wrap `pkgs.openssh`. Do not use flake ref
//! `path:/mnt/hdd/projects/server`.

const PIN: &str = include_str!("../../../nix/packages/splora-web.nix");

const UNIQUE_REMAINING: &str = concat!(
    "hash mismatch in fixed-output derivation ",
    "'/nix/store/3rj0v8afx6spnpgyi6s83a13y92h166x-splora-web-0.1.0-vendor-staging.drv'"
);

const STALE_SPECIFIED: &str = "sha256-q/rqgB0undzxBu+Mpxi5tKPcqMoZjtHj5w6wwc7taiA=";
const QUOTED_GOT: &str = "sha256-KFOoKBGDxrrdfweDhVbhTzuptzRRMKIZQhUl9wwMRHc=";

#[test]
fn splora_web_cargo_hash_matches_quoted_vendor_staging_got() {
    assert_eq!(
        UNIQUE_REMAINING,
        concat!(
            "hash mismatch in fixed-output derivation ",
            "'/nix/store/3rj0v8afx6spnpgyi6s83a13y92h166x-splora-web-0.1.0-vendor-staging.drv'"
        )
    );
    assert_eq!(
        STALE_SPECIFIED,
        "sha256-q/rqgB0undzxBu+Mpxi5tKPcqMoZjtHj5w6wwc7taiA="
    );
    assert_eq!(
        QUOTED_GOT,
        "sha256-KFOoKBGDxrrdfweDhVbhTzuptzRRMKIZQhUl9wwMRHc="
    );

    let stale_assignment = format!("cargoHash = \"{STALE_SPECIFIED}\";");
    let got_assignment = format!("cargoHash = \"{QUOTED_GOT}\";");

    assert!(
        !PIN.contains(&stale_assignment),
        "splora-web cargoHash must not still specify {STALE_SPECIFIED} while unique remaining got is {QUOTED_GOT}; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        PIN.contains(&got_assignment),
        "splora-web cargoHash must be the quoted extra-disk vendor-staging got {QUOTED_GOT}; unique remaining {UNIQUE_REMAINING}"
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
        "forbidden extra-disk checkout flake ref path:/mnt/hdd/projects/server"
    );
}
