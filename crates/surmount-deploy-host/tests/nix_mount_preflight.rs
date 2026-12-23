//! SER-31: `nix_mount_preflight` and deploy-rs rollback logging.
//!
//! These tests live in `tests/` (integration). Dest cargo:
//! `cargo test -p surmount-deploy-host nix_mount_preflight -- --test-threads=1`

use std::fs;
use std::path::{Path, PathBuf};

use surmount_deploy_host::ToolError;
use surmount_deploy_host::deploy_pipeline::{
    Cmd, CmdOutput, DeployMode, Exec, PipelineConfig, deploy_rs_args_for, run_pipeline,
};
use surmount_deploy_host::nix_mount_preflight::{
    NIX_HDD_BACKING, NixMountPreflightLayout, NixMountPreflightOutcome,
    evaluate_nix_mount_preflight,
};

const FAKE_KEY: &str =
    "ssh-ed25519 AAAATESTONLYNOTALIVEKEYXXXXXXXXXXXXXXXXXXXXXXXXXXX surmount-2-test\n";
const HEAD: &str = "2222222222222222222222222222222222222222";
const ACTIVATABLE: &str =
    "/nix/store/aaaa0000000000000000000000000001-activatable-nixos-system-surmount-2";
const TOPLEVEL: &str = "/nix/store/tttt0000000000000000000000000001-nixos-system-surmount-2";
const CURRENT: &str = "/nix/store/cccc0000000000000000000000000001-nixos-system-surmount-2";
const NIX_BIN: &str = "/nix/store/nnnn0000000000000000000000000001-nix-2.36.0/bin/nix";
const NIX_ENV: &str = "/nix/store/nnnn0000000000000000000000000001-nix-2.36.0/bin/nix-env";
const PREV: &str = "/nix/store/pppp0000000000000000000000000001-nixos-system-surmount-2";
const PIPELINE_ACTIVATABLE: &str =
    "/nix/store/aaaa-activatable-nixos-system-surmount-2-27.05.20261214.f56b719";
const PIPELINE_TOPLEVEL: &str = "/nix/store/tttt-nixos-system-surmount-2-27.05.20261214.f56b719";

const NIX_MOUNT_UNIT: &str = "[Unit]\nDescription=Mount /nix\n\n[Mount]\nWhat=/mnt/hdd/nix\nWhere=/nix\nType=none\nOptions=bind\n";
const FSTAB: &str = "/mnt/hdd/nix /nix none bind,x-systemd.requires-mounts-for=/mnt/hdd 0 0\n";
const FILESYSTEMS_NIX: &str = "{\n  fileSystems.\"/nix\" = {\n    device = \"/mnt/hdd/nix\";\n    fsType = \"none\";\n    options = [ \"bind\" ];\n  };\n}\n";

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

fn store_rest(nix_store_path: &str) -> &str {
    nix_store_path
        .strip_prefix("/nix/store/")
        .expect("fixture path is under /nix/store")
}

fn touch(path: &Path) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, b"x").unwrap();
}

fn write_unit_and_fstab(toplevel: &Path) {
    let unit = toplevel.join("etc/systemd/system/nix.mount");
    fs::create_dir_all(unit.parent().unwrap()).unwrap();
    fs::write(&unit, NIX_MOUNT_UNIT).unwrap();
    fs::write(toplevel.join("etc/fstab"), FSTAB).unwrap();
    fs::write(toplevel.join("hardware-configuration.nix"), FILESYSTEMS_NIX).unwrap();
}

fn populate_backing(backing: &Path, include_activatable: bool, include_rollback_nix: bool) {
    if include_activatable {
        fs::create_dir_all(backing.join("store").join(store_rest(ACTIVATABLE))).unwrap();
    }
    fs::create_dir_all(backing.join("store").join(store_rest(TOPLEVEL))).unwrap();
    fs::create_dir_all(backing.join("store").join(store_rest(CURRENT))).unwrap();
    let db = backing.join("var/nix/db/db.sqlite");
    fs::create_dir_all(db.parent().unwrap()).unwrap();
    fs::write(&db, b"sqlite-header").unwrap();
    if include_rollback_nix {
        touch(&backing.join("store").join(store_rest(NIX_BIN)));
        touch(&backing.join("store").join(store_rest(NIX_ENV)));
    }
    touch(
        &backing
            .join("store")
            .join(store_rest(PREV))
            .join("bin/switch-to-configuration"),
    );
}

fn layout(
    root: &Path,
    live_nix_source: &str,
    include_activatable: bool,
    include_rollback_nix: bool,
) -> NixMountPreflightLayout {
    let toplevel = root.join("toplevel");
    let backing = root.join("backing");
    write_unit_and_fstab(&toplevel);
    populate_backing(&backing, include_activatable, include_rollback_nix);
    NixMountPreflightLayout {
        toplevel,
        live_nix_source: live_nix_source.to_string(),
        backing,
        activatable: ACTIVATABLE.to_string(),
        toplevel_store: TOPLEVEL.to_string(),
        current_system: CURRENT.to_string(),
        rollback_nix: NIX_BIN.to_string(),
        rollback_nix_env: NIX_ENV.to_string(),
        previous_profile_store: PREV.to_string(),
        filesystems_nix: FILESYSTEMS_NIX.to_string(),
    }
}

