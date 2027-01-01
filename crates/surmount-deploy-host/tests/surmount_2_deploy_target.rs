//! `just deploy-dry-run surmount-2` / `just deploy surmount-2`: a bare
//! positional `surmount-2` selects the surmount-2 target. surmount-2 has no
//! vendor checkout, no nixbuilder user and no vendor store, so it builds on
//! surmount-2 itself from a `git archive` of the signed HEAD plus the
//! gitignored `host-local-surmount-2` overlay, keeps GC roots on surmount-2
//! and never evaluates a `path:` flake of the checkout
//! (which would copy `target/` into /nix/store).
//!
//! Plain `just deploy` / `just deploy-dry-run` and `--host HOST` keep the
//! surmount-1 mail-vps pipeline unchanged.

use std::fs;
use std::path::{Path, PathBuf};

use surmount_deploy_host::ToolError;
use surmount_deploy_host::deploy_pipeline::{
    Cmd, CmdOutput, DEFAULT_HOST, DeployMode, DeployTarget, Exec, PipelineConfig,
    deploy_rs_args_for, run_pipeline, split_deploy_args, stage_surmount_2_path_flake_script,
};

const JUSTFILE: &str = include_str!("../../../justfile");
const EXCLUDES: &str = include_str!("../../../nix/path-flake-rsync-excludes.txt");
const FAKE_KEY: &str =
    "ssh-ed25519 AAAATESTONLYNOTALIVEKEYXXXXXXXXXXXXXXXXXXXXXXXXXXX surmount-2-test\n";
const HEAD: &str = "2222222222222222222222222222222222222222";
const ACTIVATABLE: &str =
    "/nix/store/aaaa-activatable-nixos-system-surmount-2-27.05.20261214.f56b719";
const TOPLEVEL: &str = "/nix/store/tttt-nixos-system-surmount-2-27.05.20261214.f56b719";

fn tmp(prefix: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "{prefix}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|a| (*a).to_string()).collect()
}

fn text(cmd: &Cmd) -> String {
    let mut t = format!("{} {}", cmd.program, cmd.args.join(" "));
    if let Some(stdin) = &cmd.stdin {
        t.push('\n');
        t.push_str(stdin);
    }
    t
}

// ---------------------------------------------------------------- args

#[test]
fn positional_surmount_2_selects_the_surmount_2_target() {
    let (target, host, rest) = split_deploy_args(&s(&["surmount-2"])).unwrap();
    assert_eq!(target, DeployTarget::Surmount2);
    assert_eq!(host, "surmount-2");
    assert!(rest.is_empty(), "{rest:?}");

    let (target, host, rest) = split_deploy_args(&s(&["surmount-2", "--debug-logs"])).unwrap();
    assert_eq!(target, DeployTarget::Surmount2);
    assert_eq!(host, "surmount-2");
    assert_eq!(rest, s(&["--debug-logs"]));
}

#[test]
fn default_and_host_flag_keep_the_surmount_1_pipeline() {
    let (target, host, rest) = split_deploy_args(&[]).unwrap();
    assert_eq!(
        (target, host.as_str(), rest.len()),
        (DeployTarget::MailVps, DEFAULT_HOST, 0)
    );

    // `--host surmount-2` stays the SSH-host parameter of the mail pipeline.
    let (target, host, rest) = split_deploy_args(&s(&["--host", "surmount-2", "x"])).unwrap();
    assert_eq!(target, DeployTarget::MailVps);
    assert_eq!(host, "surmount-2");
    assert_eq!(rest, s(&["x"]));

    // Other positionals still pass through to deploy-rs.
    let (target, _, rest) = split_deploy_args(&s(&["--debug-logs"])).unwrap();
    assert_eq!(target, DeployTarget::MailVps);
    assert_eq!(rest, s(&["--debug-logs"]));
}

#[test]
fn positional_surmount_2_with_a_different_host_flag_fails_closed() {
    assert!(split_deploy_args(&s(&["surmount-2", "--host", "surmount-1"])).is_err());
    assert!(split_deploy_args(&s(&["surmount-2", "surmount-2"])).is_err());
}

