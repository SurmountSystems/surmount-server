//! Named blue/green deploy contracts (spec 5.1 / 5.7, track 2B).
//!
//! `deploy_stages_inactive_slot_then_switches`: stage the inactive slot,
//! probe readiness, then switch. `deploy_aborts_if_candidate_fails_readiness`:
//! a failed candidate never replaces the active slot.

use std::collections::BTreeMap;
use std::env;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use surmount_deploy_host::ToolError;
use surmount_deploy_host::blue_green::{
    BlueGreenRequest, CpuArch, HostSlots, RecordingController, SlotColor, SlotController, SlotOp,
    deploy_inactive_then_switch, first_nix_store_path, hook_pipeline, run_blue_green,
    slot_flake_package, slot_gc_root, slot_loopback, slot_unit,
};
use surmount_deploy_host::deploy_pipeline::{
    Cmd, CmdOutput, DeployMode, DeployTarget, Exec, PipelineConfig, Target, VENDOR_CHECKOUT,
};
use surmount_deploy_host::discover_repo_root;

const COMMIT: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

/// Realised slot closure used when `readlink -f` of `slot_gc_root` succeeds.
const PERSIST_STORE: &str = "/nix/store/00000000000000000000000000000000-mail";

/// Realised slot closure recovered from `systemctl show -p ExecStart`.
const RECOVER_STORE: &str = "/nix/store/11111111111111111111111111111111-mail";

/// Second signed commit for the different-closures contract.
const COMMIT_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

/// Slot closure `nix build --no-link --print-out-paths` prints for `commit`.
fn store_path_for_commit(commit: &str) -> String {
    format!("/nix/store/{}-mail", &commit[..32])
}

struct FakeSlots {
    active: BTreeMap<String, SlotColor>,
    readiness_ok: bool,
    ops: Vec<SlotOp>,
    signed: bool,
}

impl FakeSlots {
    fn new(service: &str, active: SlotColor) -> Self {
        let mut map = BTreeMap::new();
        map.insert(service.to_string(), active);
        Self {
            active: map,
            readiness_ok: true,
            ops: Vec::new(),
            signed: true,
        }
    }
}

impl SlotController for FakeSlots {
    fn active_slot(&mut self, service: &str) -> Result<SlotColor, ToolError> {
        self.active
            .get(service)
            .copied()
            .ok_or_else(|| ToolError::fail(format!("unknown service {service}")))
    }

    fn verify_commit(&mut self, commit: &str) -> Result<(), ToolError> {
        self.ops.push(SlotOp::VerifyCommit {
            commit: commit.to_string(),
        });
        if !self.signed {
            return Err(ToolError::fail(format!(
                "blue-green: unsigned commit {commit}"
            )));
        }
        Ok(())
    }

    fn stage_inactive(
        &mut self,
        service: &str,
        color: SlotColor,
        commit: &str,
    ) -> Result<(), ToolError> {
        self.ops.push(SlotOp::StageInactive {
            service: service.to_string(),
            color,
            commit: commit.to_string(),
        });
        Ok(())
    }

    fn readiness(&mut self, service: &str, color: SlotColor) -> Result<bool, ToolError> {
        self.ops.push(SlotOp::Readiness {
            service: service.to_string(),
            color,
            ready: self.readiness_ok,
        });
        Ok(self.readiness_ok)
    }

    fn switch_to(&mut self, service: &str, color: SlotColor) -> Result<(), ToolError> {
        let from = self.active_slot(service)?;
        self.ops.push(SlotOp::Switch {
            service: service.to_string(),
            from,
            to: color,
        });
        self.active.insert(service.to_string(), color);
        Ok(())
    }
}

fn mail_req(dry_run: bool) -> BlueGreenRequest {
    BlueGreenRequest {
        commit: COMMIT.to_string(),
        services: vec!["mail".into()],
        dry_run,
        host_arch: CpuArch::X86_64V3,
        artifact_arch: CpuArch::X86_64V3,
    }
}

#[test]
fn deploy_stages_inactive_slot_then_switches() {
    let mut fake = FakeSlots::new("mail", SlotColor::Blue);
    let report = deploy_inactive_then_switch(&mut fake, &mail_req(false)).unwrap();
    let expected = vec![
        SlotOp::VerifyCommit {
            commit: COMMIT.to_string(),
        },
        SlotOp::StageInactive {
            service: "mail".into(),
            color: SlotColor::Green,
            commit: COMMIT.to_string(),
        },
        SlotOp::Readiness {
            service: "mail".into(),
            color: SlotColor::Green,
            ready: true,
        },
        SlotOp::Switch {
            service: "mail".into(),
            from: SlotColor::Blue,
            to: SlotColor::Green,
        },
    ];
    assert_eq!(
        report.ops, expected,
        "deploy must stage the inactive slot, check readiness, then switch"
    );
    assert_eq!(fake.ops, expected);
    assert_eq!(fake.active.get("mail").copied(), Some(SlotColor::Green));
    assert!(report.switched);
}

