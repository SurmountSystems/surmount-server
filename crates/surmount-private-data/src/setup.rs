//! Contributor setup: install the scanner and wire repo-local Git config hooks.
//!
//! Used only by `setup-git-hook`. Git is the first `git` on PATH (floor 2.54).
//! Never `core.hooksPath`, `--global`, `hook.*.enabled`, or post-commit config.

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

const GIT_FLOOR_MAJOR: u32 = 2;
const GIT_FLOOR_MINOR: u32 = 54;
const SCANNER_NAME: &str = "surmount-private-data";
const NIX_FLAKE_ATTR: &str = ".#surmount-private-data";
const HOOK_PRE_COMMIT: &str = "surmount-private-data-pre-commit";
const HOOK_PRE_PUSH: &str = "surmount-private-data-pre-push";

#[derive(Debug)]
pub struct Options {
    pub dry_run: bool,
    /// Accepted as a no-op. Default setup already renames a stale PATH winner.
    pub rename_stale: bool,
    pub help: bool,
}

pub struct Env {
    pub path: OsString,
    pub home: PathBuf,
    pub nix_profile: Option<PathBuf>,
    pub cwd: PathBuf,
    pub shell: Option<PathBuf>,
}

impl Env {
    pub fn from_process() -> Result<Self, String> {
        let path = env::var_os("PATH").unwrap_or_default();
        let home = env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or_else(|| "HOME is unset".to_string())?;
        let nix_profile = env::var_os("NIX_PROFILE").map(PathBuf::from);
        let cwd = env::current_dir().map_err(|e| format!("current directory: {e}"))?;
        let shell = env::var_os("SURMOUNT_SETUP_SHELL")
            .or_else(|| env::var_os("SHELL"))
            .map(PathBuf::from);
        Ok(Self {
            path,
            home,
            nix_profile,
            cwd,
            shell,
        })
    }
}

pub fn usage() -> &'static str {
    "Usage:\n  \
     setup-git-hook [--dry-run] [--rename-stale]\n\n\
     From the repo, run just setup-git-hook with nothing extra (docs/hygiene.md).\n\
     Installs the scanner and wires repo-local Git config hooks\n\
     (Git 2.54 or later; first git on PATH).\n\
     Never sets core.hooksPath. Never uses --global. Never writes hook.*.enabled\n\
     or post-commit config. Never edits shell dotfiles.\n\
     A stale PATH winner under $HOME is renamed aside by default to\n\
     surmount-private-data.stale-<utc> in the same directory. Never deletes.\n\
     Unwritable files, and files outside $HOME, fail closed with the path named.\n\
     If the profile entry already matches this checkout (stamp ok), setup\n\
     leaves it alone and prints current. If it is stale, setup upgrades that one\n\
     entry to this checkout (nix profile remove surmount-private-data, then\n\
     nix profile add .#surmount-private-data) before the stamp check. Dry-run\n\
     prints would upgrade and invokes no nix. Never --all. Never install.\n\n  \
     --dry-run        Print the change list; write nothing. A stale PATH winner\n\
                      prints would rename and is not moved. A stale profile\n\
                      entry prints would upgrade; a current one prints current.\n  \
     --rename-stale   Accepted as a no-op. Default setup already renames a stale\n\
                      PATH winner under $HOME. Never deletes.\n"
}

