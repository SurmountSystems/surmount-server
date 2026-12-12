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
use std::process::{Command, Output};

const APP: &str = include_str!("../../../nix/deploy-app.nix");
const FLAKE: &str = include_str!("../../../flake.nix");
const STAGE: &str = include_str!("../../../nix/deploy-rs-stage-path-flake.sh");
const STAGING_DIR: &str = "/root/surmount-path-flake";
const HOST_LOCAL_DEFAULT: &str = "/root/surmount-server/host-local";
const FAKE_KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIDESTCONTRACTFAKEKEYNOTREAL0000000000 test\n";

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

fn run_stage(checkout: &Path, staging: &Path, host_local: &Path) -> Output {
    Command::new("bash")
        .arg(repo_file("nix/deploy-rs-stage-path-flake.sh"))
        .arg(checkout)
        .arg(staging)
        .arg(host_local)
        .arg(repo_file("nix/path-flake-rsync-excludes.txt"))
        .output()
        .expect("bash from PATH must run the staging script")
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
    // The path: flake is staged once, at the top level of the wrapper
    // script (same indentation as the `if [ "$dry_activate" ... ]` that
    // picks the exec), before either deploy exec. Every branch therefore
    // runs against a freshly staged flake.
    let lines: Vec<&str> = APP.lines().collect();
    let indent = |l: &str| l.len() - l.trim_start().len();
    let stage_at: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.trim() == "${stagePathFlake}")
        .map(|(i, _)| i)
        .collect();
    assert_eq!(
        stage_at.len(),
        1,
        "path: flake staging must be invoked exactly once in the wrapper script: {stage_at:?}"
    );
    let stage = stage_at[0];
    let branch_at = lines
        .iter()
        .position(|l| l.trim_start().starts_with("if [ \"$dry_activate\" -eq 1 ]"))
        .expect("wrapper must branch on $dry_activate");
    assert_eq!(
        indent(lines[stage]),
        indent(lines[branch_at]),
        "path: flake staging must sit at the script's top level, not inside a branch"
    );
    assert!(
        stage < branch_at,
        "path: flake staging must run before the dry_activate branch picks a deploy exec"
    );
    let exec_at: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.trim_start().starts_with("exec ${deployBin}/bin/deploy"))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(exec_at.len(), 2, "two deploy execs: {exec_at:?}");
    for i in exec_at {
        assert!(
            stage < i,
            "path: flake staging must run before every deploy exec: {}",
            lines[i]
        );
    }
    assert!(
        APP.contains(
            "SURMOUNT_HOST_LOCAL_DIR=\"''${SURMOUNT_HOST_LOCAL_DIR:-${hostLocalDefault}}\""
        ) && APP.contains(&format!("hostLocalDefault = \"{HOST_LOCAL_DEFAULT}\";")),
        "host-local source must default to {HOST_LOCAL_DEFAULT} and be overridable"
    );
    assert!(
        APP.contains("${./deploy-rs-stage-path-flake.sh}")
            && APP.contains("${./path-flake-rsync-excludes.txt}"),
        "deploy-app.nix must run the shared staging script with the shared exclude list"
    );
    assert!(
        STAGE.contains("--exclude-from=\"$excludes\"") && STAGE.contains("--exclude /host-local/"),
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
    assert!(
        out.status.success(),
        "staging must succeed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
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
    assert!(!missing.status.success(), "missing host-local must fail");
    assert!(
        String::from_utf8_lossy(&missing.stderr)
            .contains("host-local dir missing or not a directory"),
        "{}",
        String::from_utf8_lossy(&missing.stderr)
    );
    assert!(
        !root.join("staging-a").exists(),
        "no staging before host-local checks pass"
    );

    let empty = fixture_host_local(&root, "");
    let out = run_stage(&checkout, &root.join("staging-b"), &empty);
    assert!(!out.status.success(), "empty authorized_keys must fail");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("lockout risk: no usable SSH authorized key"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let _ = fs::remove_dir_all(&root);
}
