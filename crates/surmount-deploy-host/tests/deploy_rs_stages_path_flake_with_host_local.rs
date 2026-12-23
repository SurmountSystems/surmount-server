//! deploy-rs path (`nix/deploy-app.nix`, `run .#deploy-rs-switch`) must
//! evaluate a path: flake of the root-owned staging directory that holds
//! host-local from `SURMOUNT_HOST_LOCAL_DIR`.
//!
//! A git+file: flake of the vendor checkout (`.#mail-vps`) drops
//! gitignored host-local/: the built system then lost the static eth0
//! address, hardware-configuration.nix and the private service fragments.
//! A path: flake of the vendor checkout copies vendor/nix-store into the
//! Nix store. Scripts run through `bash` from PATH: the Nix build sandbox
//! has no `/usr/bin/env`.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use surmount_deploy_host::deploy_pipeline::stage_path_flake;

const APP: &str = include_str!("../../../nix/deploy-app.nix");
const FLAKE: &str = include_str!("../../../flake.nix");
const PIPELINE: &str = include_str!("../src/deploy_pipeline.rs");
const CHILD: &str = include_str!("../src/child_nix.rs");
const STAGING_DIR: &str = "/root/surmount-path-flake";
const HOST_LOCAL_DEFAULT: &str = "/root/surmount-server/host-local";
const FAKE_KEY: &str =
    "ssh-ed25519 testonlynotalivekeyxxxxxxxxxxxxxxxxxxxxxxxx dest-contract@test\n";

fn repo_file(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
}

