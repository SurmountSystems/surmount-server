//! Named contract: public GET `/login` HTML omits allowlist env names,
//! runbook paths, and unfinished-work notes. Finding 4.
//!
//! `render_login_page` lives in the binary module `pages` (`src/main.rs`),
//! not on the library crate. This dest target slices that renderer and the
//! public login copy helper from `src/pages.rs` so the named test exists
//! under `tests/`. Rendered HTML of the same contract is
//! `login_html_omits_internal_ops_and_allowlist_env` in `pages.rs` `mod tests`.

fn pages_src() -> &'static str {
    include_str!("../src/pages.rs")
}

/// Body of `sig` through the next top-level `fn ` / `pub fn ` / `#[cfg(test)]`.
fn function_slice<'a>(src: &'a str, sig: &str) -> &'a str {
    let start = src
        .find(sig)
        .unwrap_or_else(|| panic!("pages.rs must contain {sig}"));
    let rest = &src[start..];
    let mut cut = rest.len();
    for marker in ["\nfn ", "\npub fn ", "\n#[cfg(test)]"] {
        if let Some(i) = rest[sig.len()..].find(marker) {
            let at = sig.len() + i;
            if at < cut {
                cut = at;
            }
        }
    }
    &rest[..cut]
}

const BANNED: &[&str] = &[
    "SURMOUNT_NOSTR_ALLOWLIST",
    "SURMOUNT_NOSTR_ALLOWLIST_FILE",
    "SURMOUNT_AUTH_MODE",
    "SURMOUNT_SESSION_SECRET",
    "docs/OPS.md",
    "docs/SECURITY.md",
    "Open residual",
    "do not invent here",
    "key-loss recovery",
    "durable session store",
    "first-operator bootstrap",
    "bootstrap UX",
    "just dev",
    "Q-AUTH-1",
    "Scaffold:",
];

#[test]
fn login_html_omits_internal_ops_and_allowlist_env() {
    let src = pages_src();
    let login = function_slice(src, "pub fn render_login_page");
    assert!(
        login.contains("pub fn render_login_page"),
        "must slice the login renderer"
    );
    for banned in BANNED {
        assert!(
            !login.contains(banned),
            "render_login_page must omit {banned}"
        );
    }
    assert!(
        !login.contains("auth_system_detail("),
        "public login must not inject System env residual via auth_system_detail"
    );

    // Login-only copy helper, when present, must stay free of the same leaks.
    // Gated System copy (`auth_system_detail`) may still name env vars.
    if src.contains("fn auth_login_copy") {
        let copy = function_slice(src, "fn auth_login_copy");
        for banned in BANNED {
            assert!(!copy.contains(banned), "auth_login_copy must omit {banned}");
        }
    }
}
