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

    #[test]
    fn shipped_flake_nixpkgs_rust_commit_pin_is_left() {
        let root = crate::paths::discover_repo_root();
        let text = std::fs::read_to_string(root.join("flake.nix")).expect("flake.nix");
        let rust_url = "github:NixOS/nixpkgs/90fcc98f209dfeaaa598e945beb07f767fb5a383";
        let branch_url = "github:NixOS/nixpkgs/nixos-unstable-small";
        assert!(
            text.contains(&format!("nixpkgs-rust.url = \"{rust_url}\"")),
            "flake.nix missing nixpkgs-rust commit pin"
        );
        assert!(
            text.contains(&format!("nixpkgs.url = \"{branch_url}\"")),
            "flake.nix missing nixpkgs nixos-unstable-small"
        );
        assert!(leave_commit_pin(
            crate::update_maintenance::commit_pin_of(rust_url).as_deref()
        ));
        assert!(!leave_commit_pin(
            crate::update_maintenance::commit_pin_of(branch_url).as_deref()
        ));
    }
}
