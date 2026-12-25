use std::path::PathBuf;
use std::process::Command;

fn git() -> Command {
    Command::new("git")
}

pub fn in_work_tree() -> bool {
    git()
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn toplevel() -> Option<PathBuf> {
    let out = git().args(["rev-parse", "--show-toplevel"]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(PathBuf::from(s))
    }
}

pub fn staged_names() -> Result<Vec<String>, String> {
    let out = git()
        .args(["diff", "--cached", "--name-only", "--diff-filter=ACM"])
        .output()
        .map_err(|e| format!("git diff --cached: {e}"))?;
    if !out.status.success() {
        return Err("git diff --cached failed".to_string());
    }
    Ok(lines(&out.stdout))
}

pub fn ls_files() -> Result<Vec<String>, String> {
    let out = git()
        .args(["ls-files"])
        .output()
        .map_err(|e| format!("git ls-files: {e}"))?;
    if !out.status.success() {
        return Err("git ls-files failed".to_string());
    }
    Ok(lines(&out.stdout))
}

pub fn show_index(rel: &str) -> Option<Vec<u8>> {
    let spec = format!(":{rel}");
    let out = git().args(["show", &spec]).output().ok()?;
    if out.status.success() {
        Some(out.stdout)
    } else {
        None
    }
}

/// All-zero object id in a pre-push stdin line (new ref or delete).
pub const ZERO_OID: &str = "0000000000000000000000000000000000000000";

pub fn is_zero_oid(s: &str) -> bool {
    s.len() == ZERO_OID.len() && s.bytes().all(|b| b == b'0')
}

/// One `git push` stdin record: `<local ref> SP <local sha> SP <remote ref> SP <remote sha>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrePushLine {
    pub local_ref: String,
    pub local_sha: String,
    pub remote_ref: String,
    pub remote_sha: String,
}

impl PrePushLine {
    pub fn is_delete(&self) -> bool {
        is_zero_oid(&self.local_sha)
    }

    pub fn is_new_ref(&self) -> bool {
        is_zero_oid(&self.remote_sha) && !self.is_delete()
    }
}

pub fn parse_pre_push_line(line: &str) -> Option<PrePushLine> {
    let line = line.trim_end_matches(['\n', '\r']);
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let mut parts = line.split(' ');
    let local_ref = parts.next()?.to_string();
    let local_sha = parts.next()?.to_string();
    let remote_ref = parts.next()?.to_string();
    let remote_sha = parts.next()?.to_string();
    if parts.next().is_some() || local_ref.is_empty() || remote_ref.is_empty() {
        return None;
    }
    if local_sha.is_empty() || remote_sha.is_empty() {
        return None;
    }
    Some(PrePushLine {
        local_ref,
        local_sha,
        remote_ref,
        remote_sha,
    })
}

pub fn parse_pre_push_stdin(text: &str) -> Vec<PrePushLine> {
    text.lines().filter_map(parse_pre_push_line).collect()
}

/// Commits a pre-push line should scan. Deletes yield no commits.
/// A new ref (zero remote sha) is `rev-list <local> --not --remotes`.
pub fn commits_for_pre_push(line: &PrePushLine) -> Result<Vec<String>, String> {
    if line.is_delete() {
        return Ok(Vec::new());
    }
    if is_zero_oid(&line.local_sha) {
        return Ok(Vec::new());
    }
    if line.is_new_ref() {
        let out = git()
            .args(["rev-list", &line.local_sha, "--not", "--remotes"])
            .output()
            .map_err(|e| format!("git rev-list new-ref: {e}"))?;
        if !out.status.success() {
            return Err("git rev-list new-ref failed".to_string());
        }
        return Ok(lines(&out.stdout));
    }
    let range = format!("{}..{}", line.remote_sha, line.local_sha);
    let out = git()
        .args(["rev-list", &range])
        .output()
        .map_err(|e| format!("git rev-list push range: {e}"))?;
    if !out.status.success() {
        return Err("git rev-list push range failed".to_string());
    }
    Ok(lines(&out.stdout))
}