#[test]
fn nix_mount_preflight_fails_when_target_closure_missing_in_backing() {
    let root = tmp("nmp-missing-closure");
    let layout = layout(&root, "/dev/nvme0n1p2", false, true);
    let missing = layout.backing.join("store").join(store_rest(ACTIVATABLE));
    assert!(
        !missing.exists(),
        "fixture must omit the activatable under backing"
    );
    let err = evaluate_nix_mount_preflight(&layout).expect_err(
        "live /nix is not the HDD backing and the activatable is missing; preflight must fail closed, not proceed to deploy-rs",
    );
    let msg = err.to_string();
    assert!(
        msg.contains(&missing.display().to_string()) || msg.contains(ACTIVATABLE),
        "fail must name the missing store path: {msg}"
    );
    assert!(
        msg.contains("nix-mount-preflight"),
        "fail must name nix-mount-preflight: {msg}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn nix_mount_preflight_fails_when_rollback_nix_missing_in_backing() {
    let root = tmp("nmp-missing-rollback-nix");
    let layout = layout(&root, "/dev/nvme0n1p2", true, false);
    let missing_nix = layout.backing.join("store").join(store_rest(NIX_BIN));
    assert!(
        !missing_nix.exists(),
        "fixture must omit rollback nix under backing"
    );
    let err = evaluate_nix_mount_preflight(&layout).expect_err(
        "target closures present but rollback nix missing; preflight must fail closed so live activation cannot hit ENOENT on rollback",
    );
    let msg = err.to_string();
    assert!(
        msg.contains(&missing_nix.display().to_string())
            || msg.contains("nix") && msg.contains("missing"),
        "fail must name the missing rollback nix: {msg}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn nix_mount_preflight_skips_when_live_nix_already_on_backing() {
    let root = tmp("nmp-already-on-backing");
    let layout = layout(&root, NIX_HDD_BACKING, false, false);
    let out = evaluate_nix_mount_preflight(&layout)
        .expect("live /nix SOURCE already /mnt/hdd/nix must skip fail-closed");
    match out {
        NixMountPreflightOutcome::Skip { message } => {
            assert!(
                message.contains("skip") && message.contains(NIX_HDD_BACKING),
                "skip/pass line must name the backing: {message}"
            );
            assert!(
                message.contains("nix-mount-preflight"),
                "skip line must be the preflight line: {message}"
            );
        }
        other => panic!("expected Skip when live /nix is already the backing, got {other:?}"),
    }
    fs::remove_dir_all(&root).unwrap();
}

struct Home {
    dir: PathBuf,
    repo: PathBuf,
}

fn home_with_overlay() -> Home {
    let dir = tmp("nmp-deploy-home");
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
    fs::write(hl.join("operator.pub"), FAKE_KEY).unwrap();
    Home { dir, repo }
}

impl Home {
    fn resolve(&self) -> PipelineConfig {
        let h = self.dir.display().to_string();
        let env = move |k: &str| (k == "HOME").then(|| h.clone());
        PipelineConfig::resolve(self.repo.clone(), &s(&["surmount-2"]), &env).unwrap()
    }
}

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
            format!("{PIPELINE_TOPLEVEL}\n")
        } else if t.contains("--print-out-paths") && t.contains("deploy.nodes.surmount-2") {
            format!("{PIPELINE_ACTIVATABLE}\n")
        } else if t.contains("eval") && t.contains("deploy.nodes.surmount-2") {
            PIPELINE_ACTIVATABLE.to_string()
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
    let home = home_with_overlay();
    let cfg = home.resolve();
    let mut r = Responder { seen: Vec::new() };
    run_pipeline(&mut r, &cfg, mode).unwrap();
    fs::remove_dir_all(&home.dir).unwrap();
    r.seen
}

fn all(cmds: &[Cmd]) -> Vec<String> {
    cmds.iter().map(text).collect()
}

#[test]
fn nix_mount_preflight_runs_in_both_dry_run_and_deploy() {
    for mode in [DeployMode::DryRun, DeployMode::Deploy] {
        let cmds = surmount_2_run(mode);
        let texts = all(&cmds);
        let check = texts
            .iter()
            .position(|c| c.contains("nix-mount-preflight"))
            .unwrap_or_else(|| {
                panic!(
                    "{mode:?}: dry-run and deploy must both invoke nix_mount_preflight: {texts:#?}"
                )
            });
        assert!(
            texts[check].contains("root@surmount-2"),
            "preflight runs on surmount-2: {}",
            texts[check]
        );
        let boot = texts
            .iter()
            .position(|c| c.contains("bootloader-preflight"))
            .expect("bootloader_preflight must stay; this preflight does not steal it");
        let deploy_rs = cmds
            .iter()
            .position(|c| c.program.ends_with("/bin/deploy"))
            .expect("deploy-rs");
        assert!(
            boot < check && check < deploy_rs,
            "{mode:?}: nix_mount_preflight sits with bootloader_preflight, before deploy-rs: {texts:#?}"
        );
        let deploy_cmd = &cmds[deploy_rs];
        assert!(
            !deploy_cmd.args.iter().any(|a| a == "--no-auto-rollback"),
            "must keep auto-rollback flags; do not add --no-auto-rollback: {:?}",
            deploy_cmd.args
        );
    }
}

struct DeployRsFail {
    seen: Vec<Cmd>,
}

impl Exec for DeployRsFail {
    fn run(&mut self, cmd: &Cmd) -> Result<CmdOutput, ToolError> {
        self.seen.push(cmd.clone());
        let t = text(cmd);
        if cmd.program.ends_with("/bin/deploy") {
            return Ok(CmdOutput {
                code: 1,
                stdout: String::new(),
                stderr: "activation failed after nix.mount\n".into(),
            });
        }
        if t.contains("nix-mount-rollback") {
            return Ok(CmdOutput::ok(
                "nix-mount-rollback\n\
                 ROLLBACK_COMMAND=/nix/var/nix/profiles/system-1-link/bin/switch-to-configuration switch\n\
                 ROLLBACK_EXIT=1\n\
                 BACKING_NIX_EXISTS=0 /mnt/hdd/nix/store/nnnn0000000000000000000000000001-nix-2.36.0/bin/nix\n\
                 BACKING_PROFILE_EXISTS=1 /mnt/hdd/nix/store/pppp0000000000000000000000000001-nixos-system-surmount-2\n\
                 BACKING_ACTIVATE_EXISTS=0 /mnt/hdd/nix/store/pppp0000000000000000000000000001-nixos-system-surmount-2/bin/deploy-rs-activate\n\
                 LIVE_NIX_SOURCE=/mnt/hdd/nix\n\
                 BOOTABLE_NIX=0\n",
            ));
        }
        let mut inner = Responder { seen: Vec::new() };
        let out = inner.run(cmd)?;
        Ok(out)
    }
}

#[test]
fn deploy_rs_failure_logs_rollback_state_and_does_not_leave_silent_broken_bind() {
    let home = home_with_overlay();
    let cfg = home.resolve();
    let mut r = DeployRsFail { seen: Vec::new() };
    let err = run_pipeline(&mut r, &cfg, DeployMode::Deploy)
        .expect_err("scripted deploy-rs failure must fail closed");
    fs::remove_dir_all(&home.dir).unwrap();
    let msg = err.to_string();
    assert!(
        msg.contains("deploy-rs exited 1") || msg.contains("deploy-rs exited"),
        "must still name the deploy-rs exit: {msg}"
    );
    assert!(
        msg.contains("rollback command") || msg.contains("ROLLBACK_COMMAND"),
        "must log the rollback command, not only deploy-rs exit: {msg}"
    );
    assert!(
        msg.contains("rollback exit")
            || msg.contains("ROLLBACK_EXIT")
            || msg.contains("rollback exit:"),
        "must log the rollback exit: {msg}"
    );
    assert!(
        msg.contains("nix")
            && (msg.contains("missing") || msg.contains("EXISTS=0") || msg.contains("exist")),
        "must log whether rollback nix exists under backing: {msg}"
    );
    assert!(
        msg.contains("bootable") || msg.contains("did not restore"),
        "must fail closed when rollback did not restore a bootable /nix: {msg}"
    );
    let texts = all(&r.seen);
    let deploy_rs = r
        .seen
        .iter()
        .find(|c| c.program.ends_with("/bin/deploy"))
        .expect("deploy-rs ran");
    assert!(
        !deploy_rs.args.iter().any(|a| a == "--no-auto-rollback"),
        "must not add --no-auto-rollback: {:?}",
        deploy_rs.args
    );
    let t =
        surmount_deploy_host::deploy_pipeline::Target::new("surmount-2", Path::new("/k")).unwrap();
    let args = deploy_rs_args_for(
        surmount_deploy_host::deploy_pipeline::DeployTarget::Surmount2,
        DeployMode::Deploy,
        &t,
        Path::new("/st"),
        &[],
    );
    assert!(
        !args.iter().any(|a| a == "--no-auto-rollback"),
        "deploy_rs_args_for must keep auto-rollback: {args:?}"
    );
    assert!(
        texts.iter().any(|c| c.contains("nix-mount-rollback")),
        "pipeline must inspect rollback state after deploy-rs failure: {texts:#?}"
    );
}
