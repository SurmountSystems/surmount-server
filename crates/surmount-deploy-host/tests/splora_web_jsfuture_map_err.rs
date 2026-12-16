//! Pin 79e0cae frontend/web/src/browser.rs leaves JsFuture::await
//! map_err closures untyped. rustc 1.100.1 fails the trunk drv:
//!
//! ```text
//! error[E0282]: type annotations needed
//!    --> src/browser.rs:125:19
//! ```
//!
//! Unique remaining of
//! `/nix/store/56996fnw0dh9300mhls6pfb732fcq6j0-splora-web-trunk-0.1.0.drv`.
//! The trunk-only preConfigure must substitute
//! `|_: wasm_bindgen::JsValue|` after `.await`. Do not edit the Splora
//! git tree. Do not loosen `--offline` / `--locked`.

const PIN: &str = include_str!("../../../nix/packages/splora-web.nix");

const UNIQUE_REMAINING: &str = "error[E0282]: type annotations needed";
const SITE: &str = "src/browser.rs:125";
const UNTYPED: &str = "map_err(|_| ClientError::MissingSigner)";
const TYPED: &str = "|_: wasm_bindgen::JsValue| ClientError::MissingSigner";
const SUBSTITUTE: &str = "substituteInPlace frontend/web/src/browser.rs";
const STALE_GONE: &str = "Overlay browser patches are gone";

#[test]
fn splora_web_jsfuture_await_map_err_is_annotated() {
    assert_eq!(UNIQUE_REMAINING, "error[E0282]: type annotations needed");
    assert_eq!(SITE, "src/browser.rs:125");
    assert!(
        PIN.contains("E0282"),
        "splora-web.nix must quote rustc E0282; unique remaining {UNIQUE_REMAINING} at {SITE}"
    );
    assert!(
        PIN.contains(SITE),
        "splora-web.nix must quote {SITE}; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        PIN.contains(SUBSTITUTE),
        "trunk preConfigure must {SUBSTITUTE}; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        PIN.contains(UNTYPED),
        "substitute must target untyped {UNTYPED}; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        PIN.contains(TYPED),
        "substitute must write {TYPED}; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !PIN.contains(STALE_GONE),
        "pin 79e0cae is not 3081120; do not leave {STALE_GONE} without the E0282 substitute"
    );
}
