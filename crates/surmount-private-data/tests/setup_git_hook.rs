//! Dest-contracts for `setup-git-hook`.
//!
//! Hermetic git: GIT_CONFIG_NOSYSTEM plus GIT_CONFIG_GLOBAL to an empty file
//! in the tempdir. The real-git test fails if GIT_CONFIG_GLOBAL is unset.
//! Never writes Hunter's ~/.git-hooks.

use std::collections::BTreeMap;
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_setup-git-hook")
}

fn real_pre_commit() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../script/git-hooks/pre-commit")
}

static SEQ: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let p = std::env::temp_dir().join(format!(
        "surmount-setup-git-hook-{label}-{n}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

fn which_git() -> PathBuf {
    which_tool("git")
}

fn which_tool(name: &str) -> PathBuf {
    let path = env::var_os("PATH").unwrap_or_default();
    for dir in env::split_paths(&path) {
        let p = dir.join(name);
        if p.is_file() {
            return p;
        }
    }
    panic!("{name} must be on PATH for setup-git-hook tests");
}

fn write_exec(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    write_exec_via_child_sh(path, body);
}

fn sh_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

struct World {
    sandbox: PathBuf,
    repo: PathBuf,
    profile_bin: PathBuf,
    nix_log: PathBuf,
    git_log: PathBuf,
    stamp_log: PathBuf,
    path: OsString,
    hooks_fixture: PathBuf,
    outside: PathBuf,
    markers: PathBuf,
    global_config: PathBuf,
    stale_dir: PathBuf,
}

struct WorldOpts {
    hooks_path: bool,
    post_commit: bool,
    stale_first: bool,
    stale_profile: bool,
    hookdir_chains: bool,
}

fn prepare_world(label: &str, opts: WorldOpts) -> World {
    let sandbox = temp_dir(label);
    let repo = sandbox.join("repo");
    let tools = sandbox.join("tools");
    let profile_dir = sandbox.join(".nix-profile").join("bin");
    let markers = sandbox.join("markers");
    let hooks_fixture = sandbox.join("hooks-fixture");
    fs::create_dir_all(&repo).unwrap();
    fs::create_dir_all(&tools).unwrap();
    fs::create_dir_all(&profile_dir).unwrap();
    fs::create_dir_all(&markers).unwrap();
    fs::create_dir_all(&hooks_fixture).unwrap();

    let global_config = sandbox.join(".gitconfig-empty");
    fs::write(&global_config, b"").unwrap();
    let outside = sandbox.join("outside-fixture.txt");
    fs::write(&outside, b"outside-bytes-v1\n").unwrap();

    let git_log = sandbox.join("git-argv.log");
    let nix_log = sandbox.join("nix-argv.log");
    let stamp_log = sandbox.join("stamp-argv.log");
    fs::write(&git_log, b"").unwrap();
    fs::write(&nix_log, b"").unwrap();
    fs::write(&stamp_log, b"").unwrap();

    let real_git = which_git();
    write_exec(
        &tools.join("git"),
        &format!(
            "#!/bin/sh\nset -eu\nprintf '%s\\n' \"$*\" >> {log}\nexec {git} \"$@\"\n",
            log = sh_single_quote(&git_log.to_string_lossy()),
            git = sh_single_quote(&real_git.to_string_lossy()),
        ),
    );
    let profile_bin = profile_dir.join("surmount-private-data");
    let current_scanner = tools.join("current-scanner");
    let current_body = format!(
        "#!/bin/sh\nset -eu\nprintf '%s\\n' \"$0 $*\" >> {log}\nif [ \"${{1-}}\" = --require-current-stamp ]; then\n  exit 0\nfi\nif [ \"${{1-}}\" = --git-hook ]; then\n  if [ -z \"${{2-}}\" ]; then\n    echo 'setup-git-hook-test: --git-hook requires pre-commit or pre-push' >&2\n    exit 1\n  fi\n  echo ran >> {mark}/config-\"$2\"\n  exit 0\nfi\nexit 0\n",
        log = sh_single_quote(&stamp_log.to_string_lossy()),
        mark = sh_single_quote(&markers.to_string_lossy()),
    );
    let stale_body = format!(
        "#!/bin/sh\nset -eu\nprintf '%s\\n' \"$0 $*\" >> {log}\nif [ \"${{1-}}\" = --require-current-stamp ]; then\n  echo stale-scanner-binary >&2\n  exit 1\nfi\nexit 0\n",
        log = sh_single_quote(&stamp_log.to_string_lossy()),
    );
    write_exec(&current_scanner, &current_body);
    write_exec(
        &profile_bin,
        if opts.stale_profile {
            &stale_body
        } else {
            &current_body
        },
    );
    write_exec(
        &tools.join("nix"),
        &format!(
            "#!/bin/sh\nset -eu\nprintf '%s\\n' \"$*\" >> {log}\nfor a in \"$@\"; do\n  if [ \"$a\" = install ]; then\n    echo 'nix profile install is forbidden' >&2\n    exit 2\n  fi\n  if [ \"$a\" = --all ]; then\n    echo 'nix profile --all is forbidden' >&2\n    exit 2\n  fi\ndone\nif [ \"${{1-}}\" = --builders ]; then\n  shift 2\nfi\nif [ \"${{1-}}\" = profile ] && [ \"${{2-}}\" = remove ] && [ \"${{3-}}\" = surmount-private-data ] && [ $# -eq 3 ]; then\n  {rm} -f {bin}\n  echo removed\n  exit 0\nfi\nif [ \"${{1-}}\" = profile ] && [ \"${{2-}}\" = add ] && [ \"${{3-}}\" = '.#surmount-private-data' ] && [ $# -eq 3 ]; then\n  {cp} {cur} {bin}\n  {chmod} 755 {bin}\n  echo added\n  exit 0\nfi\necho \"unexpected nix argv: $*\" >&2\nexit 1\n",
            log = sh_single_quote(&nix_log.to_string_lossy()),
            bin = sh_single_quote(&profile_bin.to_string_lossy()),
            cur = sh_single_quote(&current_scanner.to_string_lossy()),
            rm = sh_single_quote(&which_tool("rm").to_string_lossy()),
            cp = sh_single_quote(&which_tool("cp").to_string_lossy()),
            chmod = sh_single_quote(&which_tool("chmod").to_string_lossy()),
        ),
    );

    let src = real_pre_commit();
    let bytes = fs::read(&src).unwrap_or_else(|e| panic!("read {}: {e}", src.display()));
    let hooks = repo.join("script/git-hooks");
    fs::create_dir_all(&hooks).unwrap();
    write_exec(
        &hooks.join("pre-commit"),
        std::str::from_utf8(&bytes).expect("pre-commit hook is utf-8"),
    );
    symlink("pre-commit", hooks.join("pre-push")).unwrap();

    let stale_dir = sandbox.join("stale-bin");
    fs::create_dir_all(&stale_dir).unwrap();
    write_exec(
        &stale_dir.join("surmount-private-data"),
        "#!/bin/sh\nset -eu\necho stale-scanner\nexit 0\n",
    );

    let mut path_dirs = Vec::new();
    if opts.stale_first {
        path_dirs.push(stale_dir.clone());
    }
    path_dirs.push(tools.clone());
    path_dirs.push(profile_dir);
    let path = env::join_paths(&path_dirs).expect("PATH");

    let world = World {
        sandbox,
        repo,
        profile_bin,
        nix_log,
        git_log,
        stamp_log,
        path,
        hooks_fixture,
        outside,
        markers,
        global_config,
        stale_dir,
    };

    git_init(&world);
    if opts.hooks_path {
        let mark = sh_single_quote(&world.markers.to_string_lossy());
        let body = if opts.hookdir_chains {
            // horizon model: ~/.git-hooks/pre-commit runs the repo shim.
            format!(
                "#!/bin/sh\nset -eu\necho hookdir-pre-commit >> {mark}/hookdir-pre-commit\ntop=$(git rev-parse --show-toplevel)\n\"$top/script/git-hooks/pre-commit\" || exit 1\nexit 0\n"
            )
        } else {
            // A hooks directory whose pre-commit does not run the repo shim.
            format!(
                "#!/bin/sh\nset -eu\necho hookdir-pre-commit >> {mark}/hookdir-pre-commit\nexit 0\n"
            )
        };
        write_exec(&world.hooks_fixture.join("pre-commit"), &body);
        if opts.post_commit {
            write_exec(
                &world.hooks_fixture.join("post-commit"),
                &format!(
                    "#!/bin/sh\nset -eu\necho post-commit-ran >> {mark}/post-commit\nexit 0\n",
                    mark = sh_single_quote(&world.markers.to_string_lossy()),
                ),
            );
        }
        assert!(
            !world.hooks_fixture.join("pre-push").exists(),
            "horizon model: fixture hooksPath must not have pre-push"
        );
        let hookspath = world.hooks_fixture.to_string_lossy().into_owned();
        assert!(
            git_in(&world)
                .args(["config", "--local", "core.hooksPath", &hookspath])
                .status()
                .unwrap()
                .success()
        );
    }
    world
}

fn default_world(label: &str) -> World {
    prepare_world(
        label,
        WorldOpts {
            hooks_path: true,
            post_commit: false,
            stale_first: false,
            stale_profile: false,
            hookdir_chains: false,
        },
    )
}

fn assert_git_config_global_set(cmd: &Command) {
    let mut set = false;
    for (k, v) in cmd.get_envs() {
        if k == OsStr::new("GIT_CONFIG_GLOBAL") {
            set = v.map(|p| !p.is_empty()).unwrap_or(false);
        }
    }
    assert!(set, "GIT_CONFIG_GLOBAL is unset");
}

fn git_in(world: &World) -> Command {
    assert!(
        world.global_config.is_file(),
        "GIT_CONFIG_GLOBAL file must exist"
    );
    let mut c = Command::new(which_git());
    c.current_dir(&world.repo);
    c.env("HOME", &world.sandbox);
    c.env("GIT_CONFIG_NOSYSTEM", "1");
    c.env("GIT_CONFIG_SYSTEM", "/dev/null");
    c.env("GIT_CONFIG_GLOBAL", &world.global_config);
    c.env("GIT_TERMINAL_PROMPT", "0");
    c.env("GNUPGHOME", world.sandbox.join(".gnupg"));
    assert_git_config_global_set(&c);
    c
}

fn git_init(world: &World) {
    assert!(
        git_in(world)
            .args(["init", "-b", "main"])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        git_in(world)
            .args(["config", "user.email", "test@example.invalid"])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        git_in(world)
            .args(["config", "user.name", "Test"])
            .status()
            .unwrap()
            .success()
    );
    assert!(
        git_in(world)
            .args(["config", "commit.gpgsign", "false"])
            .status()
            .unwrap()
            .success()
    );
}

fn setup_cmd(world: &World, args: &[&str]) -> Command {
    assert!(
        world.global_config.is_file(),
        "GIT_CONFIG_GLOBAL file must exist"
    );
    let mut c = Command::new(bin());
    c.current_dir(&world.repo);
    c.args(args);
    c.env("HOME", &world.sandbox);
    c.env("PATH", &world.path);
    c.env("NIX_PROFILE", world.sandbox.join(".nix-profile"));
    c.env("GIT_CONFIG_NOSYSTEM", "1");
    c.env("GIT_CONFIG_SYSTEM", "/dev/null");
    c.env("GIT_CONFIG_GLOBAL", &world.global_config);
    c.env("GIT_TERMINAL_PROMPT", "0");
    assert_git_config_global_set(&c);
    c
}

fn run_setup(world: &World, args: &[&str]) -> Output {
    setup_cmd(world, args).output().expect("run setup-git-hook")
}

fn combined(out: &Output) -> String {
    let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
    s.push_str(&String::from_utf8_lossy(&out.stderr));
    s
}

fn stdout_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn local_list(world: &World) -> String {
    let out = git_in(world)
        .args(["config", "--local", "--list"])
        .output()
        .expect("git config --list");
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn hook_lines(world: &World) -> Vec<String> {
    let mut v: Vec<String> = local_list(world)
        .lines()
        .filter(|l| l.starts_with("hook."))
        .map(|s| s.to_string())
        .collect();
    v.sort();
    v
}

fn hook_map(world: &World) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    for line in hook_lines(world) {
        if let Some((k, v)) = line.split_once('=') {
            m.insert(k.to_string(), v.to_string());
        }
    }
    m
}

fn get_all(world: &World, key: &str) -> Vec<String> {
    let out = git_in(world)
        .args(["config", "--local", "--get-all", key])
        .output()
        .expect("get-all");
    match out.status.code() {
        Some(0) => String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Some(1) => Vec::new(),
        _ => panic!(
            "git config --get-all {key}: {}",
            String::from_utf8_lossy(&out.stderr)
        ),
    }
}

fn assert_exactly_two_named_hooks(world: &World) {
    let want_commit = world
        .repo
        .join("script/git-hooks/pre-commit")
        .to_string_lossy()
        .into_owned();
    let want_push = world
        .repo
        .join("script/git-hooks/pre-push")
        .to_string_lossy()
        .into_owned();
    let m = hook_map(world);
    let keys: Vec<&str> = m.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        [
            "hook.surmount-private-data-pre-commit.command",
            "hook.surmount-private-data-pre-commit.event",
            "hook.surmount-private-data-pre-push.command",
            "hook.surmount-private-data-pre-push.event",
        ]
    );
    assert_eq!(
        m.get("hook.surmount-private-data-pre-commit.command")
            .map(String::as_str),
        Some(want_commit.as_str())
    );
    assert_eq!(
        m.get("hook.surmount-private-data-pre-commit.event")
            .map(String::as_str),
        Some("pre-commit")
    );
    assert_eq!(
        m.get("hook.surmount-private-data-pre-push.command")
            .map(String::as_str),
        Some(want_push.as_str())
    );
    assert_eq!(
        m.get("hook.surmount-private-data-pre-push.event")
            .map(String::as_str),
        Some("pre-push")
    );
    assert_eq!(
        get_all(world, "hook.surmount-private-data-pre-commit.event"),
        ["pre-commit"]
    );
    assert_eq!(
        get_all(world, "hook.surmount-private-data-pre-push.event"),
        ["pre-push"]
    );
    let list = local_list(world);
    assert!(
        !list.contains(".enabled="),
        "hook.*.enabled must stay unset (Git default enabled): {list}"
    );
    assert!(
        !list.contains("post-commit"),
        "must not write post-commit config: {list}"
    );
}

/// Horizon model: the hooks directory already runs the repo pre-commit shim,
/// so only the pre-push entry is configured locally.
fn assert_only_pre_push_named_hook(world: &World) {
    let want_push = world
        .repo
        .join("script/git-hooks/pre-push")
        .to_string_lossy()
        .into_owned();
    let m = hook_map(world);
    let keys: Vec<&str> = m.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        [
            "hook.surmount-private-data-pre-push.command",
            "hook.surmount-private-data-pre-push.event",
        ]
    );
    assert_eq!(
        m.get("hook.surmount-private-data-pre-push.command")
            .map(String::as_str),
        Some(want_push.as_str())
    );
    assert_eq!(
        get_all(world, "hook.surmount-private-data-pre-push.event"),
        ["pre-push"]
    );
}

