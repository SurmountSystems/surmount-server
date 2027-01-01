//! Dest `surmount-deploy-host` runtime-closure preflight.
//!
//! Dest cargo:
//! `cargo test -p surmount-deploy-host --test runtime_closure_preflight -- --test-threads=1`

use std::fs;
use std::path::PathBuf;

use surmount_deploy_host::ToolError;
use surmount_deploy_host::deploy_pipeline::{
    Cmd, CmdOutput, DeployMode, Exec, PipelineConfig, run_pipeline,
};
use surmount_deploy_host::runtime_closure_preflight::{
    HASH_GHC_ZLIB_FIXTURE, evaluate_runtime_closure_qr,
};

const FAKE_KEY: &str =
    "ssh-ed25519 AAAATESTONLYNOTALIVEKEYXXXXXXXXXXXXXXXXXXXXXXXXXXX surmount-2-test\n";
const HEAD: &str = "2222222222222222222222222222222222222222";
const PIPELINE_ACTIVATABLE: &str =
    "/nix/store/aaaa-activatable-nixos-system-surmount-2-27.05.20261214.f56b719";
const PIPELINE_TOPLEVEL: &str = "/nix/store/tttt-nixos-system-surmount-2-27.05.20261214.f56b719";

const HASH_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const HASH_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const HASH_C: &str = "cccccccccccccccccccccccccccccccc";
const HASH_D: &str = "dddddddddddddddddddddddddddddddd";
const HASH_E: &str = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
const HASH_F: &str = "ffffffffffffffffffffffffffffffff";
const HASH_G: &str = "0000000000000000000000000000000g";
const HASH_H: &str = "11111111111111111111111111111111";

fn store(hash: &str, name: &str) -> String {
    format!("/nix/store/{hash}-{name}")
}