#[test]
fn just_deploy_recipes_forward_the_positional_host() {
    for name in ["deploy *args:", "deploy-dry-run *args:"] {
        let body: Vec<&str> = JUSTFILE
            .lines()
            .skip_while(|l| *l != name)
            .skip(1)
            .take_while(|l| l.starts_with(' '))
            .map(str::trim)
            .collect();
        assert_eq!(body.len(), 1, "{name}: {body:?}");
        assert!(body[0].ends_with(r#"-- "$@""#), "{name}: {body:?}");
    }
}

// ---------------------------------------------------------------- config

struct Home {
    dir: PathBuf,
    repo: PathBuf,
}

fn home_with_overlay(with_key: bool) -> Home {
    let dir = tmp("s2-deploy-home");
    fs::create_dir_all(dir.join(".ssh")).unwrap();
    fs::write(dir.join(".ssh/id_ed25519"), "").unwrap();
    fs::write(dir.join(".ssh/surmount-builder-1.nix-signing.sec"), "").unwrap();
    let repo = dir.join("repo");
    let hl = repo.join("host-local-surmount-2");
    fs::create_dir_all(&hl).unwrap();
    fs::write(
        hl.join("default.nix"),
        "{ ... }:\n{\n  imports = [ ./hardware-configuration.nix ./network.nix ];\n  users.users.root.openssh.authorizedKeys.keys = [ ];\n}\n",
    )
    .unwrap();
    fs::write(hl.join("hardware-configuration.nix"), "{ ... }: { }\n").unwrap();
    fs::write(hl.join("network.nix"), "{ ... }: { }\n").unwrap();
    if with_key {
        fs::write(hl.join("operator.pub"), FAKE_KEY).unwrap();
    }
    Home { dir, repo }
}

impl Home {
    fn resolve(&self, args: &[&str]) -> Result<PipelineConfig, ToolError> {
        let h = self.dir.display().to_string();
        let env = move |k: &str| (k == "HOME").then(|| h.clone());
        PipelineConfig::resolve(self.repo.clone(), &s(args), &env)
    }
}

#[test]
fn surmount_2_config_uses_repo_host_local_surmount_2_and_ssh_alias() {
    let home = home_with_overlay(true);
    let cfg = home.resolve(&["surmount-2"]).unwrap();
    assert_eq!(cfg.deploy_target, DeployTarget::Surmount2);
    assert_eq!(cfg.target.host, "surmount-2");
    assert_eq!(cfg.target.root(), "root@surmount-2");
    assert_eq!(cfg.host_local_src, home.repo.join("host-local-surmount-2"));
    assert!(cfg.extra.is_empty());

    let mail = home.resolve(&[]).unwrap();
    assert_eq!(mail.deploy_target, DeployTarget::MailVps);
    assert_eq!(
        mail.host_local_src,
        home.dir.join(".local/share/surmount/host-local")
    );
    fs::remove_dir_all(&home.dir).unwrap();
}

// ---------------------------------------------------------------- staging

fn fake_archive_tree(root: &Path) -> PathBuf {
    let src = root.join("src");
    fs::create_dir_all(src.join("nix")).unwrap();
    fs::write(src.join("flake.nix"), "{ }\n").unwrap();
    fs::write(src.join("nix/path-flake-rsync-excludes.txt"), EXCLUDES).unwrap();
    // Build leftovers that must never reach a path: flake.
    fs::create_dir_all(src.join("target/debug")).unwrap();
    fs::write(src.join("target/debug/big"), "x").unwrap();
    fs::create_dir_all(src.join(".git")).unwrap();
    fs::write(src.join("result"), "x").unwrap();
    src
}

fn run_stage(src: &Path, staging: &Path, host_local: &Path) -> (bool, String) {
    run_stage_with_path(src, staging, host_local, None)
}

/// Resolve a helper from the test process PATH, then dest/system bins.
/// The overlay PATH below is only those names, never rsync.
fn resolve_bin(name: &str) -> PathBuf {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Ok(path) = std::env::var("PATH") {
        dirs.extend(path.split(':').map(PathBuf::from));
    }
    dirs.extend([
        PathBuf::from("/run/current-system/sw/bin"),
        PathBuf::from("/usr/bin"),
        PathBuf::from("/bin"),
    ]);
    for dir in dirs {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return candidate;
        }
    }
    panic!("{name} is not on PATH");
}

/// PATH directory of symlinks to tar, mkdir, chmod, rm, cp, grep, find, and
/// mktemp, with no rsync. Dest staging runs before the new generation, and
/// dest /run/current-system/sw/bin has no rsync.
fn path_without_rsync(root: &Path) -> PathBuf {
    let bin = root.join("bin-no-rsync");
    fs::create_dir_all(&bin).unwrap();
    for name in [
        "tar", "mkdir", "chmod", "rm", "cp", "grep", "find", "mktemp",
    ] {
        let dest = bin.join(name);
        if dest.exists() {
            fs::remove_file(&dest).unwrap();
        }
        std::os::unix::fs::symlink(resolve_bin(name), &dest).unwrap();
    }
    assert!(
        !bin.join("rsync").exists(),
        "PATH overlay must not contain rsync"
    );
    bin
}

fn run_stage_with_path(
    src: &Path,
    staging: &Path,
    host_local: &Path,
    path: Option<&Path>,
) -> (bool, String) {
    let script = stage_surmount_2_path_flake_script(
        src,
        staging,
        host_local,
        &src.join("nix/path-flake-rsync-excludes.txt"),
    );
    // Absolute bash: Command looks up a relative program on the child PATH,
    // and the overlay PATH has no bash.
    let mut cmd = std::process::Command::new(resolve_bin("bash"));
    cmd.arg("-c").arg(&script);
    if let Some(path) = path {
        cmd.env("PATH", path);
    }
    let out = cmd.output().unwrap();
    (
        out.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

#[test]
fn surmount_2_staging_places_overlay_and_drops_target_git_and_results() {
    let root = tmp("s2-stage");
    let src = fake_archive_tree(&root);
    let home = home_with_overlay(true);
    let staging = root.join("staging");
    let (ok, err) = run_stage(&src, &staging, &home.repo.join("host-local-surmount-2"));
    assert!(ok, "{err}");
    assert!(staging.join("flake.nix").is_file());
    assert!(staging.join("host-local-surmount-2/default.nix").is_file());
    assert!(
        staging
            .join("host-local-surmount-2/hardware-configuration.nix")
            .is_file()
    );
    assert!(
        !staging.join("host-local").exists(),
        "mail-vps overlay name must not be used"
    );
    for p in ["target", ".git", "result"] {
        assert!(!staging.join(p).exists(), "staged flake still has {p}");
    }
    fs::remove_dir_all(&root).unwrap();
    fs::remove_dir_all(&home.dir).unwrap();
}

#[test]
fn surmount_2_staging_fails_closed_without_an_authorized_key() {
    let root = tmp("s2-stage-nokey");
    let src = fake_archive_tree(&root);
    let home = home_with_overlay(false);
    let staging = root.join("staging");
    let (ok, err) = run_stage(&src, &staging, &home.repo.join("host-local-surmount-2"));
    assert!(!ok, "staging must refuse an overlay without any SSH key");
    assert!(err.contains("lockout risk"), "{err}");
    fs::remove_dir_all(&root).unwrap();
    fs::remove_dir_all(&home.dir).unwrap();
}

#[test]
fn surmount_2_staging_succeeds_when_rsync_is_absent_from_path() {
    let root = tmp("s2-stage-norsync");
    let src = fake_archive_tree(&root);
    let home = home_with_overlay(true);
    let staging = root.join("staging");
    let path = path_without_rsync(&root);
    let (ok, err) = run_stage_with_path(
        &src,
        &staging,
        &home.repo.join("host-local-surmount-2"),
        Some(&path),
    );
    assert!(ok, "{err}");
    assert!(staging.join("flake.nix").is_file(), "{err}");
    assert!(
        staging.join("host-local-surmount-2/default.nix").is_file(),
        "{err}"
    );
    for p in ["target", ".git", "result"] {
        assert!(
            !staging.join(p).exists(),
            "staged flake still has {p}: {err}"
        );
    }
    fs::remove_dir_all(&root).unwrap();
    fs::remove_dir_all(&home.dir).unwrap();
}

// ---------------------------------------------------------------- pipeline

struct Responder {
    seen: Vec<Cmd>,
}

impl Exec for Responder {
    fn run(&mut self, cmd: &Cmd) -> Result<CmdOutput, ToolError> {
        self.seen.push(cmd.clone());
        let t = text(cmd);
        let out = if t.contains("symbolic-ref") {
            "HB-1\n".to_string()
        } else if t.contains("rev-parse HEAD") {
            format!("{HEAD}\n")
        } else if t.contains("readlink -f") && t.contains("surmount-2-toplevel") {
            format!("{TOPLEVEL}\n")
        } else if t.contains("--print-out-paths") && t.contains("deploy.nodes.surmount-2") {
            format!("{ACTIVATABLE}\n")
        } else if t.contains("eval") && t.contains("deploy.nodes.surmount-2") {
            ACTIVATABLE.to_string()
        } else if t.contains("packages.") && t.contains("deploy-rs") {
            "/nix/store/dddd-deploy-rs\n".to_string()
        } else if t.contains("PAIR") {
            "PAIR\tsw/bin/sshd\t/nix/store/s\t/nix/store/s\nDRYEC\t0\n".to_string()
        } else {
            String::new()
        };
        Ok(CmdOutput::ok(&out))
    }
}

fn surmount_2_run(mode: DeployMode) -> Vec<Cmd> {
    let home = home_with_overlay(true);
    let cfg = home.resolve(&["surmount-2"]).unwrap();
    let mut r = Responder { seen: Vec::new() };
    run_pipeline(&mut r, &cfg, mode).unwrap();
    fs::remove_dir_all(&home.dir).unwrap();
    r.seen
}

struct StreamRecorder {
    run_cmds: Vec<Cmd>,
    stream_cmds: Vec<Cmd>,
}

impl Exec for StreamRecorder {
    fn run(&mut self, cmd: &Cmd) -> Result<CmdOutput, ToolError> {
        self.run_cmds.push(cmd.clone());
        let mut inner = Responder { seen: Vec::new() };
        inner.run(cmd)
    }

    fn run_stream_stderr(&mut self, cmd: &Cmd) -> Result<CmdOutput, ToolError> {
        self.stream_cmds.push(cmd.clone());
        let mut inner = Responder { seen: Vec::new() };
        inner.run(cmd)
    }
}

fn is_surmount_2_build(cmd: &Cmd) -> bool {
    let t = text(cmd);
    t.contains("surmount-2-activatable") && t.contains("--print-out-paths")
}

#[test]
fn surmount_2_build_routes_through_run_stream_stderr() {
    let home = home_with_overlay(true);
    let cfg = home.resolve(&["surmount-2"]).unwrap();
    let mut rec = StreamRecorder {
        run_cmds: Vec::new(),
        stream_cmds: Vec::new(),
    };
    run_pipeline(&mut rec, &cfg, DeployMode::DryRun).unwrap();
    fs::remove_dir_all(&home.dir).unwrap();
    let stream_build = rec
        .stream_cmds
        .iter()
        .filter(|c| is_surmount_2_build(c))
        .count();
    let run_build = rec
        .run_cmds
        .iter()
        .filter(|c| is_surmount_2_build(c))
        .count();
    assert_eq!(
        (stream_build, run_build),
        (1, 0),
        "surmount-2 build must use run_stream_stderr not run; stream={} run={}",
        rec.stream_cmds.len(),
        rec.run_cmds.len()
    );
}

fn all(cmds: &[Cmd]) -> Vec<String> {
    cmds.iter().map(text).collect()
}

#[test]
fn surmount_2_pipeline_never_touches_vendor_or_nixbuilder() {
    let cmds = all(&surmount_2_run(DeployMode::DryRun));
    for bad in [
        "nixbuilder",
        "/mnt/hdd/projects/server",
        "deploy.nodes.mail-vps",
        "#mail-vps",
        "bundle",
    ] {
        assert!(
            !cmds.iter().any(|c| c.contains(bad)),
            "surmount-2 pipeline must not use {bad}: {cmds:#?}"
        );
    }
    assert!(
        cmds.iter().any(|c| c.contains("root@surmount-2")),
        "{cmds:#?}"
    );
}

#[test]
fn surmount_2_pipeline_builds_head_archive_on_surmount_2_and_keeps_gc_roots() {
    let cmds = all(&surmount_2_run(DeployMode::DryRun));
    let find = |needle: &str| cmds.iter().position(|c| c.contains(needle));
    let archive = cmds
        .iter()
        .find(|c| c.starts_with("git ") && c.contains("archive"))
        .expect("git archive of HEAD");
    assert!(archive.contains(HEAD), "archive must be of HEAD: {archive}");
    let i_archive = find("archive").unwrap();
    let build = find("--out-link '/nix/var/nix/gcroots/per-user/root/surmount-2-activatable'")
        .expect("surmount-2 build rooted at surmount-2-activatable");
    assert!(i_archive < build);
    assert!(
        cmds[build].contains("root@surmount-2")
            && cmds[build].contains("#deploy.nodes.surmount-2.profiles.system.path"),
        "{}",
        cmds[build]
    );
    assert!(
        cmds[build].contains("host-local-surmount-2"),
        "remote staging must install host-local-surmount-2: {}",
        cmds[build]
    );
    assert!(
        find("surmount-2-toplevel").is_some(),
        "toplevel GC root on surmount-2"
    );
    // surmount-2 keeps its own closure: nothing is copied back to horizon
    // and horizon pins no surmount-2 GC roots (Hunter, 2026-12-20).
    for c in &cmds {
        assert!(
            !c.contains("copy --from") && !c.contains("--from ssh-ng://"),
            "surmount-2 closure must not be copied back to horizon: {c}"
        );
        assert!(
            !c.contains("ser-gcroots"),
            "horizon must not pin surmount-2 GC roots: {c}"
        );
        assert!(
            !c.contains("store sign"),
            "no signing is needed when nothing is copied back to horizon: {c}"
        );
    }
    let tl = find("/nix/var/nix/gcroots/per-user/root/surmount-2-toplevel")
        .expect("toplevel GC root on surmount-2");
    assert!(build < tl, "toplevel root follows the build");
    assert!(
        find("PAIR").is_some(),
        "preflight dry-activate on surmount-2"
    );
}

#[test]
fn surmount_2_pipeline_never_evaluates_a_path_flake_of_the_checkout() {
    let cmds = all(&surmount_2_run(DeployMode::DryRun));
    let repo = env!("CARGO_MANIFEST_DIR");
    for c in &cmds {
        if c.contains("path:") {
            assert!(
                !c.contains("path:.") && !c.contains("/surmount-server#") && !c.contains(repo),
                "path: flake of the checkout would copy target/: {c}"
            );
        }
    }
}

#[test]
fn surmount_2_deploy_rs_uses_the_surmount_2_node() {
    let cmds = surmount_2_run(DeployMode::DryRun);
    let run = cmds
        .iter()
        .find(|c| c.program.ends_with("/bin/deploy"))
        .expect("deploy-rs run");
    assert!(
        run.args
            .iter()
            .any(|a| a.starts_with("path:") && a.ends_with("#surmount-2")),
        "{:?}",
        run.args
    );
    assert!(run.args.iter().any(|a| a == "--dry-activate"));
    assert!(run.args.iter().any(|a| a == "--remote-build"));
    let t =
        surmount_deploy_host::deploy_pipeline::Target::new("surmount-2", Path::new("/k")).unwrap();
    let args = deploy_rs_args_for(
        DeployTarget::Surmount2,
        DeployMode::Deploy,
        &t,
        Path::new("/st"),
        &[],
    );
    assert!(args.iter().any(|a| a == "path:/st#surmount-2"), "{args:?}");
    assert!(!args.iter().any(|a| a == "--dry-activate"));
}

fn normalized(cmds: &[Cmd]) -> Vec<String> {
    let tmp = std::env::temp_dir().display().to_string();
    all(cmds)
        .iter()
        .map(|c| {
            c.split_whitespace()
                .map(|w| if w.contains(&tmp) { "<tmp>" } else { w })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

#[test]
fn surmount_2_deploy_and_dry_run_differ_only_in_dry_activate() {
    let deploy = normalized(&surmount_2_run(DeployMode::Deploy));
    let dry = normalized(&surmount_2_run(DeployMode::DryRun));
    assert_eq!(deploy.len(), dry.len());
    let diffs: Vec<_> = deploy.iter().zip(&dry).filter(|(a, b)| a != b).collect();
    assert_eq!(diffs.len(), 1, "{diffs:?}");
    assert_eq!(diffs[0].1.replace(" --dry-activate", ""), *diffs[0].0);
}

#[test]
fn surmount_2_dirty_tree_fails_before_any_remote_step() {
    let home = home_with_overlay(true);
    let cfg = home.resolve(&["surmount-2"]).unwrap();
    struct Dirty(Vec<Cmd>);
    impl Exec for Dirty {
        fn run(&mut self, cmd: &Cmd) -> Result<CmdOutput, ToolError> {
            self.0.push(cmd.clone());
            Ok(CmdOutput::ok(" M justfile\n"))
        }
    }
    let mut d = Dirty(Vec::new());
    let err = run_pipeline(&mut d, &cfg, DeployMode::DryRun).unwrap_err();
    fs::remove_dir_all(&home.dir).unwrap();
    assert!(
        err.to_string().contains("uncommitted tracked changes"),
        "{err}"
    );
    assert_eq!(d.0.len(), 1);
}

// ------------------------------------------------------- signature gate

/// Like `Responder`, but `git verify-commit HEAD` exits with `verify_code`.
struct VerifyResponder {
    seen: Vec<Cmd>,
    verify_code: i32,
}

impl Exec for VerifyResponder {
    fn run(&mut self, cmd: &Cmd) -> Result<CmdOutput, ToolError> {
        let t = text(cmd);
        if cmd.program == "git" && cmd.args.iter().any(|a| a == "verify-commit") {
            self.seen.push(cmd.clone());
            return Ok(CmdOutput {
                code: self.verify_code,
                stdout: String::new(),
                stderr: if self.verify_code == 0 {
                    String::new()
                } else {
                    "error: no signature found\n".to_string()
                },
            });
        }
        let mut inner = Responder { seen: Vec::new() };
        let out = inner.run(cmd)?;
        self.seen.extend(inner.seen);
        let _ = t;
        Ok(out)
    }
}

fn surmount_2_verify_run(verify_code: i32) -> (Result<(), ToolError>, Vec<Cmd>) {
    let home = home_with_overlay(true);
    let cfg = home.resolve(&["surmount-2"]).unwrap();
    let mut r = VerifyResponder {
        seen: Vec::new(),
        verify_code,
    };
    let res = run_pipeline(&mut r, &cfg, DeployMode::DryRun);
    fs::remove_dir_all(&home.dir).unwrap();
    (res, r.seen)
}

#[test]
fn surmount_2_verifies_head_signature_before_staging_or_ssh() {
    let (res, cmds) = surmount_2_verify_run(0);
    res.unwrap();
    let texts = all(&cmds);
    let verify = cmds
        .iter()
        .position(|c| c.program == "git" && c.args == ["verify-commit", "HEAD"])
        .expect("git verify-commit HEAD");
    let clean = texts
        .iter()
        .position(|c| c.contains("status --porcelain"))
        .expect("clean-tree check");
    assert!(
        clean < verify,
        "signature check follows the clean-tree check"
    );
    for later in ["archive", "bash -s", "scp ", "ssh "] {
        if let Some(i) = texts
            .iter()
            .position(|c| c.starts_with(later) || (later != "archive" && c.starts_with(later)))
        {
            assert!(
                verify < i,
                "{later} ran before git verify-commit HEAD: {texts:#?}"
            );
        }
    }
    assert!(texts.iter().any(|c| c.starts_with("scp ")), "{texts:#?}");
}

#[test]
fn surmount_2_unsigned_head_stops_before_staging_or_ssh() {
    let (res, cmds) = surmount_2_verify_run(1);
    let err = res.expect_err("unsigned HEAD must stop the surmount-2 pipeline");
    assert!(err.to_string().contains("git verify-commit HEAD"), "{err}");
    let texts = all(&cmds);
    for c in &texts {
        assert!(
            !c.starts_with("scp ")
                && !c.starts_with("ssh ")
                && !c.contains("archive")
                && !c.starts_with("bash "),
            "step ran after failed signature check: {c}"
        );
    }
    assert!(
        cmds.last()
            .is_some_and(|c| c.program == "git" && c.args.iter().any(|a| a == "verify-commit")),
        "verify-commit must be the last command: {texts:#?}"
    );
}

#[test]
fn surmount_2_remote_build_allows_x86_64_v3_on_stock_nix() {
    // The stock NixOS 26.05 installer on surmount-2 runs Nix 2.34, whose
    // daemon advertises only {benchmark, big-parallel, kvm, nixos-test} and
    // has no extra-system-features. The v3 stdenv requires
    // gccarch-x86-64-v3, so the remote build must pass system-features
    // including it (dry run 2026-12-20: "missing system features").
    let cmds = all(&surmount_2_run(DeployMode::DryRun));
    let build = cmds
        .iter()
        .find(|c| {
            c.contains("--out-link '/nix/var/nix/gcroots/per-user/root/surmount-2-activatable'")
        })
        .expect("surmount-2 build");
    assert!(
        build.contains("--option system-features ") && build.contains("gccarch-x86-64-v3"),
        "remote build must allow gccarch-x86-64-v3: {build}"
    );
    assert!(
        build.contains("gccarch-x86-64-v4"),
        "remote build must allow gccarch-x86-64-v4: {build}"
    );
    assert!(
        !build.contains("extra-system-features"),
        "Nix 2.34 on surmount-2 has no extra-system-features: {build}"
    );
}

// ---------------------------------------------------------------- bootloader preflight
//
// Live deploy 2026-12-20: Lanzaboote failed with "Failed to read systemd-boot
// version from <systemd>/lib/systemd/boot/efi/systemd-bootx64.efi: No such file".
// dry-activate never runs the bootloader installer, so the dry run missed it.
// The pipeline now checks, on surmount-2, that every systemd EFI binary the
// built bootloader installer reads exists and is non-empty, before deploy-rs.

use std::process::Command;
use surmount_deploy_host::deploy_pipeline::bootloader_preflight_script;

/// Fake toplevel: switch-to-configuration wrapper naming INSTALL_BOOTLOADER,
/// an lzbt installer naming --systemd, and optionally the EFI binary.
fn fake_toplevel(root: &Path, efi: Option<&[u8]>, lanzaboote: bool) -> PathBuf {
    let tl = root.join("nixos-system-surmount-2-test");
    let sd = root.join("systemd-262.2");
    let lzbt = root.join("lzbt/bin");
    fs::create_dir_all(tl.join("bin")).unwrap();
    fs::create_dir_all(sd.join("lib/systemd/boot/efi")).unwrap();
    fs::create_dir_all(&lzbt).unwrap();
    let installer = if lanzaboote {
        lzbt.join("lzbt")
    } else {
        root.join("install-grub.sh")
    };
    fs::write(
        tl.join("bin/switch-to-configuration"),
        format!(
            "#! /bin/bash -e\nexport INSTALL_BOOTLOADER='{}'\nexport SYSTEMD='{}'\n",
            installer.display(),
            sd.display()
        ),
    )
    .unwrap();
    let body = if lanzaboote {
        format!(
            "#!/bin/bash\n/x/bin/lzbt install --systemd {} --configuration-limit 0 /boot\n",
            sd.display()
        )
    } else {
        "#!/bin/sh\nexec grub-install /dev/sda\n".to_string()
    };
    fs::write(&installer, body).unwrap();
    if let Some(bytes) = efi {
        fs::write(sd.join("lib/systemd/boot/efi/systemd-bootx64.efi"), bytes).unwrap();
    }
    tl
}

fn run_bootloader_preflight(toplevel: &Path) -> (bool, String) {
    let script = bootloader_preflight_script(&toplevel.to_string_lossy());
    let out = Command::new("bash")
        .arg("-c")
        .arg(format!("set -euo pipefail\n{script}"))
        .output()
        .unwrap();
    (
        out.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

#[test]
fn bootloader_preflight_fails_when_systemd_boot_efi_is_missing() {
    let root = tmp("s2-bl-missing");
    let tl = fake_toplevel(&root, None, true);
    let (ok, msg) = run_bootloader_preflight(&tl);
    assert!(!ok, "missing systemd-bootx64.efi must fail: {msg}");
    assert!(msg.contains("systemd-bootx64.efi"), "{msg}");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn bootloader_preflight_fails_when_systemd_boot_efi_is_empty() {
    let root = tmp("s2-bl-empty");
    let tl = fake_toplevel(&root, Some(b""), true);
    let (ok, msg) = run_bootloader_preflight(&tl);
    assert!(!ok, "empty systemd-bootx64.efi must fail: {msg}");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn bootloader_preflight_passes_when_systemd_boot_efi_exists() {
    let root = tmp("s2-bl-ok");
    let tl = fake_toplevel(&root, Some(b"MZ fake efi"), true);
    let (ok, msg) = run_bootloader_preflight(&tl);
    assert!(ok, "present systemd-bootx64.efi must pass: {msg}");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn bootloader_preflight_fails_closed_when_installer_is_unreadable() {
    let root = tmp("s2-bl-noinstaller");
    let tl = fake_toplevel(&root, Some(b"MZ"), true);
    fs::remove_file(root.join("lzbt/bin/lzbt")).unwrap();
    let (ok, msg) = run_bootloader_preflight(&tl);
    assert!(
        !ok,
        "unreadable bootloader installer must fail closed: {msg}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn bootloader_preflight_skips_non_systemd_boot_installers() {
    let root = tmp("s2-bl-grub");
    let tl = fake_toplevel(&root, None, false);
    let (ok, msg) = run_bootloader_preflight(&tl);
    assert!(
        ok,
        "installer without --systemd has nothing to check: {msg}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn bootloader_preflight_fails_when_lanzaboote_sbctl_key_is_missing_and_passes_when_present() {
    let root = tmp("s2-bl-sbctl");
    let tl = fake_toplevel(&root, Some(b"MZ fake efi"), true);
    let sd = root.join("systemd-262.2");
    let pub_key = root.join("sbctl/keys/db/db.pem");
    let priv_key = root.join("sbctl/keys/db/db.key");
    fs::write(
        root.join("lzbt/bin/lzbt"),
        format!(
            "#!/bin/bash\n/x/bin/lzbt install --systemd {} --public-key '{}' --private-key '{}' --configuration-limit 0 /boot\n",
            sd.display(),
            pub_key.display(),
            priv_key.display()
        ),
    )
    .unwrap();
    let (ok_missing, msg_missing) = run_bootloader_preflight(&tl);
    assert!(
        !ok_missing,
        "missing Secure Boot db.pem/db.key must fail closed: {msg_missing}"
    );
    assert!(
        msg_missing.contains("Secure Boot key") && msg_missing.contains("sbctl"),
        "fail must name Secure Boot key and sbctl remediation: {msg_missing}"
    );
    fs::create_dir_all(pub_key.parent().unwrap()).unwrap();
    fs::write(&pub_key, b"CERT\n").unwrap();
    fs::write(&priv_key, b"KEY\n").unwrap();
    let (ok_present, msg_present) = run_bootloader_preflight(&tl);
    assert!(
        ok_present,
        "present Secure Boot keys and EFI binary must pass: {msg_present}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn surmount_2_pipeline_checks_bootloader_efi_before_deploy_rs_in_both_modes() {
    for mode in [DeployMode::DryRun, DeployMode::Deploy] {
        let cmds = surmount_2_run(mode);
        let texts = all(&cmds);
        let check = texts
            .iter()
            .position(|c| c.contains("bootloader-preflight"))
            .unwrap_or_else(|| panic!("{mode:?}: no bootloader preflight: {texts:#?}"));
        assert!(texts[check].contains("root@surmount-2"), "{}", texts[check]);
        assert!(
            texts[check].contains(REMOTE_TOPLEVEL_ROOT_FOR_TEST),
            "check must read the rooted toplevel: {}",
            texts[check]
        );
        let tl = texts
            .iter()
            .position(|c| c.contains("surmount-2-toplevel"))
            .unwrap();
        let deploy_rs = cmds
            .iter()
            .position(|c| c.program.ends_with("/bin/deploy"))
            .unwrap();
        assert!(tl < check && check < deploy_rs, "{mode:?}: {texts:#?}");
    }
}

const REMOTE_TOPLEVEL_ROOT_FOR_TEST: &str =
    "/nix/var/nix/gcroots/per-user/root/surmount-2-toplevel";

// ---------------------------------------------------------------- unit preflight
//
// Live deploy 2026-12-20 (394b1e2): activation failed with
// "systemd-boot-random-seed.service: Service has no ExecStart=, ExecStop=, or
// SuccessAction=. Refusing." because the overlay systemd omits that unit.
// dry-activate never starts units, so the dry run missed it.

use surmount_deploy_host::deploy_pipeline::unit_preflight_script;

/// Candidate toplevel fixture: etc/systemd/system with the given units.
fn fake_units(root: &Path, units: &[(&str, &str)], wants: &[&str]) -> PathBuf {
    let tl = root.join("nixos-system-surmount-2-units");
    let sys = tl.join("etc/systemd/system");
    fs::create_dir_all(sys.join("sysinit.target.wants")).unwrap();
    for (name, body) in units {
        if let Some((dir, _)) = name.split_once('/') {
            fs::create_dir_all(sys.join(dir)).unwrap();
        }
        fs::write(sys.join(name), body).unwrap();
    }
    for w in wants {
        std::os::unix::fs::symlink(format!("../{w}"), sys.join("sysinit.target.wants").join(w))
            .unwrap();
    }
    tl
}

fn run_unit_preflight(toplevel: &Path) -> (bool, String) {
    let script = unit_preflight_script(&toplevel.to_string_lossy());
    let out = Command::new("bash")
        .arg("-c")
        .arg(format!("set -euo pipefail\n{script}"))
        .output()
        .unwrap();
    (
        out.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

const GOOD_SERVICE: &str = "[Service]\nType=oneshot\nExecStart=/bin/true\n";
const EMPTY_SERVICE: &str = "[Unit]\n\n[Service]\nEnvironment=\"PATH=/bin\"\n";

#[test]
fn unit_preflight_fails_on_wanted_service_without_exec() {
    let root = tmp("s2-unit-bad");
    let tl = fake_units(
        &root,
        &[
            ("ok.service", GOOD_SERVICE),
            ("systemd-boot-random-seed.service", EMPTY_SERVICE),
        ],
        &["ok.service", "systemd-boot-random-seed.service"],
    );
    let (ok, msg) = run_unit_preflight(&tl);
    assert!(!ok, "service without ExecStart must fail: {msg}");
    assert!(msg.contains("systemd-boot-random-seed.service"), "{msg}");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn unit_preflight_passes_when_every_service_has_exec() {
    let root = tmp("s2-unit-ok");
    let tl = fake_units(
        &root,
        &[
            ("ok.service", GOOD_SERVICE),
            ("stop-only.service", "[Service]\nExecStop=/bin/true\n"),
        ],
        &["ok.service"],
    );
    let (ok, msg) = run_unit_preflight(&tl);
    assert!(ok, "{msg}");
    assert!(
        msg.contains("unit-preflight:"),
        "success line must be printed: {msg}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn unit_preflight_accepts_exec_from_drop_in() {
    let root = tmp("s2-unit-dropin");
    let tl = fake_units(
        &root,
        &[
            ("fixed.service", EMPTY_SERVICE),
            (
                "fixed.service.d/fix.conf",
                "[Service]\nExecStart=/bin/true\n",
            ),
        ],
        &["fixed.service"],
    );
    let (ok, msg) = run_unit_preflight(&tl);
    assert!(ok, "drop-in ExecStart must count: {msg}");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn unit_preflight_ignores_masked_and_template_units() {
    let root = tmp("s2-unit-masked");
    let tl = fake_units(
        &root,
        &[
            ("ok.service", GOOD_SERVICE),
            ("tmpl@.service", "[Service]\n"),
        ],
        &["ok.service"],
    );
    std::os::unix::fs::symlink("/dev/null", tl.join("etc/systemd/system/masked.service")).unwrap();
    let (ok, msg) = run_unit_preflight(&tl);
    assert!(ok, "masked and template units are not checked: {msg}");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn unit_preflight_fails_on_broken_unit_symlink() {
    let root = tmp("s2-unit-dangling");
    let tl = fake_units(&root, &[("ok.service", GOOD_SERVICE)], &["ok.service"]);
    std::os::unix::fs::symlink(
        "/nonexistent/dangling.service",
        tl.join("etc/systemd/system/dangling.service"),
    )
    .unwrap();
    let (ok, msg) = run_unit_preflight(&tl);
    assert!(!ok, "broken unit symlink must fail: {msg}");
    assert!(msg.contains("dangling.service"), "{msg}");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn unit_preflight_fails_closed_without_system_units() {
    let root = tmp("s2-unit-none");
    fs::create_dir_all(&root).unwrap();
    let (ok, msg) = run_unit_preflight(&root.join("missing-toplevel"));
    assert!(!ok, "missing toplevel must fail closed: {msg}");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn surmount_2_pipeline_runs_unit_preflight_before_deploy_rs_in_both_modes() {
    for mode in [DeployMode::DryRun, DeployMode::Deploy] {
        let cmds = surmount_2_run(mode);
        let texts = all(&cmds);
        let check = texts
            .iter()
            .position(|c| c.contains("unit-preflight:"))
            .unwrap_or_else(|| panic!("{mode:?}: no unit preflight: {texts:#?}"));
        assert!(texts[check].contains("root@surmount-2"), "{}", texts[check]);
        let boot = texts
            .iter()
            .position(|c| c.contains("bootloader-preflight"))
            .unwrap();
        let deploy_rs = cmds
            .iter()
            .position(|c| c.program.ends_with("/bin/deploy"))
            .unwrap();
        assert!(boot < check && check < deploy_rs, "{mode:?}: {texts:#?}");
    }
}

#[test]
fn surmount_2_pipeline_runs_bus_relay_and_activation_preflights_in_both_modes() {
    for mode in [DeployMode::DryRun, DeployMode::Deploy] {
        let cmds = surmount_2_run(mode);
        let texts = all(&cmds);
        let bus = texts
            .iter()
            .position(|c| c.contains("bus-relay-key-preflight:"))
            .unwrap_or_else(|| panic!("{mode:?}: no bus-relay-key-preflight: {texts:#?}"));
        let act = texts
            .iter()
            .position(|c| c.contains("activation-secrets-preflight:"))
            .unwrap_or_else(|| panic!("{mode:?}: no activation-secrets-preflight: {texts:#?}"));
        assert!(texts[bus].contains("root@surmount-2"), "{}", texts[bus]);
        assert!(texts[act].contains("root@surmount-2"), "{}", texts[act]);
        assert!(
            texts[bus].contains("surmount-bus-relay.ed25519")
                && texts[bus].contains("surmount-bus-relay.webhook.sec"),
            "bus-relay preflight must check both HMAC and Ed25519 keys: {}",
            texts[bus]
        );
        let unit = texts
            .iter()
            .position(|c| c.contains("unit-preflight:"))
            .unwrap();
        let deploy_rs = cmds
            .iter()
            .position(|c| c.program.ends_with("/bin/deploy"))
            .unwrap();
        assert!(
            unit < bus && bus < act && act < deploy_rs,
            "{mode:?}: preflights must run before deploy-rs: {texts:#?}"
        );
    }
}