fn assert_git_argv_clean(world: &World) {
    let log = fs::read_to_string(&world.git_log).unwrap_or_default();
    assert!(!log.contains("--global"), "git argv: {log}");
    assert!(!log.contains("core.hooksPath"), "git argv: {log}");
    assert!(!log.contains("--add"), "git argv: {log}");
    assert!(!log.contains("--append"), "git argv: {log}");
    assert!(!log.contains("post-commit"), "git argv: {log}");
    assert!(!log.contains(".enabled"), "git argv: {log}");
}

#[test]
fn setup_nix_argv_is_profile_add_never_install() {
    // Stale entry, so setup must replace it; a current entry is not touched
    // (setup_current_profile_entry_is_not_reinstalled).
    let world = prepare_world(
        "a-nix",
        WorldOpts {
            hooks_path: true,
            post_commit: false,
            stale_first: false,
            stale_profile: true,
            hookdir_chains: false,
        },
    );
    let out = run_setup(&world, &[]);
    assert!(out.status.success(), "{}", combined(&out));
    let log = fs::read_to_string(&world.nix_log).unwrap();
    assert!(
        log.contains("profile remove surmount-private-data"),
        "must remove only the scanner entry: {log}"
    );
    assert!(
        log.contains("profile add .#surmount-private-data"),
        "must add the current checkout attr: {log}"
    );
    assert!(!log.contains("install"), "never nix profile install: {log}");
    assert!(
        !log.contains("--all"),
        "never touch other profile entries: {log}"
    );
}