#[test]
fn deploy_aborts_if_candidate_fails_readiness() {
    let mut fake = FakeSlots::new("mail", SlotColor::Blue);
    fake.readiness_ok = false;
    let err = deploy_inactive_then_switch(&mut fake, &mail_req(false))
        .expect_err("failed readiness must abort");
    assert!(
        err.message.contains("readiness"),
        "abort must name readiness: {err}"
    );
    assert_eq!(
        fake.active.get("mail").copied(),
        Some(SlotColor::Blue),
        "failed candidate must not replace the active slot"
    );
    assert!(
        fake.ops.iter().any(|op| matches!(
            op,
            SlotOp::StageInactive {
                service,
                color: SlotColor::Green,
                ..
            } if service == "mail"
        )),
        "inactive slot must still be staged before readiness: {:?}",
        fake.ops
    );
    assert!(
        fake.ops.iter().any(|op| matches!(
            op,
            SlotOp::Readiness {
                service,
                ready: false,
                ..
            } if service == "mail"
        )),
        "readiness must run against the candidate: {:?}",
        fake.ops
    );
    assert!(
        !fake
            .ops
            .iter()
            .any(|op| matches!(op, SlotOp::Switch { .. })),
        "switch must not run after failed readiness: {:?}",
        fake.ops
    );
}

fn mail_req_arches(host_arch: CpuArch, artifact_arch: CpuArch) -> BlueGreenRequest {
    BlueGreenRequest {
        commit: COMMIT.to_string(),
        services: vec!["mail".into()],
        dry_run: false,
        host_arch,
        artifact_arch,
    }
}

#[test]
fn deploy_blue_green_same_signed_commit_both_arches() {
    let surmount_1 = mail_req_arches(CpuArch::X86_64V3, CpuArch::X86_64V3);
    let surmount_2 = mail_req_arches(CpuArch::X86_64V4, CpuArch::X86_64V4);
    assert_eq!(surmount_1.commit, surmount_2.commit);
    assert_eq!(surmount_1.commit, COMMIT);
    assert_eq!(surmount_1.artifact_arch, CpuArch::X86_64V3);
    assert_eq!(surmount_2.artifact_arch, CpuArch::X86_64V4);

    let mut host_v3 = FakeSlots::new("mail", SlotColor::Blue);
    let report_v3 = deploy_inactive_then_switch(&mut host_v3, &surmount_1).unwrap();
    assert!(
        report_v3.switched,
        "signed v3 artifact must switch on surmount-1"
    );
    assert_eq!(host_v3.active.get("mail").copied(), Some(SlotColor::Green));
    assert!(
        report_v3.ops.iter().any(|op| matches!(
            op,
            SlotOp::VerifyCommit { commit } if commit == COMMIT
        )),
        "surmount-1 must verify the signed commit: {:?}",
        report_v3.ops
    );

    let mut host_v4 = FakeSlots::new("mail", SlotColor::Blue);
    let report_v4 = deploy_inactive_then_switch(&mut host_v4, &surmount_2).unwrap();
    assert!(
        report_v4.switched,
        "signed v4 artifact must switch on surmount-2"
    );
    assert_eq!(host_v4.active.get("mail").copied(), Some(SlotColor::Green));
    assert!(
        report_v4.ops.iter().any(|op| matches!(
            op,
            SlotOp::VerifyCommit { commit } if commit == COMMIT
        )),
        "surmount-2 must verify the same signed commit: {:?}",
        report_v4.ops
    );
}

#[test]
fn deploy_rejects_unsigned_or_wrong_arch_slot() {
    let mut unsigned = FakeSlots::new("mail", SlotColor::Blue);
    unsigned.signed = false;
    let err = deploy_inactive_then_switch(&mut unsigned, &mail_req(false))
        .expect_err("unsigned commit must be rejected");
    assert!(
        err.message.contains("unsigned"),
        "unsigned reject must name unsigned: {err}"
    );
    assert_eq!(
        unsigned.active.get("mail").copied(),
        Some(SlotColor::Blue),
        "unsigned commit must not replace the active slot"
    );
    assert!(
        !unsigned
            .ops
            .iter()
            .any(|op| matches!(op, SlotOp::Switch { .. })),
        "switch must not run for an unsigned commit: {:?}",
        unsigned.ops
    );

    let mut wrong_arch = FakeSlots::new("mail", SlotColor::Blue);
    let v4_on_surmount_1 = mail_req_arches(CpuArch::X86_64V3, CpuArch::X86_64V4);
    let err = deploy_inactive_then_switch(&mut wrong_arch, &v4_on_surmount_1)
        .expect_err("v4 artifact on surmount-1 must be rejected");
    assert!(
        err.message.contains("v4") && err.message.contains("surmount-1"),
        "wrong-arch reject must name v4 on surmount-1: {err}"
    );
    assert_eq!(
        wrong_arch.active.get("mail").copied(),
        Some(SlotColor::Blue),
        "v4 artifact on surmount-1 must not replace the active slot"
    );
    assert!(
        !wrong_arch
            .ops
            .iter()
            .any(|op| matches!(op, SlotOp::Switch { .. })),
        "switch must not run for v4 on surmount-1: {:?}",
        wrong_arch.ops
    );
}