pub fn parse_args<I, S>(args: I) -> Result<Options, String>
where
    I: IntoIterator<Item = S>,
    S: Into<OsString>,
{
    let mut iter = args.into_iter().map(Into::into);
    let _argv0 = iter.next();
    let mut opts = Options {
        dry_run: false,
        rename_stale: false,
        help: false,
    };
    for a in iter {
        let s = a.to_string_lossy();
        match s.as_ref() {
            "-h" | "--help" => opts.help = true,
            "--dry-run" => opts.dry_run = true,
            "--rename-stale" => opts.rename_stale = true,
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(opts)
}

pub fn run(opts: &Options, env: &Env, out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    match run_inner(opts, env, out, err) {
        Ok(()) => 0,
        Err(e) => {
            let _ = writeln!(err, "setup-git-hook: {e}");
            1
        }
    }
}

fn run_inner(
    opts: &Options,
    env: &Env,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), String> {
    let git_bin = first_on_path(&env.path, "git").ok_or("git not found on PATH")?;
    let ver_out = run_cmd(
        Command::new(&git_bin)
            .arg("--version")
            .env("HOME", &env.home)
            .env("PATH", &env.path),
        "git --version",
    )?;
    let ver_text = String::from_utf8_lossy(&ver_out.stdout);
    let (major, minor) = parse_git_version(&ver_text)?;
    if !git_meets_floor(major, minor) {
        return Err(format!(
            "Git 2.54 or later is required (first git on PATH: {} reports {})",
            git_bin.display(),
            ver_text.lines().next().unwrap_or(ver_text.trim()).trim()
        ));
    }
    emit(
        out,
        &format!("git: {} (git version {major}.{minor})", git_bin.display()),
    )?;

    let toplevel = git_toplevel(&git_bin, env)?;
    emit(out, &format!("repo: {}", toplevel.display()))?;
    let pre_commit_shim = toplevel.join("script/git-hooks/pre-commit");
    let pre_push_shim = toplevel.join("script/git-hooks/pre-push");
    if !pre_commit_shim.exists() || !pre_push_shim.exists() {
        return Err(format!(
            "not a surmount-server checkout (missing {} or {})",
            pre_commit_shim.display(),
            pre_push_shim.display()
        ));
    }

    let nix_bin = first_on_path(&env.path, "nix").ok_or("nix not found on PATH")?;
    let profile_bin = profile_scanner(env);
    nix_profile_ensure(opts, env, &nix_bin, &toplevel, &profile_bin, out)?;
    if !opts.dry_run && !profile_bin.exists() {
        return Err(format!(
            "profile binary missing after nix profile ensure: {}",
            profile_bin.display()
        ));
    }
    emit(out, &format!("profile binary: {}", profile_bin.display()))?;

    path_and_stamp(opts, env, &toplevel, &profile_bin, out, err)?;
    configure_hooks(
        opts,
        env,
        &git_bin,
        &toplevel,
        &pre_commit_shim,
        &pre_push_shim,
        out,
    )?;
    Ok(())
}

/// True when the profile binary's source stamp matches this checkout.
/// Read-only: runs `--require-current-stamp` and discards its output; any
/// failure (stale, missing, not executable) means "not current".
fn profile_stamp_current(env: &Env, toplevel: &Path, profile_bin: &Path) -> bool {
    Command::new(profile_bin)
        .arg("--require-current-stamp")
        .current_dir(toplevel)
        .env("HOME", &env.home)
        .env("PATH", &env.path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn nix_profile_ensure(
    opts: &Options,
    env: &Env,
    nix_bin: &Path,
    toplevel: &Path,
    profile_bin: &Path,
    out: &mut dyn Write,
) -> Result<(), String> {
    let present = profile_bin.exists();
    if present && profile_stamp_current(env, toplevel, profile_bin) {
        // Already built from this checkout: removing and re-adding it would
        // only churn the profile and print a false "upgraded".
        emit(
            out,
            &format!("nix profile: current {NIX_FLAKE_ATTR} (stamp ok, not reinstalled)"),
        )?;
        return Ok(());
    }
    if opts.dry_run {
        if present {
            emit(out, &format!("nix profile: would upgrade {NIX_FLAKE_ATTR}"))?;
        } else {
            emit(
                out,
                &format!("nix profile: would run nix profile add {NIX_FLAKE_ATTR}"),
            )?;
        }
        return Ok(());
    }
    if present {
        // nix profile remove by name, then add the current flake attr, so this
        // checkout is realized. Quote: nix.dev "Remove a package by name:
        // nix profile remove hello" and "nix profile add" adds installables.
        // nix profile upgrade re-evals the original flake URL and does not
        // bring a locked git+file entry up to this checkout.
        run_nix_profile(
            nix_bin,
            env,
            toplevel,
            &["profile", "remove", SCANNER_NAME],
            &format!("nix profile remove {SCANNER_NAME}"),
        )?;
        run_nix_profile(
            nix_bin,
            env,
            toplevel,
            &["profile", "add", NIX_FLAKE_ATTR],
            "nix profile add",
        )?;
        emit(out, &format!("nix profile: upgraded {NIX_FLAKE_ATTR}"))?;
    } else {
        run_nix_profile(
            nix_bin,
            env,
            toplevel,
            &["profile", "add", NIX_FLAKE_ATTR],
            "nix profile add",
        )?;
        emit(out, &format!("nix profile: added {NIX_FLAKE_ATTR}"))?;
    }
    Ok(())
}

fn run_nix_profile(
    nix_bin: &Path,
    env: &Env,
    toplevel: &Path,
    args: &[&str],
    label: &str,
) -> Result<Output, String> {
    let mut cmd = Command::new(nix_bin);
    cmd.arg("--builders").arg("");
    cmd.args(args);
    cmd.current_dir(toplevel);
    cmd.env("HOME", &env.home);
    cmd.env("PATH", &env.path);
    if let Some(profile) = &env.nix_profile {
        cmd.env("NIX_PROFILE", profile);
    }
    run_cmd(&mut cmd, label)
}

fn path_and_stamp(
    opts: &Options,
    env: &Env,
    toplevel: &Path,
    profile_bin: &Path,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), String> {
    match first_on_path(&env.path, SCANNER_NAME) {
        None => return path_missing(env, profile_bin, out),
        Some(winner) if same_file(&winner, profile_bin) => {
            emit(out, &format!("PATH: {} (profile binary)", winner.display()))?;
        }
        Some(winner) => {
            maybe_rename_stale(opts, env, &winner, profile_bin, out)?;
        }
    }
    require_stamp(opts, env, toplevel, profile_bin, out, err)
}

fn path_missing(env: &Env, profile_bin: &Path, out: &mut dyn Write) -> Result<(), String> {
    emit(
        out,
        &format!(
            "PATH: {SCANNER_NAME} is missing; profile binary is {}",
            profile_bin.display()
        ),
    )?;
    for line in profile_not_on_path_advice(env, profile_bin) {
        emit(out, &line)?;
    }
    Err(format!(
        "the profile binary is not on PATH: {}",
        profile_bin.display()
    ))
}

fn profile_not_on_path_advice(env: &Env, profile_bin: &Path) -> Vec<String> {
    if !profile_bin.exists() {
        return vec!["From the repo, run just setup-git-hook (docs/hygiene.md).".to_string()];
    }
    let mut lines = vec![format!(
        "the profile binary exists but is not on PATH: {}",
        profile_bin.display()
    )];
    match shell_basename(env).as_deref() {
        Some("fish") => {
            lines.push("fish does not read /etc/profile.d/nix-daemon.fish".to_string());
            lines.push(
                "create a file under ~/.config/fish/conf.d/ that sources /etc/profile.d/nix-daemon.fish (for example ~/.config/fish/conf.d/nix.fish)".to_string(),
            );
            lines.push("setup-git-hook does not edit your shell config".to_string());
        }
        Some("bash") => {
            lines.push("bash login shells source /etc/profile.d/nix-daemon.sh".to_string());
            lines.push(
                "if this is not a login shell, source /etc/profile.d/nix-daemon.sh from ~/.bash_profile or ~/.bashrc".to_string(),
            );
            lines.push("setup-git-hook does not edit your shell config".to_string());
        }
        Some("zsh") => {
            lines.push("zsh may not source /etc/profile.d/nix-daemon.sh".to_string());
            lines.push(
                "source /etc/profile.d/nix-daemon.sh from ~/.zprofile or ~/.zshrc".to_string(),
            );
            lines.push("setup-git-hook does not edit your shell config".to_string());
        }
        _ => {
            lines.push(
                "the Nix profile bin is not on PATH (login shells source /etc/profile.d/nix-daemon.sh; fish does not read /etc/profile.d/nix-daemon.fish)".to_string(),
            );
            lines.push(
                "for fish, create a file under ~/.config/fish/conf.d/ that sources /etc/profile.d/nix-daemon.fish".to_string(),
            );
            lines.push("setup-git-hook does not edit your shell config".to_string());
        }
    }
    lines
}

fn shell_basename(env: &Env) -> Option<String> {
    env.shell
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .map(str::to_string)
}

fn maybe_rename_stale(
    opts: &Options,
    env: &Env,
    winner: &Path,
    profile_bin: &Path,
    out: &mut dyn Write,
) -> Result<(), String> {
    let dest = stale_aside_path(winner);
    if !path_is_under_home(winner, &env.home) {
        return Err(format!(
            "refusing to rename {}: it is outside HOME ({})",
            winner.display(),
            env.home.display()
        ));
    }
    if !stale_is_writable(winner) {
        return Err(format!(
            "refusing to rename {}: it is not writable",
            winner.display()
        ));
    }
    if opts.dry_run {
        emit(
            out,
            &format!(
                "PATH: would rename {} to {}",
                winner.display(),
                dest.display()
            ),
        )?;
        return Ok(());
    }
    if dest.exists() {
        return Err(format!("refusing to overwrite existing {}", dest.display()));
    }
    fs::rename(winner, &dest)
        .map_err(|e| format!("rename {} to {}: {e}", winner.display(), dest.display()))?;
    emit(
        out,
        &format!("PATH: renamed {} to {}", winner.display(), dest.display()),
    )?;
    match first_on_path(&env.path, SCANNER_NAME) {
        Some(p) if same_file(&p, profile_bin) => {
            emit(out, &format!("PATH: {} (profile binary)", p.display()))?;
            Ok(())
        }
        other => {
            let shown = other
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "(missing)".to_string());
            Err(format!(
                "after renaming the stale PATH winner, PATH winner {shown} is not the profile binary {}",
                profile_bin.display()
            ))
        }
    }
}

fn stale_aside_path(winner: &Path) -> PathBuf {
    let name = format!("{SCANNER_NAME}.stale-{}", utc_stamp());
    winner.parent().unwrap_or(Path::new(".")).join(name)
}

fn path_is_under_home(path: &Path, home: &Path) -> bool {
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let home = fs::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
    path.starts_with(home)
}

fn stale_is_writable(winner: &Path) -> bool {
    user_writable(winner) && winner.parent().map(user_writable).unwrap_or(false)
}

fn user_writable(path: &Path) -> bool {
    fs::metadata(path)
        .map(|m| m.permissions().mode() & 0o200 != 0)
        .unwrap_or(false)
}

fn require_stamp(
    opts: &Options,
    env: &Env,
    toplevel: &Path,
    profile_bin: &Path,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), String> {
    if opts.dry_run || !profile_bin.exists() {
        emit(
            out,
            &format!(
                "stamp: would --require-current-stamp on {}",
                profile_bin.display()
            ),
        )?;
        return Ok(());
    }
    let output = Command::new(profile_bin)
        .arg("--require-current-stamp")
        .current_dir(toplevel)
        .env("HOME", &env.home)
        .env("PATH", &env.path)
        .output()
        .map_err(|e| {
            format!(
                "stale-scanner-binary: {} --require-current-stamp: {e}",
                profile_bin.display()
            )
        })?;
    let combined = [output.stdout.as_slice(), output.stderr.as_slice()].concat();
    let text = String::from_utf8_lossy(&combined);
    if !output.status.success() {
        let _ = write!(err, "{text}");
        emit(
            out,
            &format!(
                "stamp: --require-current-stamp on {}: stale-scanner-binary",
                profile_bin.display()
            ),
        )?;
        if text.contains("stale-scanner-binary") {
            return Err("stale-scanner-binary".to_string());
        }
        return Err(format!(
            "stale-scanner-binary: {} --require-current-stamp failed",
            profile_bin.display()
        ));
    }
    emit(
        out,
        &format!(
            "stamp: --require-current-stamp on {}: ok",
            profile_bin.display()
        ),
    )?;
    Ok(())
}

fn configure_hooks(
    opts: &Options,
    env: &Env,
    git_bin: &Path,
    toplevel: &Path,
    pre_commit_shim: &Path,
    pre_push_shim: &Path,
    out: &mut dyn Write,
) -> Result<(), String> {
    // When the hooks directory's own pre-commit already runs the repo shim
    // (horizon's ~/.git-hooks/pre-commit does), a local hook.* entry for the
    // same shim makes Git run the scanner twice per commit. Keep exactly one.
    if let Some(chainer) = hookdir_pre_commit_chainer(env, git_bin, toplevel)? {
        drop_named_hook(opts, env, git_bin, toplevel, HOOK_PRE_COMMIT, &chainer, out)?;
    } else {
        set_named_hook(SetNamedHook {
            opts,
            env,
            git_bin,
            toplevel,
            name: HOOK_PRE_COMMIT,
            command: pre_commit_shim,
            event: "pre-commit",
            out: &mut *out,
        })?;
    }
    set_named_hook(SetNamedHook {
        opts,
        env,
        git_bin,
        toplevel,
        name: HOOK_PRE_PUSH,
        command: pre_push_shim,
        event: "pre-push",
        out: &mut *out,
    })?;
    Ok(())
}

struct SetNamedHook<'a> {
    opts: &'a Options,
    env: &'a Env,
    git_bin: &'a Path,
    toplevel: &'a Path,
    name: &'a str,
    command: &'a Path,
    event: &'a str,
    out: &'a mut dyn Write,
}

fn set_named_hook(p: SetNamedHook<'_>) -> Result<(), String> {
    let SetNamedHook {
        opts,
        env,
        git_bin,
        toplevel,
        name,
        command,
        event,
        out,
    } = p;
    if name.contains("post-commit") || event == "post-commit" {
        return Err("refusing to write post-commit config".to_string());
    }
    let cmd_key = format!("hook.{name}.command");
    let event_key = format!("hook.{name}.event");
    if cmd_key.contains("enabled") || event_key.contains("enabled") {
        return Err("refusing to write hook.*.enabled".to_string());
    }
    let want_cmd = command.to_string_lossy().into_owned();
    let have_cmd = git_config_get_all(git_bin, env, toplevel, &cmd_key)?;
    let have_event = git_config_get_all(git_bin, env, toplevel, &event_key)?;
    let already = have_cmd.len() == 1
        && have_cmd[0] == want_cmd
        && have_event.len() == 1
        && have_event[0] == event;
    if already {
        emit(out, &format!("git config: hook.{name} already set"))?;
        return Ok(());
    }
    if opts.dry_run {
        emit(
            out,
            &format!("git config: would set {cmd_key} = {want_cmd}"),
        )?;
        emit(out, &format!("git config: would set {event_key} = {event}"))?;
        return Ok(());
    }
    git_config_replace_local(git_bin, env, toplevel, &cmd_key, &want_cmd)?;
    git_config_replace_local(git_bin, env, toplevel, &event_key, event)?;
    emit(out, &format!("git config: set {cmd_key} = {want_cmd}"))?;
    emit(out, &format!("git config: set {event_key} = {event}"))?;
    Ok(())
}

/// The hooks directory's pre-commit, when a non-comment line of it runs
/// script/git-hooks/pre-commit. Git runs that file on every commit, so the
/// repo shim already runs once through it.
fn hookdir_pre_commit_chainer(
    env: &Env,
    git_bin: &Path,
    toplevel: &Path,
) -> Result<Option<PathBuf>, String> {
    let pre_commit = git_hooks_dir(git_bin, env, toplevel)?.join("pre-commit");
    let Ok(bytes) = fs::read(&pre_commit) else {
        return Ok(None);
    };
    let text = String::from_utf8_lossy(&bytes);
    let chains = text.lines().any(|line| {
        let t = line.trim_start();
        !t.starts_with('#') && t.contains("script/git-hooks/pre-commit")
    });
    Ok(chains.then_some(pre_commit))
}

fn drop_named_hook(
    opts: &Options,
    env: &Env,
    git_bin: &Path,
    toplevel: &Path,
    name: &str,
    chainer: &Path,
    out: &mut dyn Write,
) -> Result<(), String> {
    let why = format!(
        "{} already runs script/git-hooks/pre-commit, so the scanner runs once per commit",
        chainer.display()
    );
    let keys = [format!("hook.{name}.command"), format!("hook.{name}.event")];
    let mut present = Vec::new();
    for key in &keys {
        if !git_config_get_all(git_bin, env, toplevel, key)?.is_empty() {
            present.push(key.as_str());
        }
    }
    if present.is_empty() {
        emit(out, &format!("git config: hook.{name} not needed: {why}"))?;
        return Ok(());
    }
    if opts.dry_run {
        for key in &present {
            emit(out, &format!("git config: would unset {key}: {why}"))?;
        }
        return Ok(());
    }
    for key in &present {
        git_config_unset_local(git_bin, env, toplevel, key)?;
        emit(out, &format!("git config: unset {key}: {why}"))?;
    }
    Ok(())
}

fn git_hooks_dir(git_bin: &Path, env: &Env, toplevel: &Path) -> Result<PathBuf, String> {
    let output = git_run(
        git_bin,
        env,
        toplevel,
        &["rev-parse", "--git-path", "hooks"],
    )?;
    let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let p = PathBuf::from(&raw);
    if p.is_absolute() {
        return Ok(p);
    }
    let from_cwd = env.cwd.join(&p);
    if from_cwd.exists() {
        return Ok(from_cwd);
    }
    Ok(toplevel.join(p))
}

fn git_toplevel(git_bin: &Path, env: &Env) -> Result<PathBuf, String> {
    let output = git_run(git_bin, env, &env.cwd, &["rev-parse", "--show-toplevel"])?;
    let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if s.is_empty() {
        return Err("git rev-parse --show-toplevel returned empty".to_string());
    }
    Ok(PathBuf::from(s))
}

fn git_config_get_all(
    git_bin: &Path,
    env: &Env,
    cwd: &Path,
    key: &str,
) -> Result<Vec<String>, String> {
    let mut cmd = git_cmd(git_bin, env, cwd);
    cmd.args(["config", "--local", "--get-all", key]);
    let output = cmd
        .output()
        .map_err(|e| format!("git config --local --get-all {key}: {e}"))?;
    match output.status.code() {
        Some(0) => Ok(lines(&output.stdout)),
        Some(1) => Ok(Vec::new()),
        _ => Err(format!(
            "git config --local --get-all {key} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )),
    }
}

fn git_config_replace_local(
    git_bin: &Path,
    env: &Env,
    cwd: &Path,
    key: &str,
    value: &str,
) -> Result<(), String> {
    if key.contains("hooksPath") || key.contains("post-commit") || key.ends_with(".enabled") {
        return Err(format!("refusing git config write of {key}"));
    }
    git_run(
        git_bin,
        env,
        cwd,
        &["config", "--local", "--replace-all", key, value],
    )?;
    Ok(())
}

fn git_config_unset_local(git_bin: &Path, env: &Env, cwd: &Path, key: &str) -> Result<(), String> {
    if !key.starts_with("hook.surmount-private-data-") {
        return Err(format!("refusing git config unset of {key}"));
    }
    git_run(
        git_bin,
        env,
        cwd,
        &["config", "--local", "--unset-all", key],
    )?;
    Ok(())
}

fn git_run(git_bin: &Path, env: &Env, cwd: &Path, args: &[&str]) -> Result<Output, String> {
    let mut cmd = git_cmd(git_bin, env, cwd);
    cmd.args(args);
    let label = format!("git {}", args.join(" "));
    run_cmd(&mut cmd, &label)
}

fn git_cmd(git_bin: &Path, env: &Env, cwd: &Path) -> Command {
    let mut c = Command::new(git_bin);
    c.current_dir(cwd);
    c.env("HOME", &env.home);
    c.env("PATH", &env.path);
    for key in [
        "GIT_CONFIG_GLOBAL",
        "GIT_CONFIG_NOSYSTEM",
        "GIT_CONFIG_SYSTEM",
    ] {
        if let Some(v) = env::var_os(key) {
            c.env(key, v);
        }
    }
    c
}

fn run_cmd(cmd: &mut Command, label: &str) -> Result<Output, String> {
    let output = cmd.output().map_err(|e| format!("{label}: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "{label} failed: {} {}",
            stderr.trim(),
            stdout.trim()
        ));
    }
    Ok(output)
}

fn profile_scanner(env: &Env) -> PathBuf {
    if let Some(p) = &env.nix_profile {
        return p.join("bin").join(SCANNER_NAME);
    }
    env.home.join(".nix-profile").join("bin").join(SCANNER_NAME)
}

fn first_on_path(path: &OsStr, name: &str) -> Option<PathBuf> {
    for dir in env::split_paths(path) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        let p = dir.join(name);
        if is_executable(&p) {
            return Some(p);
        }
    }
    None
}

fn is_executable(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    meta.permissions().mode() & 0o111 != 0
}

fn same_file(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    if let (Ok(ma), Ok(mb)) = (fs::metadata(a), fs::metadata(b)) {
        use std::os::unix::fs::MetadataExt;
        if ma.dev() == mb.dev() && ma.ino() == mb.ino() {
            return true;
        }
    }
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => false,
    }
}

fn parse_git_version(stdout: &str) -> Result<(u32, u32), String> {
    let line = stdout
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let rest = line.strip_prefix("git version ").ok_or_else(|| {
        format!("Git 2.54 or later is required (unrecognized git --version output: {line})")
    })?;
    let token = rest.split_whitespace().next().unwrap_or(rest);
    let mut parts = token.split('.');
    let major: u32 = parts.next().and_then(|s| s.parse().ok()).ok_or_else(|| {
        format!("Git 2.54 or later is required (could not parse version from: {line})")
    })?;
    let minor: u32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    Ok((major, minor))
}

fn git_meets_floor(major: u32, minor: u32) -> bool {
    major > GIT_FLOOR_MAJOR || (major == GIT_FLOOR_MAJOR && minor >= GIT_FLOOR_MINOR)
}

fn utc_stamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    utc_stamp_secs(secs)
}