#[test]
fn setup_git_argv_never_global_or_core_hooks_path() {
    let world = default_world("b-git-argv");
    let out = run_setup(&world, &[]);
    assert!(out.status.success(), "{}", combined(&out));
    assert_git_argv_clean(&world);
}

#[test]
fn setup_local_config_is_exactly_two_named_hooks() {
    let world = default_world("c-hooks");
    let out = run_setup(&world, &[]);
    assert!(out.status.success(), "{}", combined(&out));
    assert_exactly_two_named_hooks(&world);
}

#[test]
fn setup_rerun_is_noop() {
    let world = default_world("d-rerun");
    let first = run_setup(&world, &[]);
    assert!(first.status.success(), "{}", combined(&first));
    assert_exactly_two_named_hooks(&world);
    let config_after_first = fs::read(world.repo.join(".git/config")).unwrap();
    let outside_after_first = fs::read(&world.outside).unwrap();
    let fixture_after_first = fs::read(world.hooks_fixture.join("pre-commit")).unwrap();
    let second = run_setup(&world, &[]);
    assert!(second.status.success(), "{}", combined(&second));
    let text = stdout_of(&second);
    assert!(
        text.contains("hook.surmount-private-data-pre-commit already set"),
        "{text}"
    );
    assert!(
        text.contains("hook.surmount-private-data-pre-push already set"),
        "{text}"
    );
    assert_exactly_two_named_hooks(&world);
    assert_eq!(
        fs::read(world.repo.join(".git/config")).unwrap(),
        config_after_first
    );
    assert_eq!(fs::read(&world.outside).unwrap(), outside_after_first);
    assert_eq!(
        fs::read(world.hooks_fixture.join("pre-commit")).unwrap(),
        fixture_after_first
    );
}