#[test]
fn deploy_failed_candidate_preserves_active_slot() {
    let mut fake = FakeSlots::new("mail", SlotColor::Blue);
    fake.readiness_ok = false;
    let err = deploy_inactive_then_switch(&mut fake, &mail_req(false))
        .expect_err("unhealthy candidate must abort");
    assert!(
        err.message.contains("readiness"),
        "abort must name readiness: {err}"
    );
    assert_eq!(
        fake.active.get("mail").copied(),
        Some(SlotColor::Blue),
        "failed candidate must not replace the active slot"
    );
    assert!(
        !fake
            .ops
            .iter()
            .any(|op| matches!(op, SlotOp::Switch { .. })),
        "switch must not run after failed readiness: {:?}",
        fake.ops
    );
}

struct FakeExec {
    seen: Vec<Cmd>,
    /// Exit code for `systemctl is-active UNIT`. Missing units use 3 (inactive).
    is_active_code: BTreeMap<String, i32>,
    /// Stdout for `readlink -f` of the color GC root (persist).
    readlink_stdout: String,
    /// Stdout for `systemctl show -p ExecStart` (recover).
    exec_start_stdout: String,
}

impl Default for FakeExec {
    fn default() -> Self {
        Self {
            seen: Vec::new(),
            is_active_code: BTreeMap::new(),
            readlink_stdout: format!("{PERSIST_STORE}\n"),
            exec_start_stdout: String::new(),
        }
    }
}

impl FakeExec {
    fn set_active(&mut self, service: &str, color: SlotColor) {
        for c in [SlotColor::Blue, SlotColor::Green] {
            let code = if c == color { 0 } else { 3 };
            self.is_active_code.insert(slot_unit(service, c), code);
        }
    }
}

fn fake_exec_blue_active() -> FakeExec {
    let mut exec = FakeExec::default();
    exec.set_active("mail", SlotColor::Blue);
    exec
}

fn cmd_tokens(cmd: &Cmd) -> Vec<&str> {
    let mut words = Vec::with_capacity(1 + cmd.args.len());
    words.push(cmd.program.as_str());
    words.extend(cmd.args.iter().map(String::as_str));
    words
}

fn systemctl_is_active_unit(cmd: &Cmd) -> Option<&str> {
    let words = cmd_tokens(cmd);
    let pos = words.iter().position(|w| *w == "is-active")?;
    words[pos + 1..].iter().copied().find(|w| *w != "--")
}

fn systemctl_start_unit(cmd: &Cmd) -> Option<&str> {
    let words = cmd_tokens(cmd);
    let pos = words.iter().position(|w| *w == "start")?;
    words[pos + 1..].iter().copied().find(|w| *w != "--")
}

fn is_readlink(cmd: &Cmd) -> bool {
    cmd.program == "readlink" || cmd.args.iter().any(|a| a == "readlink")
}

fn is_exec_start_show(cmd: &Cmd) -> bool {
    let words = cmd_tokens(cmd);
    words.iter().any(|w| *w == "show") && words.iter().any(|w| *w == "ExecStart")
}

fn is_nix_build(cmd: &Cmd) -> bool {
    cmd_tokens(cmd)
        .windows(2)
        .any(|w| w[0] == "nix" && w[1] == "build")
}

fn hex40_in(s: &str) -> Option<&str> {
    let b = s.as_bytes();
    if b.len() < 40 {
        return None;
    }
    let mut i = 0;
    while i + 40 <= b.len() {
        if b[i..i + 40].iter().all(u8::is_ascii_hexdigit)
            && (i == 0 || !b[i - 1].is_ascii_hexdigit())
            && b.get(i + 40).is_none_or(|c| !c.is_ascii_hexdigit())
        {
            return Some(&s[i..i + 40]);
        }
        i += 1;
    }
    None
}

fn add_root_store(blob: &str) -> String {
    blob.lines()
        .find(|line| line.contains("nix-store") && line.contains("--add-root"))
        .and_then(|line| first_nix_store_path(line).map(str::to_string))
        .unwrap_or_else(|| panic!("stage must nix-store --add-root a store path: {blob}"))
}

