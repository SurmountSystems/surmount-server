use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::scan::Gate;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Staged,
    Tree,
    Unpushed,
    Paths(Vec<PathBuf>),
}

impl Mode {
    pub fn gate(&self) -> Gate {
        match self {
            Mode::Paths(_) => Gate::Paths,
            Mode::Staged | Mode::Tree | Mode::Unpushed => Gate::Product,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookName {
    PreCommit,
    PrePush,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Help,
    SourceStamp,
    RequireCurrentStamp,
    GitHook(HookName),
    Run(Mode),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

pub fn hook_from_basename(s: &str) -> Option<HookName> {
    let base = Path::new(s).file_name()?.to_str()?;
    match base {
        "pre-commit" => Some(HookName::PreCommit),
        "pre-push" => Some(HookName::PrePush),
        _ => None,
    }
}

/// Parse argv including argv0. Unknown flags are errors. Default mode is staged.
/// Mode for git hooks comes from argv0 basename or `--git-hook NAME`.
pub fn parse_args<I, S>(args: I) -> Result<Action, ParseError>
where
    I: IntoIterator<Item = S>,
    S: Into<OsString>,
{
    let mut iter = args.into_iter().map(Into::into);
    let argv0 = iter.next();
    let argv0_hook = argv0
        .as_ref()
        .and_then(|a| hook_from_basename(&a.to_string_lossy()));
    let mut mode: Option<Mode> = None;
    let rest: Vec<OsString> = iter.collect();
    if rest.is_empty()
        && let Some(h) = argv0_hook
    {
        return Ok(Action::GitHook(h));
    }
    let mut i = 0;
    while i < rest.len() {
        let a = rest[i].to_string_lossy();
        match a.as_ref() {
            "-h" | "--help" => return Ok(Action::Help),
            "--source-stamp" => return Ok(Action::SourceStamp),
            "--require-current-stamp" => return Ok(Action::RequireCurrentStamp),
            "--git-hook" => {
                // Current binaries parse this flag. Older PATH binaries treated
                // it as unknown argument and never dispatched GitHook, so stamp
                // never ran. The git hook shim probes bare --git-hook.
                i += 1;
                if i >= rest.len() {
                    return Err(ParseError {
                        message: "--git-hook requires pre-commit or pre-push".to_string(),
                    });
                }
                let name = rest[i].to_string_lossy();
                let h = hook_from_basename(name.as_ref()).ok_or_else(|| ParseError {
                    message: format!("unknown git hook: {name}"),
                })?;
                return Ok(Action::GitHook(h));
            }
            "--staged" => {
                mode = Some(Mode::Staged);
                i += 1;
            }
            "--tree" => {
                mode = Some(Mode::Tree);
                i += 1;
            }
            "--unpushed" | "scan-unpushed" => {
                mode = Some(Mode::Unpushed);
                i += 1;
            }
            "--paths" => {
                i += 1;
                let mut paths = Vec::new();
                while i < rest.len() {
                    let p = rest[i].to_string_lossy();
                    if p.starts_with("--") {
                        break;
                    }
                    paths.push(PathBuf::from(rest[i].clone()));
                    i += 1;
                }
                if paths.is_empty() {
                    return Err(ParseError {
                        message: "--paths requires at least one path".to_string(),
                    });
                }
                mode = Some(Mode::Paths(paths));
            }
            other => {
                // Older PATH binaries hit this arm for --git-hook
                // (`unknown argument: --git-hook`) and exited before stamp.
                return Err(ParseError {
                    message: format!("unknown argument: {other}"),
                });
            }
        }
    }
    Ok(Action::Run(mode.unwrap_or(Mode::Staged)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Action, ParseError> {
        let mut v = vec!["surmount-private-data"];
        v.extend(args);
        parse_args(v)
    }

    #[test]
    fn default_is_staged() {
        assert_eq!(parse(&[]).unwrap(), Action::Run(Mode::Staged));
    }

    #[test]
    fn help_flag() {
        assert_eq!(parse(&["--help"]).unwrap(), Action::Help);
    }

    #[test]
    fn unknown_argument() {
        let err = parse(&["--nope"]).unwrap_err();
        assert_eq!(err.message, "unknown argument: --nope");
    }

    #[test]
    fn paths_requires_an_argument() {
        assert!(parse(&["--paths"]).is_err());
    }

    #[test]
    fn paths_collects_until_flag() {
        match parse(&["--paths", "a.txt", "b.txt"]).unwrap() {
            Action::Run(Mode::Paths(p)) => {
                assert_eq!(p.len(), 2);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn unpushed_flag_and_subcommand() {
        assert_eq!(parse(&["--unpushed"]).unwrap(), Action::Run(Mode::Unpushed));
        assert_eq!(
            parse(&["scan-unpushed"]).unwrap(),
            Action::Run(Mode::Unpushed)
        );
    }

    #[test]
    fn source_stamp_flag() {
        assert_eq!(parse(&["--source-stamp"]).unwrap(), Action::SourceStamp);
    }

    #[test]
    fn require_current_stamp_flag() {
        assert_eq!(
            parse(&["--require-current-stamp"]).unwrap(),
            Action::RequireCurrentStamp
        );
    }

    #[test]
    fn git_hook_flag_pre_commit_and_pre_push() {
        assert_eq!(
            parse(&["--git-hook", "pre-commit"]).unwrap(),
            Action::GitHook(HookName::PreCommit)
        );
        assert_eq!(
            parse(&["--git-hook", "pre-push"]).unwrap(),
            Action::GitHook(HookName::PrePush)
        );
        let bare = parse(&["--git-hook"]).unwrap_err();
        assert_eq!(bare.message, "--git-hook requires pre-commit or pre-push");
        assert!(!bare.message.contains("unknown argument"), "{bare}");
        assert!(parse(&["--git-hook", "post-commit"]).is_err());
    }

    #[test]
    fn argv0_basename_selects_hook_when_no_args() {
        assert_eq!(
            parse_args(["/repo/script/git-hooks/pre-commit"]).unwrap(),
            Action::GitHook(HookName::PreCommit)
        );
        assert_eq!(
            parse_args(["pre-push"]).unwrap(),
            Action::GitHook(HookName::PrePush)
        );
    }

    #[test]
    fn symlink_argv0_is_not_enough_without_hook_name() {
        assert_eq!(
            parse_args(["surmount-private-data"]).unwrap(),
            Action::Run(Mode::Staged)
        );
    }
}
