//! Dest-contract: older PATH scanner hint names `just setup-git-hook`.
//!
//! The git hook shim prints this when PATH `surmount-private-data` does not
//! accept `--git-hook`. Tell the user to run `just setup-git-hook` from the
//! repo. Do not tell them to run raw `nix profile add`.

use std::fs;
use std::path::PathBuf;

fn hook_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../script/git-hooks/pre-commit")
}

fn hook_live_text(text: &str) -> String {
    text.lines()
        .filter(|l| {
            let t = l.trim();
            !t.is_empty() && !t.starts_with('#')
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn older_path_scanner_hint_names_just_setup_git_hook() {
    let text = fs::read_to_string(hook_path())
        .unwrap_or_else(|e| panic!("read {}: {e}", hook_path().display()));
    let live = hook_live_text(&text);
    let case_idx = live
        .find("unknown argument: --git-hook")
        .expect("hook must probe unknown argument: --git-hook");
    let rest = &live[case_idx..];
    assert!(
        rest.contains("older PATH scanner does not accept --git-hook"),
        "older PATH scanner probe must still print that sentence: {rest}"
    );
    assert!(
        rest.contains("just setup-git-hook"),
        "older PATH scanner hint must name just setup-git-hook from the repo: {rest}"
    );
    assert!(
        !rest.contains("nix profile add"),
        "older PATH scanner hint must not tell the user to run raw nix profile add: {rest}"
    );
}