#[test]
fn setup_real_git_horizon_model_hooks_path() {
    let world = prepare_world(
        "e-horizon",
        WorldOpts {
            hooks_path: true,
            post_commit: true,
            stale_first: false,
            stale_profile: false,
            hookdir_chains: true,
        },
    );
    assert!(
        world.hooks_fixture.join("pre-commit").is_file(),
        "horizon model: fixture pre-commit"
    );
    assert!(
        world.hooks_fixture.join("post-commit").is_file(),
        "horizon model: fixture may have post-commit"
    );
    assert!(
        !world.hooks_fixture.join("pre-push").exists(),
        "horizon model: fixture hooksPath must not have pre-push"
    );

    let pre_commit_bytes = fs::read(world.hooks_fixture.join("pre-commit")).unwrap();
    let post_commit_bytes = fs::read(world.hooks_fixture.join("post-commit")).unwrap();
    let canary = world.sandbox.parent().unwrap().join(format!(
        "setup-git-hook-canary-{}",
        world.sandbox.file_name().unwrap().to_string_lossy()
    ));
    fs::write(&canary, b"canary-outside-tempdir\n").unwrap();
    let canary_meta = fs::metadata(&canary).unwrap();

    let out = run_setup(&world, &[]);
    assert!(out.status.success(), "{}", combined(&out));
    let text = stdout_of(&out);
    assert!(
        text.contains("git config: hook.surmount-private-data-pre-commit not needed"),
        "must say the local pre-commit entry is not needed: {text}"
    );
    assert!(text.contains("script/git-hooks/pre-commit"), "{text}");
    assert_only_pre_push_named_hook(&world);
    assert_git_argv_clean(&world);

    assert_eq!(
        fs::read(world.hooks_fixture.join("pre-commit")).unwrap(),
        pre_commit_bytes,
        "fixture pre-commit bytes changed"
    );
    assert_eq!(
        fs::read(world.hooks_fixture.join("post-commit")).unwrap(),
        post_commit_bytes,
        "setup must not touch post-commit files"
    );
    assert_eq!(fs::read(&canary).unwrap(), b"canary-outside-tempdir\n");
    assert_eq!(
        fs::metadata(&canary).unwrap().modified().unwrap(),
        canary_meta.modified().unwrap()
    );
    let _ = fs::remove_file(&canary);
    assert!(
        !world.markers.join("post-commit").exists(),
        "setup must not run post-commit"
    );

    let list_commit = git_in(&world)
        .args(["hook", "list", "--show-scope", "pre-commit"])
        .output()
        .expect("hook list pre-commit");
    assert!(list_commit.status.success(), "{}", combined(&list_commit));
    let commit_list = combined(&list_commit);
    assert!(
        !commit_list.contains("surmount-private-data-pre-commit"),
        "the hookdir already runs the repo shim; no second local entry: {commit_list}"
    );
    assert!(
        commit_list.contains("hookdir") || commit_list.contains("hook from hookdir"),
        "pre-commit must show hookdir hook: {commit_list}"
    );

    let list_push = git_in(&world)
        .args(["hook", "list", "--show-scope", "pre-push"])
        .output()
        .expect("hook list pre-push");
    assert!(list_push.status.success(), "{}", combined(&list_push));
    let push_list = combined(&list_push);
    assert!(
        push_list.contains("surmount-private-data-pre-push"),
        "{push_list}"
    );
    assert!(push_list.contains("local"), "{push_list}");
    assert!(
        !push_list.to_ascii_lowercase().contains("hookdir"),
        "pre-push must not show a hookdir hook: {push_list}"
    );

    fs::write(world.repo.join("ok.txt"), "ok\n").unwrap();
    assert!(
        git_in(&world)
            .args(["add", "ok.txt"])
            .status()
            .unwrap()
            .success()
    );
    let mut commit = git_in(&world);
    commit.args(["commit", "-m", "init"]);
    commit.env(
        "PATH",
        env::join_paths([
            world.profile_bin.parent().unwrap().to_path_buf(),
            which_git().parent().unwrap().to_path_buf(),
            which_tool("rm").parent().unwrap().to_path_buf(),
        ])
        .unwrap(),
    );
    let commit_out = commit.output().expect("git commit");
    assert!(
        commit_out.status.success(),
        "commit failed: {}",
        combined(&commit_out)
    );
    assert!(
        world.markers.join("hookdir-pre-commit").is_file(),
        "hookdir pre-commit must run on commit"
    );
    let scans = fs::read_to_string(world.markers.join("config-pre-commit"))
        .expect("the scanner must run on commit through the hookdir chain");
    assert_eq!(
        scans.lines().count(),
        1,
        "the scanner must run exactly once per commit: {scans:?}"
    );

    let origin = world.sandbox.join("origin.git");
    assert!(
        Command::new(which_git())
            .args(["init", "--bare", "-b", "main"])
            .arg(&origin)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", &world.global_config)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        git_in(&world)
            .args(["remote", "add", "origin"])
            .arg(&origin)
            .status()
            .unwrap()
            .success()
    );
    let mut push = git_in(&world);
    push.args(["push", "-u", "origin", "main"]);
    push.env(
        "PATH",
        env::join_paths([
            world.profile_bin.parent().unwrap().to_path_buf(),
            which_git().parent().unwrap().to_path_buf(),
            which_tool("rm").parent().unwrap().to_path_buf(),
        ])
        .unwrap(),
    );
    let push_out = push.output().expect("git push");
    assert!(
        push_out.status.success(),
        "push failed: {}",
        combined(&push_out)
    );
    assert!(
        world.markers.join("config-pre-push").is_file(),
        "configured pre-push must run; horizon hooksPath has no pre-push"
    );

    assert_eq!(
        fs::read(world.hooks_fixture.join("pre-commit")).unwrap(),
        pre_commit_bytes
    );
    assert_eq!(
        fs::read(world.hooks_fixture.join("post-commit")).unwrap(),
        post_commit_bytes
    );
    assert!(
        !world.hooks_fixture.join("pre-push").exists(),
        "must not create fixture pre-push"
    );
}

