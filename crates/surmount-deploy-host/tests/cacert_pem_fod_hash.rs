//! Extra-disk `cacert.pem` FOD specified hash must match unique remaining
//! recapture `got`. Fail closed if specified is still the stale pin while
//! unique remaining is the quoted `got`.
//!
//! Unique remaining this dest-contract would have caught (quoted extra-disk
//! recapture START=`2026-12-08T19:19:58Z` END=`2026-12-08T21:55:02Z` EXIT=1):
//!
//! ```text
//! error: hash mismatch in fixed-output derivation '/nix/store/0a79i15jb4jl7gmyz7131q3mnn7jzndd-cacert.pem.drv':
//!          specified: sha256-QnwGQhZ2Gh5yqLMPDZVNCMtuRDWoIJH7hlr9IMhJcoU=
//!             got:    sha256-41alIZ8jTaZLhYmUfjpvHtn8CQY1jI01TYBL88D/LxI=
//! ```
//!
//! Dependents of a failed root (`nss-cacert-3.131.1`, `etc`, perl
//! Mozilla-CA, `nixos-system-mail-vps`, activatable) are not extra roots.
//! Do not invent a hash. Pin specified to the quoted recapture `got`.
//! Do not set `require-sigs` false. Do not wrap `pkgs.openssh`. Do not
//! use flake ref `path:/mnt/hdd/projects/server`.

const PIN: &str = include_str!("../../../nix/overlays.nix");

const UNIQUE_REMAINING: &str = concat!(
    "hash mismatch in fixed-output derivation ",
    "'/nix/store/0a79i15jb4jl7gmyz7131q3mnn7jzndd-cacert.pem.drv'"
);

const STALE_SPECIFIED: &str = "sha256-QnwGQhZ2Gh5yqLMPDZVNCMtuRDWoIJH7hlr9IMhJcoU=";
const STALE_SPECIFIED_NIX32: &str = "11bj97421zashvxr28586m26xjq89nahs3xkm1r1w6kn2r10cz22";
const QUOTED_GOT: &str = "sha256-41alIZ8jTaZLhYmUfjpvHtn8CQY1jI01TYBL88D/LxI=";

#[test]
fn cacert_pem_fod_specified_hash_matches_quoted_recapture_got() {
    assert_eq!(
        UNIQUE_REMAINING,
        concat!(
            "hash mismatch in fixed-output derivation ",
            "'/nix/store/0a79i15jb4jl7gmyz7131q3mnn7jzndd-cacert.pem.drv'"
        )
    );
    assert_eq!(
        STALE_SPECIFIED,
        "sha256-QnwGQhZ2Gh5yqLMPDZVNCMtuRDWoIJH7hlr9IMhJcoU="
    );
    assert_eq!(
        STALE_SPECIFIED_NIX32,
        "11bj97421zashvxr28586m26xjq89nahs3xkm1r1w6kn2r10cz22"
    );
    assert_eq!(
        QUOTED_GOT,
        "sha256-41alIZ8jTaZLhYmUfjpvHtn8CQY1jI01TYBL88D/LxI="
    );

    let stale_sri_assignment = format!("sha256 = \"{STALE_SPECIFIED}\";");
    let stale_nix32_assignment = format!("sha256 = \"{STALE_SPECIFIED_NIX32}\";");
    let got_assignment = format!("sha256 = \"{QUOTED_GOT}\";");

    assert!(
        !PIN.contains(&stale_sri_assignment) && !PIN.contains(&stale_nix32_assignment),
        "cacert.pem FOD specified hash must not still specify {STALE_SPECIFIED} while unique remaining got is {QUOTED_GOT}; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        PIN.contains(&got_assignment),
        "cacert.pem fetchurl sha256 must be the quoted extra-disk recapture got {QUOTED_GOT}; unique remaining {UNIQUE_REMAINING}"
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
