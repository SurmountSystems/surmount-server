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

const FAKE_NIX_UUID: &str = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb";
const FAKE_HDD_UUID: &str = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
const FAKE_ROOT_UUID: &str = "cccccccc-cccc-cccc-cccc-cccccccccccc";

fn disk_by_uuid(uuid: &str) -> String {
    format!("/dev/disk/by-uuid/{uuid}")
}

fn dedicated_filesystems(nix_dev: &str, hdd_dev: &str) -> String {
    format!(
        "{{\n  fileSystems.\"/nix\" = {{\n    device = \"{nix_dev}\";\n    fsType = \"ext4\";\n  }};\n  fileSystems.\"/mnt/hdd\" = {{\n    device = \"{hdd_dev}\";\n    fsType = \"ext4\";\n  }};\n  fileSystems.\"/\" = {{\n    device = \"{}\";\n    fsType = \"ext4\";\n  }};\n}}\n",
        disk_by_uuid(FAKE_ROOT_UUID)
    )
}

fn dedicated_unit(nix_dev: &str) -> String {
    format!("[Unit]\nDescription=Mount /nix\n\n[Mount]\nWhat={nix_dev}\nWhere=/nix\nType=ext4\n")
}

fn dedicated_fstab(nix_dev: &str) -> String {
    format!("{nix_dev} /nix ext4 defaults 0 2\n")
}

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
    write_mount_files(toplevel, NIX_MOUNT_UNIT, FSTAB, FILESYSTEMS_NIX);
}

fn write_mount_files(toplevel: &Path, unit_text: &str, fstab: &str, filesystems: &str) {
    let unit = toplevel.join("etc/systemd/system/nix.mount");
    fs::create_dir_all(unit.parent().unwrap()).unwrap();
    fs::write(&unit, unit_text).unwrap();
    fs::write(toplevel.join("etc/fstab"), fstab).unwrap();
    fs::write(toplevel.join("hardware-configuration.nix"), filesystems).unwrap();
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

fn dedicated_layout(
    root: &Path,
    live_nix_source: &str,
    include_activatable: bool,
    include_rollback_nix: bool,
    nix_dev: &str,
    hdd_dev: &str,
) -> NixMountPreflightLayout {
    let toplevel = root.join("toplevel");
    let backing = root.join("backing");
    let fs = dedicated_filesystems(nix_dev, hdd_dev);
    write_mount_files(
        &toplevel,
        &dedicated_unit(nix_dev),
        &dedicated_fstab(nix_dev),
        &fs,
    );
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
        filesystems_nix: fs,
    }
}