#[test]
fn setup_stale_path_winner_renames_by_default() {
    let world = prepare_world(
        "f-stale",
        WorldOpts {
            hooks_path: true,
            post_commit: false,
            stale_first: true,
            stale_profile: false,
            hookdir_chains: false,
        },
    );
    let stale = world.stale_dir.join("surmount-private-data");
    let before = fs::read(&stale).unwrap();
    let out = run_setup(&world, &[]);
    assert!(
        out.status.success(),
        "default setup must rename a stale PATH winner: {}",
        combined(&out)
    );
    let text = stdout_of(&out);
    assert!(
        text.contains("PATH: renamed"),
        "must print that it renamed: {text}"
    );
    assert!(
        !text.contains("would rename"),
        "real setup must not print would rename: {text}"
    );
    assert!(!stale.exists(), "stale PATH winner must be renamed aside");
    let mut dests: Vec<PathBuf> = fs::read_dir(&world.stale_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();
    dests.sort();
    assert_eq!(dests.len(), 1, "{dests:?}");
    let dest = &dests[0];
    let name = dest.file_name().unwrap().to_string_lossy();
    assert!(name.starts_with("surmount-private-data.stale-"), "{name}");
    assert!(name.ends_with('Z'), "{name}");
    assert_eq!(fs::read(dest).unwrap(), before, "rename must not delete");
    assert!(
        text.contains(&dest.to_string_lossy().to_string()),
        "must print the aside path: {text}"
    );
    assert!(
        text.contains(&world.profile_bin.to_string_lossy().to_string()),
        "PATH winner after rename must be the profile binary: {text}"
    );
    assert_exactly_two_named_hooks(&world);
}

#[test]
fn setup_dry_run_would_rename_stale_and_writes_nothing() {
    for args in [&["--dry-run"][..], &["--dry-run", "--rename-stale"][..]] {
        let world = prepare_world(
            "dry-stale",
            WorldOpts {
                hooks_path: true,
                post_commit: false,
                stale_first: true,
                stale_profile: false,
                hookdir_chains: false,
            },
        );
        let stale = world.stale_dir.join("surmount-private-data");
        let before = fs::read(&stale).unwrap();
        let out = run_setup(&world, args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "dry-run with a stale PATH winner must exit 0: args={args:?} {}",
            combined(&out)
        );
        let text = combined(&out);
        assert!(
            text.contains("would rename"),
            "dry-run must print would rename: args={args:?} {text}"
        );
        assert!(
            !text.contains("PATH: renamed"),
            "dry-run must not print success-tense renamed: args={args:?} {text}"
        );
        assert!(
            !text.contains("after --rename-stale"),
            "dry-run must not fail as if PATH still had the stale winner: args={args:?} {text}"
        );
        assert!(
            !text.contains("is not the profile binary"),
            "dry-run must not print leftover PATH-winner failure: args={args:?} {text}"
        );
        assert!(stale.is_file(), "dry-run must not rename: args={args:?}");
        assert_eq!(fs::read(&stale).unwrap(), before);
        let stale_siblings: Vec<_> = fs::read_dir(&world.stale_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name())
            .collect();
        assert!(
            !stale_siblings
                .iter()
                .any(|n| n.to_string_lossy().contains("stale-")),
            "dry-run must not write a .stale- aside: args={args:?} {stale_siblings:?}"
        );
        assert!(
            hook_lines(&world).is_empty(),
            "dry-run must not write hooks: args={args:?} {:?}",
            hook_lines(&world)
        );
    }
}

#[test]
fn setup_unwritable_stale_path_winner_fails_and_does_not_rename() {
    let world = prepare_world(
        "unwritable-stale",
        WorldOpts {
            hooks_path: true,
            post_commit: false,
            stale_first: true,
            stale_profile: false,
            hookdir_chains: false,
        },
    );
    let stale = world.stale_dir.join("surmount-private-data");
    let before = fs::read(&stale).unwrap();
    let mut perms = fs::metadata(&stale).unwrap().permissions();
    perms.set_mode(0o555);
    fs::set_permissions(&stale, perms).unwrap();
    let out = run_setup(&world, &[]);
    assert_eq!(out.status.code(), Some(1), "{}", combined(&out));
    let text = combined(&out);
    assert!(
        text.contains(&stale.to_string_lossy().to_string()),
        "must name the unwritable file: {text}"
    );
    assert!(
        text.contains("not writable"),
        "must say the stale file is not writable: {text}"
    );
    assert!(stale.is_file(), "must not rename an unwritable stale file");
    assert_eq!(fs::read(&stale).unwrap(), before);
    let stale_siblings: Vec<_> = fs::read_dir(&world.stale_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name())
        .collect();
    assert!(
        !stale_siblings
            .iter()
            .any(|n| n.to_string_lossy().contains("stale-")),
        "must not write a .stale- aside: {stale_siblings:?}"
    );
    assert!(hook_lines(&world).is_empty(), "{:?}", hook_lines(&world));
}

#[test]
fn setup_stale_path_winner_outside_home_fails_and_does_not_rename() {
    let world = default_world("outside-home");
    let outside_dir = temp_dir("stale-outside-home");
    let stale = outside_dir.join("surmount-private-data");
    write_exec(&stale, "#!/bin/sh\nset -eu\necho stale-scanner\nexit 0\n");
    assert!(
        !stale.starts_with(&world.sandbox),
        "stale fixture must sit outside temp HOME {}",
        world.sandbox.display()
    );
    let tools = world.sandbox.join("tools");
    let profile_dir = world.profile_bin.parent().unwrap();
    let path = env::join_paths([&outside_dir, &tools, profile_dir]).expect("PATH");
    let mut c = setup_cmd(&world, &[]);
    c.env("PATH", &path);
    let out = c.output().expect("run setup-git-hook");
    assert_eq!(out.status.code(), Some(1), "{}", combined(&out));
    let text = combined(&out);
    assert!(
        text.contains(&stale.to_string_lossy().to_string()),
        "must name the file outside HOME: {text}"
    );
    assert!(
        text.contains("outside HOME"),
        "must say the stale file is outside HOME: {text}"
    );
    assert!(stale.is_file(), "must not rename a stale file outside HOME");
    let stale_siblings: Vec<_> = fs::read_dir(&outside_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name())
        .collect();
    assert!(
        !stale_siblings
            .iter()
            .any(|n| n.to_string_lossy().contains("stale-")),
        "must not write a .stale- aside outside HOME: {stale_siblings:?}"
    );
    assert!(hook_lines(&world).is_empty(), "{:?}", hook_lines(&world));
}

#[test]
fn setup_profile_binary_not_on_path_prints_fish_cause_and_conf_d_fix() {
    let world = default_world("fish-path");
    assert!(
        world.profile_bin.is_file(),
        "profile binary must exist for this dest-test"
    );
    let tools = world.sandbox.join("tools");
    let path = env::join_paths([&tools]).expect("PATH");
    let mut c = setup_cmd(&world, &[]);
    c.env("PATH", &path);
    c.env("SHELL", world.sandbox.join("bin").join("fish"));
    let out = c.output().expect("run setup-git-hook");
    assert_eq!(out.status.code(), Some(1), "{}", combined(&out));
    let text = combined(&out);
    assert!(
        text.contains("not on PATH"),
        "must say the profile binary is not on PATH: {text}"
    );
    assert!(
        text.contains(&world.profile_bin.to_string_lossy().to_string()),
        "must name the profile binary: {text}"
    );
    assert!(
        text.contains("fish does not read /etc/profile.d/nix-daemon.fish"),
        "must name the fish PATH cause: {text}"
    );
    assert!(
        text.contains(".config/fish/conf.d"),
        "must name the conf.d source fix: {text}"
    );
    assert!(
        !text.contains("move that file aside"),
        "must not tell the user to rename when there is nothing to move: {text}"
    );
    assert!(
        !text.contains("--rename-stale"),
        "must not tell the user to pass --rename-stale when there is nothing to move: {text}"
    );
    assert!(
        !world.sandbox.join(".config").exists(),
        "setup must not edit fish dotfiles under temp HOME"
    );
    assert!(hook_lines(&world).is_empty(), "{:?}", hook_lines(&world));
}

#[test]
fn setup_rename_stale_renames_and_does_not_delete() {
    let world = prepare_world(
        "f-rename",
        WorldOpts {
            hooks_path: true,
            post_commit: false,
            stale_first: true,
            stale_profile: false,
            hookdir_chains: false,
        },
    );
    let stale = world.stale_dir.join("surmount-private-data");
    let before = fs::read(&stale).unwrap();
    let out = run_setup(&world, &["--rename-stale"]);
    assert!(out.status.success(), "{}", combined(&out));
    assert!(!stale.exists(), "source name must be gone after rename");
    let mut dests: Vec<PathBuf> = fs::read_dir(&world.stale_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();
    dests.sort();
    assert_eq!(dests.len(), 1, "{dests:?}");
    let dest = &dests[0];
    let name = dest.file_name().unwrap().to_string_lossy();
    assert!(name.starts_with("surmount-private-data.stale-"), "{name}");
    assert!(name.ends_with('Z'), "{name}");
    assert_eq!(fs::read(dest).unwrap(), before, "rename must not delete");
    assert_exactly_two_named_hooks(&world);
}

#[test]
fn setup_stamp_invoked_on_profile_path() {
    let world = default_world("g-stamp");
    let out = run_setup(&world, &[]);
    assert!(out.status.success(), "{}", combined(&out));
    let log = fs::read_to_string(&world.stamp_log).unwrap();
    assert!(log.contains("--require-current-stamp"), "stamp argv: {log}");
    assert!(
        log.contains(&world.profile_bin.to_string_lossy().to_string()),
        "stamp must run the profile path: {log}"
    );
}

#[test]
fn setup_stdout_names_changes() {
    let world = default_world("h-stdout");
    let out = run_setup(&world, &[]);
    assert!(out.status.success(), "{}", combined(&out));
    let text = stdout_of(&out);
    assert!(
        text.contains("nix profile: current .#surmount-private-data"),
        "{text}"
    );
    assert!(
        text.contains("hook.surmount-private-data-pre-commit.command"),
        "{text}"
    );
    assert!(
        text.contains("hook.surmount-private-data-pre-push.command"),
        "{text}"
    );
    assert!(text.contains("PATH:"), "{text}");
    assert!(text.contains("--require-current-stamp"), "{text}");
}

#[test]
fn setup_older_first_git_fails_closed_naming_2_54_floor() {
    let sandbox = temp_dir("i-old-git");
    let global_config = sandbox.join(".gitconfig-empty");
    fs::write(&global_config, b"").unwrap();
    let old_dir = sandbox.join("old-git");
    let new_dir = sandbox.join("new-git");
    fs::create_dir_all(&old_dir).unwrap();
    fs::create_dir_all(&new_dir).unwrap();
    write_exec(
        &old_dir.join("git"),
        "#!/bin/sh\nset -eu\nif [ \"${1-}\" = --version ]; then\n  echo 'git version 2.40.0'\n  exit 0\nfi\necho \"old git must not be skipped: $*\" >&2\nexit 1\n",
    );
    let real_git = which_git();
    write_exec(
        &new_dir.join("git"),
        &format!(
            "#!/bin/sh\nset -eu\nexec {git} \"$@\"\n",
            git = sh_single_quote(&real_git.to_string_lossy()),
        ),
    );
    let path = env::join_paths([&old_dir, &new_dir]).unwrap();
    let mut c = Command::new(bin());
    c.current_dir(&sandbox);
    c.env("HOME", &sandbox);
    c.env("PATH", &path);
    c.env("GIT_CONFIG_NOSYSTEM", "1");
    c.env("GIT_CONFIG_GLOBAL", &global_config);
    assert_git_config_global_set(&c);
    let out = c.output().expect("setup with old git first");
    assert_eq!(out.status.code(), Some(1), "{}", combined(&out));
    let text = combined(&out);
    assert!(text.contains("2.54"), "must name the 2.54 floor: {text}");
    assert!(
        text.contains("2.40") || text.contains(&old_dir.to_string_lossy().to_string()),
        "{text}"
    );
}

#[test]
fn setup_dry_run_prints_change_list_and_writes_nothing() {
    let world = default_world("dry-run");
    let config_before = fs::read(world.repo.join(".git/config")).unwrap();
    let fixture_before = fs::read(world.hooks_fixture.join("pre-commit")).unwrap();
    let outside_before = fs::read(&world.outside).unwrap();
    let out = run_setup(&world, &["--dry-run"]);
    assert!(out.status.success(), "{}", combined(&out));
    let text = stdout_of(&out);
    assert!(
        text.contains("nix profile: current .#surmount-private-data"),
        "{text}"
    );
    assert!(
        text.contains("hook.surmount-private-data-pre-push"),
        "{text}"
    );
    assert!(hook_lines(&world).is_empty(), "{:?}", hook_lines(&world));
    assert_eq!(
        fs::read(world.repo.join(".git/config")).unwrap(),
        config_before
    );
    assert_eq!(
        fs::read(world.hooks_fixture.join("pre-commit")).unwrap(),
        fixture_before
    );
    assert_eq!(fs::read(&world.outside).unwrap(), outside_before);
    assert!(
        fs::read_to_string(&world.nix_log)
            .unwrap()
            .trim()
            .is_empty(),
        "dry-run must not run nix"
    );
}

#[test]
fn setup_stale_profile_entry_upgrades_then_stamp_passes() {
    let world = prepare_world(
        "stale-profile",
        WorldOpts {
            hooks_path: true,
            post_commit: false,
            stale_first: false,
            stale_profile: true,
            hookdir_chains: false,
        },
    );
    let stale_bytes = fs::read(&world.profile_bin).unwrap();
    let out = run_setup(&world, &[]);
    assert!(
        out.status.success(),
        "setup must upgrade a stale profile entry then pass stamp: {}",
        combined(&out)
    );
    let text = stdout_of(&out);
    assert!(
        text.contains("nix profile: upgraded"),
        "must print that it upgraded: {text}"
    );
    assert!(
        !text.contains("would upgrade"),
        "live setup must not print would upgrade: {text}"
    );
    assert!(
        !text.contains("already in profile"),
        "must not stop at already in profile: {text}"
    );
    let log = fs::read_to_string(&world.nix_log).unwrap();
    assert!(
        log.contains("profile remove surmount-private-data"),
        "must remove only that named entry: {log}"
    );
    assert!(
        log.contains("profile add .#surmount-private-data"),
        "must add the current checkout attr: {log}"
    );
    assert!(!log.contains("install"), "never nix profile install: {log}");
    assert!(
        !log.contains("--all"),
        "never touch other profile entries: {log}"
    );
    let stamp = fs::read_to_string(&world.stamp_log).unwrap();
    assert!(
        stamp.contains("--require-current-stamp"),
        "stamp check must run after upgrade: {stamp}"
    );
    assert_ne!(
        fs::read(&world.profile_bin).unwrap(),
        stale_bytes,
        "upgrade must replace the stale profile binary"
    );

    let world_dry = prepare_world(
        "stale-profile-dry",
        WorldOpts {
            hooks_path: true,
            post_commit: false,
            stale_first: false,
            stale_profile: true,
            hookdir_chains: false,
        },
    );
    let dry_bytes = fs::read(&world_dry.profile_bin).unwrap();
    let dry = run_setup(&world_dry, &["--dry-run"]);
    assert_eq!(
        dry.status.code(),
        Some(0),
        "dry-run must exit 0: {}",
        combined(&dry)
    );
    let dry_text = stdout_of(&dry);
    assert!(
        dry_text.contains("would upgrade"),
        "dry-run must print would upgrade: {dry_text}"
    );
    assert!(
        !dry_text.contains("nix profile: upgraded"),
        "dry-run must not print that it upgraded: {dry_text}"
    );
    assert!(
        fs::read_to_string(&world_dry.nix_log)
            .unwrap()
            .trim()
            .is_empty(),
        "dry-run must not invoke nix"
    );
    assert_eq!(
        fs::read(&world_dry.profile_bin).unwrap(),
        dry_bytes,
        "dry-run must not replace the stale profile binary"
    );
}

#[test]
fn setup_unknown_argument_exits_1() {
    let world = default_world("unknown");
    let out = run_setup(&world, &["--not-a-flag"]);
    assert_eq!(out.status.code(), Some(1));
    let text = combined(&out);
    assert!(text.contains("unknown argument: --not-a-flag"), "{text}");
}

#[test]
fn setup_current_profile_entry_is_not_reinstalled() {
    let world = default_world("current-profile");
    let out = run_setup(&world, &[]);
    assert!(out.status.success(), "{}", combined(&out));
    let text = stdout_of(&out);
    assert!(
        text.contains("nix profile: current .#surmount-private-data"),
        "must say the profile entry is already current: {text}"
    );
    assert!(
        !text.contains("nix profile: upgraded"),
        "must not claim an upgrade when nothing changed: {text}"
    );
    let log = fs::read_to_string(&world.nix_log).unwrap();
    assert!(
        log.trim().is_empty(),
        "a current profile entry must not be removed or re-added: {log}"
    );

    let dry = run_setup(&world, &["--dry-run"]);
    assert!(dry.status.success(), "{}", combined(&dry));
    let dry_text = stdout_of(&dry);
    assert!(
        dry_text.contains("nix profile: current .#surmount-private-data"),
        "{dry_text}"
    );
    assert!(!dry_text.contains("would upgrade"), "{dry_text}");
}

fn chaining_world(label: &str) -> World {
    prepare_world(
        label,
        WorldOpts {
            hooks_path: true,
            post_commit: false,
            stale_first: false,
            stale_profile: false,
            hookdir_chains: true,
        },
    )
}

fn set_local(world: &World, key: &str, value: &str) {
    assert!(
        git_in(world)
            .args(["config", "--local", key, value])
            .status()
            .unwrap()
            .success()
    );
}

#[test]
fn setup_unsets_existing_pre_commit_entry_when_hookdir_chains() {
    let world = chaining_world("k-drop");
    let shim = world
        .repo
        .join("script/git-hooks/pre-commit")
        .to_string_lossy()
        .into_owned();
    set_local(
        &world,
        "hook.surmount-private-data-pre-commit.command",
        &shim,
    );
    set_local(
        &world,
        "hook.surmount-private-data-pre-commit.event",
        "pre-commit",
    );

    let dry = run_setup(&world, &["--dry-run"]);
    assert!(dry.status.success(), "{}", combined(&dry));
    let dry_text = stdout_of(&dry);
    assert!(
        dry_text.contains("git config: would unset hook.surmount-private-data-pre-commit.command"),
        "{dry_text}"
    );
    assert!(
        dry_text.contains("git config: would unset hook.surmount-private-data-pre-commit.event"),
        "{dry_text}"
    );
    assert_eq!(
        get_all(&world, "hook.surmount-private-data-pre-commit.command"),
        std::slice::from_ref(&shim),
        "dry run must not change config"
    );

    let out = run_setup(&world, &[]);
    assert!(out.status.success(), "{}", combined(&out));
    let text = stdout_of(&out);
    assert!(
        text.contains("git config: unset hook.surmount-private-data-pre-commit.command"),
        "{text}"
    );
    assert!(
        text.contains("git config: unset hook.surmount-private-data-pre-commit.event"),
        "{text}"
    );
    assert!(
        text.contains("so the scanner runs once per commit"),
        "{text}"
    );
    assert_only_pre_push_named_hook(&world);

    let again = run_setup(&world, &[]);
    assert!(again.status.success(), "{}", combined(&again));
    let again_text = stdout_of(&again);
    assert!(!again_text.contains("git config: unset"), "{again_text}");
    assert!(
        again_text.contains("git config: hook.surmount-private-data-pre-commit not needed"),
        "{again_text}"
    );
    assert_only_pre_push_named_hook(&world);
}

#[test]
fn setup_keeps_pre_commit_entry_when_hookdir_does_not_chain() {
    let world = default_world("k-keep");
    let out = run_setup(&world, &[]);
    assert!(out.status.success(), "{}", combined(&out));
    assert!(
        !stdout_of(&out).contains("not needed"),
        "{}",
        stdout_of(&out)
    );
    assert_exactly_two_named_hooks(&world);
}

/// Write an executable fixture from a child sh, not from this process.
/// Tests run in parallel threads: if this process held the write fd, a
/// sibling test's fork could inherit it and the exec of the fixture would
/// fail with ETXTBSY (Text file busy). The child sh exits before this
/// returns, so no fd to the fixture is left in any process that forks.
fn write_exec_via_child_sh(path: impl AsRef<std::path::Path>, body: impl AsRef<str>) {
    let path = path.as_ref();
    let status = std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(r#"printf '%s' "$2" > "$1" && chmod 0755 "$1""#)
        .arg("sh")
        .arg(path)
        .arg(body.as_ref())
        .status()
        .unwrap();
    assert!(
        status.success(),
        "writing {} failed: {status}",
        path.display()
    );
}