fn tmp_work(prefix: &str) -> PathBuf {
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

fn write(path: &Path, body: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

struct StageOut {
    success: bool,
    stderr: String,
}

fn run_stage(checkout: &Path, staging: &Path, host_local: &Path) -> StageOut {
    match stage_path_flake(
        checkout,
        staging,
        host_local,
        &repo_file("nix/path-flake-rsync-excludes.txt"),
    ) {
        Ok(()) => StageOut {
            success: true,
            stderr: String::new(),
        },
        Err(e) => StageOut {
            success: false,
            stderr: e.to_string(),
        },
    }
}

fn fixture_checkout(root: &Path) -> PathBuf {
    let checkout = root.join("checkout");
    write(&checkout.join("flake.nix"), "{ }\n");
    write(&checkout.join("hosts/mail-vps/configuration.nix"), "{ }\n");
    write(
        &checkout.join("vendor/nix-store/nix/store/marker"),
        "vendor\n",
    );
    write(&checkout.join(".git/HEAD"), "ref: refs/heads/HB-1\n");
    write(&checkout.join("target/marker"), "target\n");
    write(&checkout.join("crates/target/marker"), "target\n");
    write(&checkout.join("result-1/marker"), "result\n");
    std::os::unix::fs::symlink("/nonexistent-result", checkout.join("result")).unwrap();
    write(
        &checkout.join("host-local/VENDOR_CHECKOUT_HOST_LOCAL"),
        "must not be staged\n",
    );
    checkout
}

fn fixture_host_local(root: &Path, keys: &str) -> PathBuf {
    let hl = root.join("canonical-host-local");
    write(&hl.join("authorized_keys"), keys);
    write(&hl.join("default.nix"), "{ }\n");
    write(&hl.join("private-fragment.nix"), "{ }\n");
    fs::set_permissions(
        hl.join("private-fragment.nix"),
        fs::Permissions::from_mode(0o600),
    )
    .unwrap();
    hl
}

#[test]
fn deploy_app_evaluates_path_flake_of_staging_not_vendor_checkout() {
    assert!(
        APP.contains(&format!("stagingDir = \"{STAGING_DIR}\";"))
            && APP.contains("nodeArg = \"path:${stagingDir}#mail-vps\";"),
        "deploy-rs must evaluate path:{STAGING_DIR}#mail-vps"
    );
    assert!(
        !APP.contains("nodeArg = \".#mail-vps\"") && !APP.contains("nodeArg = \"git+file:"),
        "git+file: flake of the vendor checkout drops gitignored host-local/"
    );
    assert!(
        !APP.contains("'path:/mnt/hdd/projects/server")
            && !APP.contains("nodeArg = \"path:/mnt/hdd/projects/server"),
        "path: flake of the vendor checkout copies vendor/nix-store into the Nix store"
    );
    let deploy_execs: Vec<&str> = APP
        .lines()
        .filter(|l| l.trim_start().starts_with("exec ${deployBin}/bin/deploy"))
        .collect();
    assert_eq!(
        deploy_execs.len(),
        2,
        "dry-run and switch deploy execs: {deploy_execs:?}"
    );
    for line in &deploy_execs {
        assert!(
            line.contains("--checksigs '${nodeArg}'"),
            "every deploy exec must keep --checksigs and use nodeArg: {line}"
        );
    }
    assert!(
        !APP.contains("writeShellScriptBin") && !APP.contains("writeShellScript "),
        "deploy-app.nix must not wrap with writeShellScriptBin; wrappers live in surmount-deploy-host"
    );
    assert!(
        APP.contains("SURMOUNT_PATH_FLAKE_STAGING ${stagingDir}")
            && APP.contains("SURMOUNT_HOST_LOCAL_DEFAULT ${hostLocalDefault}")
            && APP.contains("SURMOUNT_PATH_FLAKE_EXCLUDES ${./path-flake-rsync-excludes.txt}"),
        "leftover wrap must pass staging dir, host-local default, and the shared exclude list"
    );
    // The path: flake is staged once in the Rust leftover wrap, before
    // either --dry-activate or the real deploy exec.
    let start = CHILD
        .find("fn run_deploy_rs_switch")
        .expect("leftover wrap must live in surmount-deploy-host child_nix");
    let rest = &CHILD[start..];
    let end = rest.find("\n#[cfg(test)]").unwrap_or(rest.len());
    let body = &rest[..end];
    assert_eq!(
        body.matches("stage_leftover_path_flake").count(),
        1,
        "path: flake staging must be invoked exactly once in the leftover wrap"
    );
    let stage = body.find("stage_leftover_path_flake").expect("stage");
    let exec = body
        .find("cmd.exec()")
        .expect("leftover wrap must exec deploy-rs");
    assert!(
        stage < exec,
        "path: flake staging must run before every leftover deploy exec"
    );
    assert!(
        body.contains("--checksigs") && body.contains("--dry-activate"),
        "leftover wrap must keep --checksigs and branch dry-activate after staging"
    );
    assert!(
        APP.contains(&format!("hostLocalDefault = \"{HOST_LOCAL_DEFAULT}\";"))
            && CHILD.contains("SURMOUNT_HOST_LOCAL_DIR")
            && CHILD.contains("SURMOUNT_HOST_LOCAL_DEFAULT"),
        "host-local source must default to {HOST_LOCAL_DEFAULT} and be overridable"
    );
    assert!(
        PIPELINE.contains("rsync")
            && PIPELINE.contains("--no-owner")
            && PIPELINE.contains("--no-group")
            && APP.contains("${./path-flake-rsync-excludes.txt}"),
        "staging must rsync --no-owner --no-group and use the shared exclude list"
    );
    assert!(
        PIPELINE.contains("--exclude-from=\"$excludes\"")
            && PIPELINE.contains("--exclude /host-local/"),
        "staging must use the shared exclude list and never copy the vendor checkout's host-local/"
    );
    assert!(
        FLAKE.contains("hl = ./host-local;"),
        "flake.nix hostLocalModules must read ./host-local at the flake root"
    );
}

#[test]
fn staging_holds_canonical_host_local_and_no_vendor_git_target_result() {
    let root = tmp_work("surmount-deploy-rs-stage");
    let checkout = fixture_checkout(&root);
    let host_local = fixture_host_local(&root, FAKE_KEY);
    let staging = root.join("staging");
    // Leftovers from an older run must be removed.
    write(&staging.join("vendor/nix-store/stale"), "stale\n");
    write(&staging.join(".git/HEAD"), "stale\n");
    write(&staging.join("host-local/STALE"), "stale\n");

    let out = run_stage(&checkout, &staging, &host_local);
    assert!(out.success, "staging must succeed: {}", out.stderr);
    let mode = fs::metadata(&staging).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700, "staging directory must be 0700");
    assert!(staging.join("flake.nix").is_file());
    assert!(staging.join("hosts/mail-vps/configuration.nix").is_file());
    assert!(
        staging.join("host-local/default.nix").is_file()
            && staging.join("host-local/authorized_keys").is_file(),
        "staged path: flake must contain host-local at the flake root"
    );
    let frag_mode = fs::metadata(staging.join("host-local/private-fragment.nix"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(frag_mode, 0o600, "host-local modes must be preserved");
    assert!(
        !staging
            .join("host-local/VENDOR_CHECKOUT_HOST_LOCAL")
            .exists()
            && !staging.join("host-local/STALE").exists(),
        "host-local must come only from SURMOUNT_HOST_LOCAL_DIR"
    );
    for p in [
        "vendor",
        ".git",
        "target",
        "crates/target",
        "result",
        "result-1",
    ] {
        assert!(
            fs::symlink_metadata(staging.join(p)).is_err(),
            "staging must not contain {p}"
        );
    }
    assert!(
        checkout
            .join("host-local/VENDOR_CHECKOUT_HOST_LOCAL")
            .is_file()
            && checkout.join("vendor/nix-store/nix/store/marker").is_file(),
        "staging must not modify the vendor checkout"
    );
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn staging_fails_loud_without_host_local_or_usable_key() {
    let root = tmp_work("surmount-deploy-rs-stage-fail");
    let checkout = fixture_checkout(&root);

    let missing = run_stage(
        &checkout,
        &root.join("staging-a"),
        &root.join("no-such-host-local"),
    );
    assert!(!missing.success, "missing host-local must fail");
    assert!(
        missing
            .stderr
            .contains("host-local dir missing or not a directory"),
        "{}",
        missing.stderr
    );
    assert!(
        !root.join("staging-a").exists(),
        "no staging before host-local checks pass"
    );

    let empty = fixture_host_local(&root, "");
    let out = run_stage(&checkout, &root.join("staging-b"), &empty);
    assert!(!out.success, "empty authorized_keys must fail");
    assert!(
        out.stderr
            .contains("lockout risk: no usable SSH authorized key"),
        "{}",
        out.stderr
    );
    let _ = fs::remove_dir_all(&root);
}
