//! Post-switch smoke generation pointer.
//!
//! Production resolves `/run/current-system`, then
//! `/nix/var/nix/profiles/system`. Hermetic cargo tests set
//! `SURMOUNT_SMOKE_CURRENT_SYSTEM` to a fixture path and must not read
//! the live host generation.

use std::env;
use std::fs;
use std::process::Command;

pub const DEFAULT_CURRENT_SYSTEM: &str = "/run/current-system";
pub const DEFAULT_SYSTEM_PROFILE: &str = "/nix/var/nix/profiles/system";
pub const CURRENT_SYSTEM_ENV: &str = "SURMOUNT_SMOKE_CURRENT_SYSTEM";

fn env_nonempty(key: &str) -> Option<String> {
    env::var(key).ok().filter(|s| !s.is_empty())
}

/// Paths to resolve with `readlink -f`.
///
/// When `SURMOUNT_SMOKE_CURRENT_SYSTEM` is set, that fixture is the only
/// candidate. Smoke does not fall back to the live host generation.
pub fn generation_candidates() -> Vec<String> {
    if let Some(path) = env_nonempty(CURRENT_SYSTEM_ENV) {
        return vec![path];
    }
    vec![
        DEFAULT_CURRENT_SYSTEM.to_string(),
        DEFAULT_SYSTEM_PROFILE.to_string(),
    ]
}

fn readlink_f(readlink: &str, path: &str) -> Option<String> {
    let out = Command::new(readlink).args(["-f", path]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

/// Canonicalize a fixture path after `readlink -f` fails.
///
/// Live host defaults are never canonicalized here. A hermetic test that
/// injects a missing fixture must not pass on a developer NixOS
/// `/run/current-system`.
fn canonicalize_fixture(path: &str) -> Option<String> {
    if path == DEFAULT_CURRENT_SYSTEM || path == DEFAULT_SYSTEM_PROFILE {
        return None;
    }
    let p = fs::canonicalize(path).ok()?;
    let s = p.to_string_lossy().trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

pub fn resolve_one(readlink: &str, path: &str) -> Option<String> {
    if let Some(s) = readlink_f(readlink, path) {
        return Some(s);
    }
    canonicalize_fixture(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn production_candidates_are_live_host_paths() {
        assert!(
            env_nonempty(CURRENT_SYSTEM_ENV).is_none(),
            "{CURRENT_SYSTEM_ENV} must not be set in the cargo-test process; fixtures go on the smoke child via Command.env"
        );
        assert_eq!(
            generation_candidates(),
            vec![
                DEFAULT_CURRENT_SYSTEM.to_string(),
                DEFAULT_SYSTEM_PROFILE.to_string(),
            ]
        );
    }

    #[test]
    fn live_host_defaults_are_not_canonicalized_after_readlink_fail() {
        assert!(canonicalize_fixture(DEFAULT_CURRENT_SYSTEM).is_none());
        assert!(canonicalize_fixture(DEFAULT_SYSTEM_PROFILE).is_none());
    }

    #[test]
    fn missing_fixture_does_not_resolve() {
        assert!(canonicalize_fixture("/no/such/surmount-smoke-generation").is_none());
        assert!(resolve_one("readlink", "/no/such/surmount-smoke-generation").is_none());
    }
}