/// Blobs added or modified on `@{upstream}..HEAD`, including files later
/// deleted in that range. Fails closed when there is no upstream.
pub fn unpushed_blobs() -> Result<Vec<(String, Vec<u8>)>, String> {
    let up = git()
        .args(["rev-parse", "--abbrev-ref", "@{upstream}"])
        .output()
        .map_err(|e| format!("git rev-parse upstream: {e}"))?;
    if !up.status.success() {
        return Err("no upstream; refusing --unpushed".to_string());
    }
    let list = git()
        .args(["rev-list", "@{upstream}..HEAD"])
        .output()
        .map_err(|e| format!("git rev-list: {e}"))?;
    if !list.status.success() {
        return Err("git rev-list upstream..HEAD failed".to_string());
    }
    blobs_in_commits(&lines(&list.stdout))
}

/// Tree blobs from `diff-tree -r --diff-filter=ACMR` on each commit.
pub fn blobs_in_commits(commits: &[String]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut blobs = Vec::new();
    for commit in commits {
        let names = git()
            .args([
                "diff-tree",
                "-r",
                "--root",
                "--no-commit-id",
                "--diff-filter=ACMR",
                "--name-only",
                "-z",
                commit,
            ])
            .output()
            .map_err(|e| format!("git diff-tree: {e}"))?;
        if !names.status.success() {
            return Err("git diff-tree failed".to_string());
        }
        for path in zstrings(&names.stdout) {
            let spec = format!("{commit}:{path}");
            let out = git()
                .args(["show", &spec])
                .output()
                .map_err(|e| format!("git show: {e}"))?;
            if out.status.success() {
                blobs.push((path, out.stdout));
            }
        }
    }
    Ok(blobs)
}

fn lines(stdout: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(stdout)
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

fn zstrings(stdout: &[u8]) -> Vec<String> {
    stdout
        .split(|b| *b == 0)
        .map(|s| String::from_utf8_lossy(s).trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_pre_push_new_branch_zero_remote_sha() {
        let line = format!(
            "refs/heads/topic abcdef0123456789abcdef0123456789abcdef01 refs/heads/topic {ZERO_OID}"
        );
        let p = parse_pre_push_line(&line).expect("parse");
        assert!(p.is_new_ref());
        assert!(!p.is_delete());
        assert_eq!(p.local_ref, "refs/heads/topic");
        assert_eq!(p.remote_sha, ZERO_OID);
    }

    #[test]
    fn parse_pre_push_delete_zero_local_sha() {
        let line = format!(
            "refs/heads/topic {ZERO_OID} refs/heads/topic abcdef0123456789abcdef0123456789abcdef01"
        );
        let p = parse_pre_push_line(&line).expect("parse");
        assert!(p.is_delete());
        assert!(!p.is_new_ref());
    }

    #[test]
    fn parse_pre_push_stdin_skips_blank_and_keeps_order() {
        let text = format!(
            "\nrefs/heads/a 1111111111111111111111111111111111111111 refs/heads/a {ZERO_OID}\n\nrefs/heads/b {ZERO_OID} refs/heads/b 2222222222222222222222222222222222222222\n"
        );
        let v = parse_pre_push_stdin(&text);
        assert_eq!(v.len(), 2);
        assert!(v[0].is_new_ref());
        assert!(v[1].is_delete());
    }

    #[test]
    fn zero_oid_is_forty_ascii_zeros() {
        assert!(is_zero_oid(ZERO_OID));
        assert!(!is_zero_oid("0000000000000000000000000000000000000001"));
        assert!(!is_zero_oid("0"));
    }

    #[test]
    fn commits_for_pre_push_delete_yields_no_commits() {
        let line = format!(
            "refs/heads/topic {ZERO_OID} refs/heads/topic abcdef0123456789abcdef0123456789abcdef01"
        );
        let p = parse_pre_push_line(&line).expect("parse");
        let commits = commits_for_pre_push(&p).expect("delete must not walk git");
        assert!(commits.is_empty());
    }
}