#[test]
fn nix_mount_preflight_fails_when_target_closure_missing_in_backing() {
    let root = tmp("nmp-missing-closure");
    let nix_dev = disk_by_uuid(FAKE_NIX_UUID);
    let hdd_dev = disk_by_uuid(FAKE_HDD_UUID);
    let layout = dedicated_layout(&root, &nix_dev, false, true, &nix_dev, &hdd_dev);
    let missing = layout.backing.join("store").join(store_rest(ACTIVATABLE));
    assert!(
        !missing.exists(),
        "fixture must omit the activatable under the target /nix partition"
    );
    let err = evaluate_nix_mount_preflight(&layout).expect_err(
        "activatable missing on the target /nix partition; preflight must fail closed, not proceed to deploy-rs",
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
    let nix_dev = disk_by_uuid(FAKE_NIX_UUID);
    let hdd_dev = disk_by_uuid(FAKE_HDD_UUID);
    let layout = dedicated_layout(&root, &nix_dev, true, false, &nix_dev, &hdd_dev);
    let missing_nix = layout.backing.join("store").join(store_rest(NIX_BIN));
    assert!(
        !missing_nix.exists(),
        "fixture must omit rollback nix under the target /nix partition"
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
    let root = tmp("nmp-no-nix-fs");
    let toplevel = root.join("toplevel");
    let backing = root.join("backing");
    fs::create_dir_all(toplevel.join("etc")).unwrap();
    fs::write(toplevel.join("etc/fstab"), "# no /nix\n").unwrap();
    fs::write(toplevel.join("hardware-configuration.nix"), "{ }\n").unwrap();
    populate_backing(&backing, true, true);
    let layout = NixMountPreflightLayout {
        toplevel,
        live_nix_source: "/dev/nvme0n1p2".into(),
        backing,
        activatable: ACTIVATABLE.to_string(),
        toplevel_store: TOPLEVEL.to_string(),
        current_system: CURRENT.to_string(),
        rollback_nix: NIX_BIN.to_string(),
        rollback_nix_env: NIX_ENV.to_string(),
        previous_profile_store: PREV.to_string(),
        filesystems_nix: "{ }\n".into(),
    };
    let out = evaluate_nix_mount_preflight(&layout)
        .expect("rooted toplevel without fileSystems.\"/nix\" must skip");
    match out {
        NixMountPreflightOutcome::Skip { message } => {
            assert!(
                message.contains("skip") && message.contains("fileSystems.\"/nix\""),
                "skip line must name the missing /nix filesystem: {message}"
            );
            assert!(
                message.contains("nix-mount-preflight"),
                "skip line must be the preflight line: {message}"
            );
        }
        other => panic!("expected Skip when there is no fileSystems.\"/nix\", got {other:?}"),
    }
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn nix_mount_preflight_rejects_bind_alias_nix_on_mnt_hdd() {
    let root = tmp("nmp-reject-bind-alias");
    let layout = layout(&root, NIX_HDD_BACKING, true, true);
    let err = evaluate_nix_mount_preflight(&layout).expect_err(
        "bind of /nix from /mnt/hdd/nix must fail closed even when live SOURCE is that path",
    );
    let msg = err.to_string();
    assert!(
        msg.contains("nix-mount-preflight"),
        "fail must name the preflight: {msg}"
    );
    assert!(
        msg.contains(NIX_HDD_BACKING) && (msg.contains("bind") || msg.contains("alias")),
        "fail must reject the /mnt/hdd/nix bind alias: {msg}"
    );
    assert!(
        !msg.contains("skip"),
        "bind alias must not skip fail-closed: {msg}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn nix_mount_preflight_rejects_nix_sharing_mnt_hdd_block_device() {
    let root = tmp("nmp-reject-shared-disk");
    let shared = disk_by_uuid(FAKE_HDD_UUID);
    let layout = dedicated_layout(&root, &shared, true, true, &shared, &shared);
    let err = evaluate_nix_mount_preflight(&layout)
        .expect_err("fileSystems.\"/nix\".device must not be the /mnt/hdd block device");
    let msg = err.to_string();
    assert!(
        msg.contains("nix-mount-preflight"),
        "fail must name the preflight: {msg}"
    );
    assert!(
        msg.contains("/mnt/hdd")
            && (msg.contains("share") || msg.contains("same") || msg.contains("block")),
        "fail must name sharing the /mnt/hdd block device: {msg}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn nix_mount_preflight_fails_closed_when_target_nix_missing_activatable() {
    let root = tmp("nmp-dedicated-missing-activatable");
    let nix_dev = disk_by_uuid(FAKE_NIX_UUID);
    let hdd_dev = disk_by_uuid(FAKE_HDD_UUID);
    let layout = dedicated_layout(&root, &nix_dev, false, true, &nix_dev, &hdd_dev);
    let missing = layout.backing.join("store").join(store_rest(ACTIVATABLE));
    assert!(
        !missing.exists(),
        "fixture must omit activatable under the target /nix partition"
    );
    let err = evaluate_nix_mount_preflight(&layout)
        .expect_err("missing activatable on the target /nix partition must fail closed");
    let msg = err.to_string();
    assert!(
        msg.contains("nix-mount-preflight") && msg.contains("missing"),
        "fail must name the preflight and missing: {msg}"
    );
    assert!(
        msg.contains(ACTIVATABLE) || msg.contains(missing.to_string_lossy().as_ref()),
        "fail must name the missing activatable: {msg}"
    );
    assert!(
        !msg.contains(NIX_HDD_BACKING),
        "dedicated /nix missing paths must not be reported under /mnt/hdd/nix: {msg}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn nix_mount_preflight_fails_closed_when_target_nix_missing_rollback_nix() {
    let root = tmp("nmp-dedicated-missing-rollback");
    let nix_dev = disk_by_uuid(FAKE_NIX_UUID);
    let hdd_dev = disk_by_uuid(FAKE_HDD_UUID);
    let layout = dedicated_layout(&root, &nix_dev, true, false, &nix_dev, &hdd_dev);
    let missing = layout.backing.join("store").join(store_rest(NIX_BIN));
    assert!(
        !missing.exists(),
        "fixture must omit rollback nix under the target /nix partition"
    );
    let err = evaluate_nix_mount_preflight(&layout)
        .expect_err("missing rollback nix on the target /nix partition must fail closed");
    let msg = err.to_string();
    assert!(
        msg.contains("nix-mount-preflight") && msg.contains("missing"),
        "fail must name the preflight and missing: {msg}"
    );
    assert!(
        msg.contains("nix")
            && (msg.contains(NIX_BIN) || msg.contains(missing.to_string_lossy().as_ref())),
        "fail must name the missing rollback nix: {msg}"
    );
    assert!(
        !msg.contains(NIX_HDD_BACKING),
        "dedicated /nix missing paths must not be reported under /mnt/hdd/nix: {msg}"
    );
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn nix_mount_preflight_passes_dedicated_direct_mount_with_closures() {
    let root = tmp("nmp-dedicated-pass");
    let nix_dev = disk_by_uuid(FAKE_NIX_UUID);
    let hdd_dev = disk_by_uuid(FAKE_HDD_UUID);
    let layout = dedicated_layout(&root, &nix_dev, true, true, &nix_dev, &hdd_dev);
    let out = evaluate_nix_mount_preflight(&layout)
        .expect("dedicated /nix with closures on that partition must pass");
    match out {
        NixMountPreflightOutcome::Pass { message } => {
            assert!(
                message.contains("nix-mount-preflight"),
                "pass line must name the preflight: {message}"
            );
            assert!(
                !message.contains(NIX_HDD_BACKING),
                "pass must not treat /mnt/hdd/nix as the target: {message}"
            );
            assert!(
                message.contains("activatable")
                    && message.contains("rollback")
                    && (message.contains("dedicated")
                        || message.contains("/nix")
                        || message.contains(&nix_dev)),
                "pass must name closures on the dedicated /nix: {message}"
            );
        }
        other => panic!("expected Pass for dedicated direct /nix with closures, got {other:?}"),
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

#[test]
fn nix_mount_preflight_still_runs_in_both_dry_run_and_deploy() {
    for mode in [DeployMode::DryRun, DeployMode::Deploy] {
        let cmds = surmount_2_run(mode);
        let texts = all(&cmds);
        let check = texts
            .iter()
            .position(|c| c.contains("nix-mount-preflight"))
            .unwrap_or_else(|| {
                panic!(
                    "{mode:?}: dry-run and deploy must both still invoke nix_mount_preflight: {texts:#?}"
                )
            });
        let script = &texts[check];
        assert!(
            script.contains("root@surmount-2"),
            "preflight still runs on surmount-2: {script}"
        );
        assert!(
            script.contains("stat -c %d /nix")
                && script.contains("stat -c %d /mnt/hdd")
                && script.contains("stat -c %d /"),
            "{mode:?}: facts script must sample live st_dev of /nix, /mnt/hdd, and / dynamically: {script}"
        );
        assert!(
            !script.contains("BACKING='/mnt/hdd/nix'") && !script.contains("BACKING=/mnt/hdd/nix"),
            "{mode:?}: closures must be checked on fileSystems.\"/nix\".device, not hardcoded /mnt/hdd/nix: {script}"
        );
        let deploy_rs = cmds
            .iter()
            .position(|c| c.program.ends_with("/bin/deploy"))
            .expect("deploy-rs");
        assert!(
            check < deploy_rs,
            "{mode:?}: nix_mount_preflight still runs before deploy-rs"
        );
        let deploy_cmd = &cmds[deploy_rs];
        assert!(
            !deploy_cmd.args.iter().any(|a| a == "--no-auto-rollback"),
            "must keep auto-rollback flags; do not add --no-auto-rollback: {:?}",
            deploy_cmd.args
        );
        assert!(
            !script.contains("runtime-closure-preflight"),
            "nix_mount_preflight must not steal runtime_closure_preflight: {script}"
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