fn utc_stamp_secs(secs: u64) -> String {
    let days = (secs / 86400) as i64;
    let rem = secs % 86400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    let (y, m, d) = civil_from_unix_days(days);
    format!("{y:04}{m:02}{d:02}T{hour:02}{min:02}{sec:02}Z")
}

fn civil_from_unix_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m as u32, d as u32)
}

fn lines(stdout: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(stdout)
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn emit(out: &mut dyn Write, line: &str) -> Result<(), String> {
    writeln!(out, "{line}").map_err(|e| format!("stdout: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_version_2_54_meets_floor() {
        assert_eq!(parse_git_version("git version 2.54.0").unwrap(), (2, 54));
        assert!(git_meets_floor(2, 54));
        assert!(git_meets_floor(2, 56));
        assert!(git_meets_floor(3, 0));
    }

    #[test]
    fn git_version_2_40_does_not_meet_floor() {
        assert_eq!(parse_git_version("git version 2.40.0").unwrap(), (2, 40));
        assert!(!git_meets_floor(2, 40));
        assert!(!git_meets_floor(2, 53));
        let err = parse_git_version("not git").unwrap_err();
        assert!(err.contains("2.54"), "{err}");
    }

    #[test]
    fn parse_args_flags() {
        let o = parse_args(["setup-git-hook", "--dry-run", "--rename-stale"]).unwrap();
        assert!(o.dry_run && o.rename_stale && !o.help);
        assert_eq!(
            parse_args(["setup-git-hook", "--nope"]).unwrap_err(),
            "unknown argument: --nope"
        );
    }

    #[test]
    fn utc_stamp_epoch() {
        assert_eq!(utc_stamp_secs(0), "19700101T000000Z");
    }
}