impl Exec for FakeExec {
    fn run(&mut self, cmd: &Cmd) -> Result<CmdOutput, ToolError> {
        self.seen.push(cmd.clone());
        if let Some(unit) = systemctl_is_active_unit(cmd) {
            let code = self.is_active_code.get(unit).copied().unwrap_or(3);
            let stdout = if code == 0 { "active\n" } else { "inactive\n" };
            return Ok(CmdOutput {
                code,
                stdout: stdout.to_string(),
                stderr: String::new(),
            });
        }
        if let Some(unit) = systemctl_start_unit(cmd) {
            self.is_active_code.insert(unit.to_string(), 0);
            return Ok(CmdOutput::ok(""));
        }
        if is_readlink(cmd) {
            return Ok(CmdOutput::ok(&self.readlink_stdout));
        }
        if is_exec_start_show(cmd) {
            return Ok(CmdOutput::ok(&self.exec_start_stdout));
        }
        if is_nix_build(cmd) {
            let commit = cmd_tokens(cmd)
                .into_iter()
                .find_map(hex40_in)
                .expect("nix build of a signed commit must name a 40-character git object id");
            return Ok(CmdOutput::ok(&format!(
                "{}\n",
                store_path_for_commit(commit)
            )));
        }
        Ok(CmdOutput::ok("ok\n"))
    }
}

fn argv_blob(cmds: &[Cmd]) -> String {
    cmds.iter()
        .map(|c| format!("{} {}", c.program, c.args.join(" ")))
        .collect::<Vec<_>>()
        .join("\n")
}

fn pipeline_cfg(extra: Vec<String>) -> PipelineConfig {
    let key = Path::new("/tmp/surmount-blue-green-test-key");
    PipelineConfig {
        repo: PathBuf::from("/tmp/surmount-blue-green-test"),
        host_local_src: PathBuf::from("/tmp/surmount-blue-green-test/host-local"),
        builder_key_file: key.to_path_buf(),
        target: Target::new("surmount-1", key).expect("test host"),
        extra,
        deploy_target: DeployTarget::MailVps,
        horizon_gcroots: PathBuf::from("/tmp/surmount-blue-green-test/gc"),
    }
}

fn blue_green_extra() -> Vec<String> {
    vec![
        "--blue-green".into(),
        "--commit".into(),
        COMMIT.to_string(),
        "--services".into(),
        "mail".into(),
    ]
}

fn assert_nix_gc_root(blob: &str, gc_s: &str, store: &str) {
    assert!(
        blob.contains("nix-store"),
        "stage must call nix-store: {blob}"
    );
    assert!(
        blob.contains("--add-root"),
        "stage must pass --add-root: {blob}"
    );
    assert!(
        blob.contains("--indirect"),
        "stage must pass --indirect: {blob}"
    );
    assert!(
        blob.contains(gc_s),
        "stage must name slot_gc_root {gc_s}: {blob}"
    );
    assert!(
        blob.contains(store),
        "stage must GC-root the realised store path {store}: {blob}"
    );
    assert!(
        !blob
            .lines()
            .any(|line| line.contains("ln") && line.contains("-sfn")),
        "must not ln -sfn a commit-named file: {blob}"
    );
    let commit_link = format!("{gc_s}/commit");
    assert!(
        !blob.contains(&commit_link),
        "must not write {commit_link}: {blob}"
    );
}

fn assert_host_slot_argv(blob: &str) {
    let unit = slot_unit("mail", SlotColor::Green);
    let gc = slot_gc_root("mail", SlotColor::Green);
    let gc_s = gc.display().to_string();
    let lb = slot_loopback(1, SlotColor::Green);
    assert!(!blob.is_empty(), "host slot dispatch must issue commands");
    assert!(
        blob.contains(&unit),
        "argv must include slot_unit {unit}: {blob}"
    );
    assert!(
        blob.contains(&gc_s),
        "argv must include slot_gc_root {gc_s}: {blob}"
    );
    assert!(
        blob.contains(&lb),
        "argv must include slot_loopback {lb}: {blob}"
    );
    assert!(
        blob.contains("systemctl") && blob.contains("start"),
        "switch/stage must start the slot unit: {blob}"
    );
    assert!(
        blob.contains("mkdir"),
        "stage must retain the slot gc root: {blob}"
    );
    assert_nix_gc_root(blob, &gc_s, &store_path_for_commit(COMMIT));
}

#[test]
fn non_dry_run_dispatch_must_not_construct_recording_controller() {
    RecordingController::reset_ctor_count();
    let mut exec = fake_exec_blue_active();
    let report = run_blue_green(&mut exec, &mail_req(false)).expect("host slot apply");
    assert!(report.switched, "non-dry-run must switch after readiness");
    assert_eq!(
        RecordingController::ctor_count(),
        0,
        "non-dry-run run_blue_green must not construct RecordingController"
    );
    assert_host_slot_argv(&argv_blob(&exec.seen));

    let before_hook = RecordingController::ctor_count();
    let seen_before_hook = exec.seen.len();
    // Hook must see exactly one active unit (both-active is an error).
    exec.set_active("mail", SlotColor::Blue);
    let cfg = pipeline_cfg(blue_green_extra());
    hook_pipeline(&mut exec, &cfg, DeployMode::Deploy).expect("hook apply");
    assert_eq!(
        RecordingController::ctor_count(),
        before_hook,
        "non-dry-run hook_pipeline must not construct RecordingController"
    );
    assert!(
        exec.seen.len() > seen_before_hook,
        "non-dry-run hook must pass Exec into HostSlots"
    );
    assert_host_slot_argv(&argv_blob(&exec.seen[seen_before_hook..]));
}

