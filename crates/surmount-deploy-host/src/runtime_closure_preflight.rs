//! Runtime-closure preflight for dest `just deploy surmount-2`.
//!
//! Runs `nix-store -qR` on the rooted dest toplevel. Matching is in Rust
//! after stripping `/nix/store/<32-char-hash>-`. There is no python3Minimal
//! exception. Dry-run and deploy share one call site next to
//! `bootloader_preflight` and `nix_mount_preflight`.

use crate::deploy_pipeline::{Exec, Target, checked, sh_quote};
use crate::error::ToolError;

/// Named unit-test fixture: ghc letters sit in the 32-char hash, package is zlib-1.4.
pub const HASH_GHC_ZLIB_FIXTURE: &str = "/nix/store/n3r5plqb277wkn1nc7lgc1ghswmxjghc-zlib-1.4";

const PASS_LINE: &str =
    "runtime-closure-preflight: dest toplevel closure has no python3, ghc, or desktop names";

const REMEDIATION: &str = "dest dest-eval dest tests/runtime-headless-zero.nix";

/// Remaining package name after `/nix/store/<32-char-hash>-`.
pub fn package_name_after_hash(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("/nix/store/")?;
    if rest.len() < 33 {
        return None;
    }
    let (hash, after) = rest.split_at(32);
    if !hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'z')) {
        return None;
    }
    after.strip_prefix('-').filter(|name| !name.is_empty())
}

fn forbidden_reason(pkg: &str) -> Option<&'static str> {
    if pkg.contains("python3") {
        return Some("python3");
    }
    if pkg.contains("-ghc-") || pkg == "ghc" || pkg.starts_with("ghc-") || pkg.contains("ghc") {
        return Some("ghc");
    }
    if pkg.contains("haskell") {
        return Some("haskell");
    }
    if pkg.contains("shared-mime-info") {
        return Some("shared-mime-info");
    }
    if pkg.contains("desktop-file-utils") {
        return Some("desktop-file-utils");
    }
    if pkg.contains("hicolor-icon-theme") {
        return Some("hicolor-icon-theme");
    }
    if pkg.contains("sound-theme-freedesktop") {
        return Some("sound-theme-freedesktop");
    }
    if pkg.contains("xdg-desktop-portal") {
        return Some("xdg-desktop-portal");
    }
    if pkg.contains("wayland") {
        return Some("wayland");
    }
    if pkg.contains("gtk") {
        return Some("gtk");
    }
    None
}

/// Match `nix-store -qR` lines. Strip the store hash before matching.
pub fn evaluate_runtime_closure_qr(qr: &str) -> Result<String, ToolError> {
    for line in qr.lines() {
        let path = line.trim();
        if path.is_empty() {
            continue;
        }
        let Some(pkg) = package_name_after_hash(path) else {
            continue;
        };
        if let Some(reason) = forbidden_reason(pkg) {
            return Err(ToolError::fail(format!(
                "runtime-closure-preflight: dest toplevel closure contains {path} ({reason}). {REMEDIATION}"
            )));
        }
    }
    Ok(format!("{PASS_LINE}\n"))
}

/// Same preflight for dry-run and deploy. No `DeployMode` branch.
pub fn runtime_closure_preflight(
    exec: &mut dyn Exec,
    target: &Target,
    toplevel_root: &str,
) -> Result<(), ToolError> {
    let script = format!("nix-store -qR {tl}\n", tl = sh_quote(toplevel_root));
    let out = checked(exec, &target.bash(&script), "runtime closure preflight")?;
    let msg = evaluate_runtime_closure_qr(&out)?;
    if msg.ends_with('\n') {
        print!("{msg}");
    } else {
        println!("{msg}");
    }
    Ok(())
}