fn qr(lines: &[&str]) -> String {
    let mut s = lines.join("\n");
    s.push('\n');
    s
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

fn assert_fail_names_python3(err: &ToolError, path: &str) {
    let msg = err.to_string();
    assert!(
        msg.contains(path),
        "fail must name the store path {path}: {msg}"
    );
    assert!(msg.contains("python3"), "fail must name python3: {msg}");
    assert!(
        msg.contains("tests/runtime-headless-zero.nix"),
        "fail must name dest dest-eval dest tests/runtime-headless-zero.nix: {msg}"
    );
}

#[test]
fn runtime_closure_preflight_fails_on_python3_in_toplevel_qr() {
    let python3 = store(HASH_A, "python3-3.12.12");
    let python3_minimal = store(HASH_B, "python3Minimal-3.12.12");
    let listing = qr(&[
        &store(HASH_C, "glibc-2.40-66"),
        &python3,
        &python3_minimal,
        &store(HASH_D, "openssl-3.5.4"),
    ]);
    let err = evaluate_runtime_closure_qr(&listing).expect_err(
        "fixture dest toplevel nix-store -qR names python3 including python3Minimal; dest deploy-rs must not proceed",
    );
    assert_fail_names_python3(&err, &python3);
    let msg = err.to_string();
    assert!(
        msg.contains(&python3) || msg.contains(&python3_minimal),
        "fail must name a python3 store path: {msg}"
    );

    let only_minimal = qr(&[&python3_minimal]);
    let err_min = evaluate_runtime_closure_qr(&only_minimal)
        .expect_err("python3Minimal is python3; there is no python3Minimal exception");
    assert_fail_names_python3(&err_min, &python3_minimal);
}

#[test]
fn runtime_closure_preflight_fails_on_ghc_in_toplevel_qr() {
    let ghc = store(HASH_A, "ghc-9.8.2");
    let listing = qr(&[&store(HASH_C, "glibc-2.40-66"), &ghc]);
    let err = evaluate_runtime_closure_qr(&listing).expect_err(
        "fixture dest toplevel nix-store -qR names ghc; dest deploy-rs must not proceed",
    );
    let msg = err.to_string();
    assert!(
        msg.contains(&ghc),
        "fail must name the ghc store path: {msg}"
    );
    assert!(msg.contains("ghc"), "fail must name ghc: {msg}");
    assert!(
        msg.contains("tests/runtime-headless-zero.nix"),
        "fail must name dest dest-eval dest tests/runtime-headless-zero.nix: {msg}"
    );
}

#[test]
fn runtime_closure_preflight_fails_on_shared_mime_info_in_toplevel_qr() {
    let mime = store(HASH_A, "shared-mime-info-2.4");
    let listing = qr(&[&store(HASH_C, "glibc-2.40-66"), &mime]);
    let err = evaluate_runtime_closure_qr(&listing).expect_err(
        "fixture dest toplevel nix-store -qR names shared-mime-info; dest deploy-rs must not proceed",
    );
    let msg = err.to_string();
    assert!(
        msg.contains(&mime),
        "fail must name the shared-mime-info store path: {msg}"
    );
    assert!(
        msg.contains("shared-mime-info"),
        "fail must name shared-mime-info: {msg}"
    );
    assert!(
        msg.contains("tests/runtime-headless-zero.nix"),
        "fail must name dest dest-eval dest tests/runtime-headless-zero.nix: {msg}"
    );
}

#[test]
fn runtime_closure_preflight_passes_clean_headless_toplevel_qr() {
    let listing = qr(&[
        &store(HASH_C, "glibc-2.40-66"),
        &store(HASH_D, "openssl-3.5.4"),
        HASH_GHC_ZLIB_FIXTURE,
        &store(HASH_E, "bash-5.2-p37"),
        &store(HASH_F, "coreutils-9.5"),
    ]);
    let msg = evaluate_runtime_closure_qr(&listing).expect(
        "clean dest toplevel nix-store -qR has no python3, ghc, or desktop names; dest preflight must pass",
    );
    assert!(
        msg.contains("runtime-closure-preflight"),
        "pass line must name runtime-closure-preflight: {msg}"
    );
}

struct Home {
    dir: PathBuf,
    repo: PathBuf,
}

fn home_with_overlay() -> Home {
    let dir = tmp("rcp-deploy-home");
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
        } else if t.contains("nix-store") && t.contains("-qR") {
            format!(
                "{}\n{}\n",
                store(HASH_C, "glibc-2.40-66"),
                HASH_GHC_ZLIB_FIXTURE
            )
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
fn runtime_closure_preflight_runs_in_both_dry_run_and_deploy() {
    for mode in [DeployMode::DryRun, DeployMode::Deploy] {
        let cmds = surmount_2_run(mode);
        let texts = all(&cmds);
        let check = texts
            .iter()
            .position(|c| c.contains("nix-store") && c.contains("-qR"))
            .unwrap_or_else(|| {
                panic!(
                    "{mode:?}: dest dry-run and dest deploy must both invoke runtime_closure_preflight (nix-store -qR): {texts:#?}"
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
        let mount = texts
            .iter()
            .position(|c| c.contains("nix-mount-preflight"))
            .expect("nix_mount_preflight must stay; this preflight does not steal it");
        let deploy_rs = cmds
            .iter()
            .position(|c| c.program.ends_with("/bin/deploy"))
            .expect("deploy-rs");
        assert!(
            boot < check && mount < check && check < deploy_rs,
            "{mode:?}: runtime_closure_preflight sits with bootloader_preflight and nix_mount_preflight, before deploy-rs: {texts:#?}"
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
fn runtime_closure_preflight_hash_ghc_does_not_false_positive() {
    assert_eq!(
        HASH_GHC_ZLIB_FIXTURE,
        "/nix/store/n3r5plqb277wkn1nc7lgc1ghswmxjghc-zlib-1.4"
    );
    let zlib = qr(&[HASH_GHC_ZLIB_FIXTURE]);
    let msg = evaluate_runtime_closure_qr(&zlib).expect(
        "dest matcher must strip /nix/store/<32-char-hash>- first; ghc letters in the hash are not a ghc hit",
    );
    assert!(
        msg.contains("runtime-closure-preflight"),
        "hash fixture must print a pass line: {msg}"
    );

    let ghc_name = store(HASH_G, "foo-ghc-9.8.2");
    let haskell_name = store(HASH_H, "foo-haskell-1.0");
    let python3_name = store(HASH_E, "foo-python3-3.12.12");
    let err_ghc = evaluate_runtime_closure_qr(&qr(&[&ghc_name]))
        .expect_err("package name containing -ghc- must fail closed");
    assert!(
        err_ghc.to_string().contains(&ghc_name),
        "must name the -ghc- store path: {err_ghc}"
    );
    let err_hs = evaluate_runtime_closure_qr(&qr(&[&haskell_name]))
        .expect_err("package name containing -haskell- must fail closed");
    assert!(
        err_hs.to_string().contains(&haskell_name),
        "must name the -haskell- store path: {err_hs}"
    );
    let err_py = evaluate_runtime_closure_qr(&qr(&[&python3_name]))
        .expect_err("package name containing -python3- must fail closed");
    assert!(
        err_py.to_string().contains(&python3_name),
        "must name the -python3- store path: {err_py}"
    );
}