#[test]
fn dry_run_dispatch_uses_recording_controller_without_exec() {
    RecordingController::reset_ctor_count();
    let mut exec = FakeExec::default();
    let report = run_blue_green(&mut exec, &mail_req(true)).expect("dry-run");
    assert!(!report.switched, "dry-run must not switch");
    assert!(
        RecordingController::ctor_count() >= 1,
        "dry-run must construct RecordingController"
    );
    assert!(
        exec.seen.is_empty(),
        "dry-run must not issue host Exec commands: {:?}",
        argv_blob(&exec.seen)
    );

    let cfg = pipeline_cfg(blue_green_extra());
    hook_pipeline(&mut exec, &cfg, DeployMode::DryRun).expect("hook dry-run");
    assert!(
        exec.seen.is_empty(),
        "dry-run hook must not start units: {:?}",
        argv_blob(&exec.seen)
    );
}

#[test]
fn stage_inactive_places_signed_commit_into_inactive_slot() {
    let mut exec = FakeExec::default();
    let mut slots = HostSlots::new(&mut exec);
    slots
        .stage_inactive("mail", SlotColor::Green, COMMIT)
        .expect("stage inactive");
    let blob = argv_blob(&exec.seen);
    let gc_s = slot_gc_root("mail", SlotColor::Green).display().to_string();
    let built = store_path_for_commit(COMMIT);
    assert_nix_gc_root(&blob, &gc_s, &built);
    assert!(
        blob.contains("nix") && blob.contains("build") && blob.contains(COMMIT),
        "stage must nix build the signed commit: {blob}"
    );
}

#[test]
fn stage_inactive_persists_signed_store_path_as_nix_gc_root() {
    let mut exec = FakeExec::default();
    exec.readlink_stdout = format!("{PERSIST_STORE}\n");
    let mut slots = HostSlots::new(&mut exec);
    slots
        .stage_inactive("mail", SlotColor::Green, COMMIT)
        .expect("persist gc root");
    let blob = argv_blob(&exec.seen);
    let gc_s = slot_gc_root("mail", SlotColor::Green).display().to_string();
    let built = store_path_for_commit(COMMIT);
    assert_nix_gc_root(&blob, &gc_s, &built);
    assert!(
        blob.contains("--print-out-paths"),
        "persist must nix build --print-out-paths the signed commit: {blob}"
    );
    assert!(
        blob.contains(COMMIT),
        "persist must name the requested commit: {blob}"
    );
    assert!(
        !blob.contains(RECOVER_STORE),
        "persist must not fall through to ExecStart recover: {blob}"
    );
    assert!(
        !blob.contains(PERSIST_STORE) || built == PERSIST_STORE,
        "persist must not reuse the existing gc-root store path: {blob}"
    );
}

#[test]
fn stage_inactive_recovers_store_path_from_execstart_when_gc_root_missing() {
    let mut exec = FakeExec::default();
    exec.readlink_stdout = "not-a-store-path\n".to_string();
    exec.exec_start_stdout = format!("{RECOVER_STORE}/bin/mail\n");
    let mut slots = HostSlots::new(&mut exec);
    slots
        .stage_inactive("mail", SlotColor::Green, COMMIT)
        .expect("build signed commit when gc-root is missing");
    let blob = argv_blob(&exec.seen);
    let gc_s = slot_gc_root("mail", SlotColor::Green).display().to_string();
    let built = store_path_for_commit(COMMIT);
    assert_nix_gc_root(&blob, &gc_s, &built);
    assert!(
        blob.contains("nix") && blob.contains("build") && blob.contains(COMMIT),
        "missing gc-root must still nix build the signed commit: {blob}"
    );
    assert!(
        !blob.contains(RECOVER_STORE),
        "must not reuse ExecStart when the requested commit differs: {blob}"
    );
    assert!(
        !blob.contains(PERSIST_STORE),
        "must not add-root the persist dummy: {blob}"
    );
}

