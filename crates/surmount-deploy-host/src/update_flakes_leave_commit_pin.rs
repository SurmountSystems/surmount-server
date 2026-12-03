//! Commit-pinned flake inputs stay at the written rev.
//!
//! `just update-flakes` / `nix run .#update-flakes` still runs
//! `nix flake lock --update-input` for branch inputs. A `github:` URL
//! whose last path segment is a 40-hex commit is left alone: the
//! `flake.nix` URL is not rewritten to GitHub HEAD, and that input is
//! not passed to `--update-input`.
//!
//! That is how nixpkgs-rust stays on rustc 1.100.1
//! (`90fcc98f209dfeaaa598e945beb07f767fb5a383`) instead of floating
//! onto a default-branch rev whose rustc.version is 1.99.1
//! (`f0a05442b535f5273e2b2252700f7f776a0bccd7`).

/// True when this input must not be rewritten or lock-updated.
pub fn leave_commit_pin(commit_pin: Option<&str>) -> bool {
    commit_pin.is_some()
}

#[cfg(test)]
mod tests {
    use super::leave_commit_pin;

    #[test]
    fn nixpkgs_rust_commit_pin_is_left() {
        assert!(leave_commit_pin(Some(
            "90fcc98f209dfeaaa598e945beb07f767fb5a383"
        )));
    }

    #[test]
    fn branch_input_is_not_left() {
        assert!(!leave_commit_pin(None));
    }
}
