//! git-bolt a0e48ca APIs used by the verifier and named tests.
//!
//! Symbols: `chain::Verifier`, `refs::verify_repository`,
//! `tag::verify_tag_named`, `pins::verify_pins`.

use crate::base32;
use crate::policy::bolt_pin_matches;
use crate::protocol::{GIT_BOLT_PIN, ZERO_OID};
use git_bolt::chain::{Stamp, Verifier};
use git_bolt::digest::Scope;
use git_bolt::git::{GitOid, GitRepo};
use git_bolt::pins::{self, Lockfile, Policy, Remotes};
use git_bolt::refs::{self, Options};
use git_bolt::tag::{self, TagRules};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApiTouch {
    pub stamp: Stamp,
    pub refs_ok: bool,
    pub tag_missing: bool,
    pub pins_ok: bool,
}

/// Open `repo_dir`, then call the four a0e48ca APIs.
pub fn call_a0e48ca_apis(repo_dir: &Path) -> Result<ApiTouch, String> {
    let mut repo = GitRepo::open(Some(repo_dir))?;
    let head = repo.rev_parse("HEAD")?;
    let stamp = {
        let mut verifier = Verifier::new(&mut repo, true);
        verifier.commit(&head).map_err(|e| e.message)?.stamp
    };
    let refs_ok = refs::verify_repository(
        &mut repo,
        Options {
            read_only: true,
            signatures: false,
            allow_shallow: true,
            old_stamps: false,
            v5: None,
        },
    )
    .is_ok();
    let tag_missing = tag::verify_tag_named(
        &mut repo,
        "no-such-surmount-git-bolt-tag",
        TagRules {
            signature: false,
            scope: Scope::Tree,
            stamp: false,
        },
        true,
    )
    .is_err();
    let policy = Policy {
        ignore_unlisted: true,
        ..Policy::default()
    };
    let pins_ok = pins::verify_pins(
        repo_dir,
        &policy,
        &Lockfile::new(),
        &Remotes::default(),
        None,
    )
    .is_ok();
    Ok(ApiTouch {
        stamp,
        refs_ok,
        tag_missing,
        pins_ok,
    })
}

pub fn stamp_is_complete(stamp: Stamp) -> bool {
    stamp == Stamp::Verified
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntroducedWalk {
    pub commits: Vec<String>,
    pub canonical_digest: String,
    pub new_oid: String,
}

/// Open `repo_dir` and walk `old_oid..new_oid`. Every newly introduced commit
/// must have a complete valid git-bolt stamp (`Stamp::Verified`) via
/// `chain::Verifier`. `call_a0e48ca_apis` is not this walk. Pin must match
/// `GIT_BOLT_PIN`.
pub fn walk_introduced_commits(
    repo_dir: &Path,
    old_oid: &str,
    new_oid: &str,
    pin: &str,
) -> Result<IntroducedWalk, String> {
    if !bolt_pin_matches(pin, GIT_BOLT_PIN) {
        return Err("pin mismatch".into());
    }
    if !repo_dir.exists() {
        return Err(format!(
            "quarantine git dir missing: {}",
            repo_dir.display()
        ));
    }
    let mut repo = GitRepo::open(Some(repo_dir))?;
    let spec = if old_oid.eq_ignore_ascii_case(ZERO_OID) {
        new_oid.to_string()
    } else {
        format!("{old_oid}..{new_oid}")
    };
    let out = repo.run_output(["rev-list", "--reverse", "--end-of-options", &spec])?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!("rev-list {spec} failed: {err}"));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut commits = Vec::new();
    for line in stdout.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        commits.push(line.to_string());
    }
    if commits.is_empty() {
        return Err(format!("walk {spec} introduced no commits"));
    }
    // Resolve tip before Verifier::new: Verifier holds &'r mut GitRepo.
    let tip = match repo.rev_parse(&format!("{new_oid}^{{commit}}")) {
        Ok(oid) => oid,
        Err(_) => GitOid::from_hex_auto(new_oid)?,
    };
    let mut verifier = Verifier::new(&mut repo, false);
    for hex in &commits {
        let oid = GitOid::from_hex_auto(hex)?;
        let verified = verifier.commit(&oid).map_err(|e| e.message)?;
        if !stamp_is_complete(verified.stamp) {
            return Err(format!(
                "incomplete stamp on {}: {}",
                oid.to_hex(),
                verified.stamp.as_str()
            ));
        }
    }
    let tip_v = verifier.commit(&tip).map_err(|e| e.message)?;
    if !stamp_is_complete(tip_v.stamp) {
        return Err(format!(
            "incomplete stamp on tip {}: {}",
            tip.to_hex(),
            tip_v.stamp.as_str()
        ));
    }
    let digest = tip_v
        .digest
        .ok_or_else(|| format!("missing canonical digest for {}", tip.to_hex()))?;
    Ok(IntroducedWalk {
        commits,
        canonical_digest: format!("b3:{}", base32::encode(&digest, 1)),
        new_oid: tip.to_hex(),
    })
}

/// Resolve the quarantine git dir. Absolute `quarantine_id` is used as-is.
/// Relative ids join `quarantine_root`. `..` is rejected.
pub fn quarantine_git_dir(root: &Path, quarantine_id: &str) -> Result<std::path::PathBuf, String> {
    if quarantine_id.is_empty() {
        return Err("empty quarantine_id".into());
    }
    if quarantine_id.split(['/', '\\']).any(|c| c == "..") {
        return Err("quarantine_id must not contain ..".into());
    }
    let p = Path::new(quarantine_id);
    if p.is_absolute() {
        Ok(p.to_path_buf())
    } else {
        Ok(root.join(quarantine_id))
    }
}