#[test]
fn signed_slot_store_path_different_commits_produce_different_closures() {
    let mut exec_a = FakeExec::default();
    exec_a.readlink_stdout = format!("{PERSIST_STORE}\n");
    exec_a.exec_start_stdout = format!("{RECOVER_STORE}/bin/mail\n");
    {
        let mut slots = HostSlots::new(&mut exec_a);
        slots
            .stage_inactive("mail", SlotColor::Green, COMMIT)
            .expect("stage commit A");
    }
    let blob_a = argv_blob(&exec_a.seen);
    let store_a = add_root_store(&blob_a);

    let mut exec_b = FakeExec::default();
    exec_b.readlink_stdout = format!("{PERSIST_STORE}\n");
    exec_b.exec_start_stdout = format!("{RECOVER_STORE}/bin/mail\n");
    {
        let mut slots = HostSlots::new(&mut exec_b);
        slots
            .stage_inactive("mail", SlotColor::Green, COMMIT_B)
            .expect("stage commit B");
    }
    let blob_b = argv_blob(&exec_b.seen);
    let store_b = add_root_store(&blob_b);

    assert_ne!(
        store_a, store_b,
        "different signed commits must realize different slot closures; reuse of an existing gc-root or ExecStart path is the miss: {store_a} vs {store_b}\nA:{blob_a}\nB:{blob_b}"
    );
    assert_ne!(
        store_a, PERSIST_STORE,
        "commit A must not reuse the existing gc-root store path {PERSIST_STORE}: {blob_a}"
    );
    assert_ne!(
        store_b, PERSIST_STORE,
        "commit B must not reuse the existing gc-root store path {PERSIST_STORE}: {blob_b}"
    );
    assert_ne!(
        store_a, RECOVER_STORE,
        "commit A must not reuse ExecStart {RECOVER_STORE}: {blob_a}"
    );
    assert!(
        blob_a.contains("nix")
            && blob_a.contains("build")
            && blob_a.contains("--no-link")
            && blob_a.contains("--print-out-paths"),
        "commit A must nix build --no-link --print-out-paths the signed commit: {blob_a}"
    );
    assert!(
        blob_a.contains(COMMIT),
        "nix build argv must name commit A: {blob_a}"
    );
    assert!(
        blob_b.contains(COMMIT_B),
        "nix build argv must name commit B: {blob_b}"
    );
    assert_eq!(store_a, store_path_for_commit(COMMIT));
    assert_eq!(store_b, store_path_for_commit(COMMIT_B));
}

#[test]
fn active_slot_fails_closed_when_both_units_active() {
    let mut exec = FakeExec::default();
    exec.is_active_code
        .insert(slot_unit("mail", SlotColor::Blue), 0);
    exec.is_active_code
        .insert(slot_unit("mail", SlotColor::Green), 0);
    let mut slots = HostSlots::new(&mut exec);
    let err = slots
        .active_slot("mail")
        .expect_err("both-active must not default Blue");
    assert!(
        err.message.contains("both slot units active"),
        "both-active error must name both units: {err}"
    );
    assert!(
        !err.message.contains("Blue") || err.message.contains("both"),
        "both-active must fail closed, not return Blue: {err}"
    );
}

#[test]
fn active_slot_is_read_from_host_not_in_memory_default() {
    let green_unit = slot_unit("mail", SlotColor::Green);
    let blue_unit = slot_unit("mail", SlotColor::Blue);
    let mut exec = FakeExec::default();
    exec.is_active_code.insert(green_unit.clone(), 0);
    exec.is_active_code.insert(blue_unit.clone(), 3);
    let mut slots = HostSlots::new(&mut exec);
    assert_eq!(
        slots.active_slot("mail").expect("host query"),
        SlotColor::Green,
        "Green is-active must not yield default Blue"
    );
    let blob = argv_blob(&exec.seen);
    assert!(
        blob.contains("is-active"),
        "active_slot must query systemctl is-active: {blob}"
    );
    assert!(
        blob.contains(&green_unit),
        "active_slot must query slot_unit {green_unit}: {blob}"
    );

    let mut exec2 = FakeExec::default();
    exec2.is_active_code.insert(green_unit, 0);
    exec2.is_active_code.insert(blue_unit, 3);
    let mut fresh = HostSlots::new(&mut exec2);
    assert_eq!(
        fresh.active_slot("mail").expect("fresh host query"),
        SlotColor::Green,
        "a new HostSlots must read Green from Exec, not an in-memory default"
    );
}

/// Catalog names are not flake packages. `nix build .?rev=` must use
/// attrs that exist under `packages` in flake.nix.
/// Dest-parallel/2b is the dest cargo copy. Product dest_repo_root must
/// not hardcode it. Tests may set env SURMOUNT_VENDOR_CHECKOUT to this path.
const DEST_SLOT_REPO_ROOT: &str = "/home/nixbuilder/surmount-server-dest-parallel/2b";

/// Path leftover dest_repo_root defaulted to. Product must not use it.
const MISSING_DEST_CHECKOUT: &str = "/home/nixbuilder/surmount-server";

static VENDOR_CHECKOUT_LOCK: Mutex<()> = Mutex::new(());

fn with_vendor_checkout<R>(value: Option<&str>, f: impl FnOnce() -> R) -> R {
    let _guard = VENDOR_CHECKOUT_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let prev_surmount = env::var("SURMOUNT_VENDOR_CHECKOUT").ok();
    let prev_vendor = env::var("VENDOR_CHECKOUT").ok();
    // Serial dest_repo_root dest-contracts. Restore after each test.
    unsafe {
        match value {
            Some(v) => env::set_var("SURMOUNT_VENDOR_CHECKOUT", v),
            None => env::remove_var("SURMOUNT_VENDOR_CHECKOUT"),
        }
        env::remove_var("VENDOR_CHECKOUT");
    }
    let out = f();
    unsafe {
        match prev_surmount {
            Some(v) => env::set_var("SURMOUNT_VENDOR_CHECKOUT", v),
            None => env::remove_var("SURMOUNT_VENDOR_CHECKOUT"),
        }
        match prev_vendor {
            Some(v) => env::set_var("VENDOR_CHECKOUT", v),
            None => env::remove_var("VENDOR_CHECKOUT"),
        }
    }
    out
}

fn nix_build_installable(blob: &str) -> Option<&str> {
    blob.split_whitespace()
        .find(|w| w.starts_with(".?rev=") && w.contains('#'))
}

#[test]
fn slot_flake_package_maps_catalog_names_to_real_packages() {
    assert_eq!(slot_flake_package("mail-smtp").unwrap(), "stalwart-mail");
    assert_eq!(slot_flake_package("mail").unwrap(), "stalwart-mail");
    assert_eq!(slot_flake_package("splora-mainnet").unwrap(), "splora");
    assert_eq!(
        slot_flake_package("splora-liquid").unwrap(),
        "splora-liquid"
    );
    assert_eq!(
        slot_flake_package("management-admin").unwrap(),
        "management-ui"
    );
    let err = slot_flake_package("not-a-package").expect_err("unknown catalog name");
    assert!(
        err.message.contains("no flake package"),
        "unknown catalog name must fail closed: {err}"
    );
}

#[test]
fn stage_inactive_builds_mapped_flake_package_not_catalog_name() {
    let cases = [
        ("mail-smtp", "stalwart-mail"),
        ("mail", "stalwart-mail"),
        ("mail-client", "stalwart-mail"),
        ("mail-jmap", "stalwart-mail"),
        ("splora-mainnet", "splora"),
        ("splora-testnet3", "splora"),
        ("splora-testnet4", "splora"),
        ("splora-mutinynet", "splora"),
        ("splora-liquid", "splora-liquid"),
        ("management-admin", "management-ui"),
    ];
    for (service, pkg) in cases {
        let mut exec = FakeExec::default();
        let mut slots = HostSlots::new(&mut exec);
        slots
            .stage_inactive(service, SlotColor::Green, COMMIT)
            .unwrap_or_else(|e| panic!("stage {service}: {e}"));
        let blob = argv_blob(&exec.seen);
        let want = format!(".?rev={COMMIT}#{pkg}");
        let catalog = format!(".?rev={COMMIT}#{service}");
        let got = nix_build_installable(&blob).unwrap_or("");
        assert_eq!(
            got, want,
            "{service} must nix build flake package {pkg}, not catalog name: {blob}"
        );
        if service != pkg {
            assert_ne!(
                got, catalog,
                "{service} must not nix build missing flake attr {service}: {blob}"
            );
        }
    }
}

#[test]
fn dest_repo_root_src_does_not_hardcode_dest_parallel_2b() {
    let src = include_str!("../src/blue_green.rs");
    assert!(
        !src.contains("/home/nixbuilder/surmount-server-dest-parallel/2b"),
        "product dest_repo_root must not hardcode dest-parallel/2b; dest SSH uses SURMOUNT_VENDOR_CHECKOUT"
    );
    assert!(
        !src.contains("DEST_SLOT_REPO_ROOT"),
        "product dest_repo_root must not keep DEST_SLOT_REPO_ROOT; dest-parallel/2b is tests only"
    );
    assert!(
        !src.contains(MISSING_DEST_CHECKOUT),
        "product dest_repo_root must not default to {MISSING_DEST_CHECKOUT}; that path does not exist on dest or horizon"
    );
    assert!(
        !src.contains("env::var(\"VENDOR_CHECKOUT\")"),
        "product dest_repo_root must read SURMOUNT_VENDOR_CHECKOUT, not env VENDOR_CHECKOUT"
    );
    assert!(
        src.contains("env::var(\"SURMOUNT_VENDOR_CHECKOUT\")"),
        "product dest_repo_root must read env SURMOUNT_VENDOR_CHECKOUT (deploy-app.nix / child_nix)"
    );
    assert!(
        src.contains("discover_repo_root()"),
        "product slot_host_repo_root local runs must call discover_repo_root()"
    );
}

#[test]
fn host_cmd_dest_ssh_uses_dest_repo_root_cwd() {
    with_vendor_checkout(Some(DEST_SLOT_REPO_ROOT), || {
        let key = Path::new("/tmp/surmount-blue-green-test-key");
        let target = Target::new("surmount-2", key).expect("dest host");
        let mut exec = FakeExec::default();
        {
            let mut slots = HostSlots::with_target(&mut exec, Some(&target));
            slots
                .stage_inactive("mail-smtp", SlotColor::Green, COMMIT)
                .expect("stage dest ssh");
        }
        let blob = argv_blob(&exec.seen);
        assert!(
            blob.contains("ssh") && blob.contains("root@surmount-2"),
            "dest HostSlots must ssh to dest: {blob}"
        );
        assert!(
            blob.contains("env") && blob.contains("-C") && blob.contains(DEST_SLOT_REPO_ROOT),
            "dest SSH must env -C dest repo root {DEST_SLOT_REPO_ROOT}: {blob}"
        );
        let got = nix_build_installable(&blob).unwrap_or("");
        assert_eq!(
            got,
            format!(".?rev={COMMIT}#stalwart-mail"),
            "dest SSH nix build must use mapped flake package: {blob}"
        );
        assert!(
            !blob.contains(&format!(".?rev={COMMIT}#mail-smtp")),
            "dest SSH must not build catalog name mail-smtp: {blob}"
        );
        for cmd in &exec.seen {
            if cmd.program == "ssh" {
                assert!(
                    cmd.dir.is_none(),
                    "ssh Cmd.dir is local; remote cwd is env -C, not login home: {:?}",
                    cmd.dir
                );
            }
        }
    });
}

#[test]
fn host_cmd_dest_ssh_without_vendor_checkout_uses_configured_dest_checkout() {
    with_vendor_checkout(None, || {
        let key = Path::new("/tmp/surmount-blue-green-test-key");
        let target = Target::new("surmount-2", key).expect("dest host");
        let mut exec = FakeExec::default();
        {
            let mut slots = HostSlots::with_target(&mut exec, Some(&target));
            slots
                .stage_inactive("mail-smtp", SlotColor::Green, COMMIT)
                .expect("stage dest ssh configured checkout");
        }
        let blob = argv_blob(&exec.seen);
        assert!(
            blob.contains("env") && blob.contains("-C") && blob.contains(VENDOR_CHECKOUT),
            "dest SSH without SURMOUNT_VENDOR_CHECKOUT must env -C Nix-provided checkout {VENDOR_CHECKOUT}: {blob}"
        );
        assert!(
            !blob.contains(MISSING_DEST_CHECKOUT),
            "dest SSH without SURMOUNT_VENDOR_CHECKOUT must not use {MISSING_DEST_CHECKOUT}: {blob}"
        );
        assert!(
            !blob.contains("/home/nixbuilder/surmount-server-dest-parallel/2b"),
            "dest SSH without SURMOUNT_VENDOR_CHECKOUT must not use dest-parallel/2b: {blob}"
        );
    });
}

#[test]
fn host_cmd_local_dest_sets_repo_root_dir() {
    with_vendor_checkout(Some(DEST_SLOT_REPO_ROOT), || {
        let mut exec = FakeExec::default();
        let mut slots = HostSlots::new(&mut exec);
        slots
            .stage_inactive("splora-mainnet", SlotColor::Green, COMMIT)
            .expect("stage local dest");
        let want = discover_repo_root();
        assert_ne!(
            want,
            PathBuf::from(MISSING_DEST_CHECKOUT),
            "discover_repo_root must not be {MISSING_DEST_CHECKOUT}"
        );
        assert!(
            exec.seen.iter().any(|c| c.dir.as_ref() == Some(&want)),
            "local dest host_cmd must set Cmd.dir to discover_repo_root {}: {:?}",
            want.display(),
            exec.seen.iter().map(|c| &c.dir).collect::<Vec<_>>()
        );
        assert!(
            !exec
                .seen
                .iter()
                .any(|c| c.dir.as_ref() == Some(&PathBuf::from(MISSING_DEST_CHECKOUT))),
            "local dest must not use {MISSING_DEST_CHECKOUT}: {:?}",
            exec.seen.iter().map(|c| &c.dir).collect::<Vec<_>>()
        );
        let blob = argv_blob(&exec.seen);
        let got = nix_build_installable(&blob).unwrap_or("");
        assert_eq!(
            got,
            format!(".?rev={COMMIT}#splora"),
            "local dest nix build must use mapped flake package splora: {blob}"
        );
    });
}

#[test]
fn host_cmd_local_default_directory_is_discover_repo_root() {
    with_vendor_checkout(None, || {
        let want = discover_repo_root();
        assert_ne!(
            want.as_os_str(),
            MISSING_DEST_CHECKOUT,
            "default local directory must be discover_repo_root, not {MISSING_DEST_CHECKOUT}"
        );
        let mut exec = FakeExec::default();
        let mut slots = HostSlots::new(&mut exec);
        slots
            .stage_inactive("splora-mainnet", SlotColor::Green, COMMIT)
            .expect("stage local default directory");
        assert!(
            exec.seen.iter().any(|c| c.dir.as_ref() == Some(&want)),
            "local HostSlots with no SURMOUNT_VENDOR_CHECKOUT must use discover_repo_root {}: {:?}",
            want.display(),
            exec.seen.iter().map(|c| &c.dir).collect::<Vec<_>>()
        );
        assert!(
            !exec
                .seen
                .iter()
                .any(|c| c.dir.as_ref() == Some(&PathBuf::from(MISSING_DEST_CHECKOUT))),
            "local default directory must not be {MISSING_DEST_CHECKOUT}: {:?}",
            exec.seen.iter().map(|c| &c.dir).collect::<Vec<_>>()
        );
    });
}
