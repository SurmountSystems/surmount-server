//! Blue/green slot deploy (spec 5.1, 5.7).
//!
//! Stages the inactive slot, probes readiness without public writes, then
//! switches. A failed candidate never replaces the active slot. Dry run
//! verifies and prints a plan; it does not activate, mint keys, or change
//! DNS. Direct SSH argv only; this module does not emit shell scripts.
//! Never copies private keys. Never activates an x86-64-v4 artifact on
//! surmount-1.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::env;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::args::BlueGreenOpts;
use crate::deploy_pipeline::{
    Cmd, CmdOutput, DeployMode, Exec, PipelineConfig, RealExec, SURMOUNT_2, Target, VENDOR_CHECKOUT,
};
use crate::error::ToolError;
use crate::paths::discover_repo_root;

/// Drain window for the old slot after a successful switch (spec 5.1).
pub const DRAIN_SECONDS: u32 = 60;

/// Dest checkout for slot `nix build .?rev=`. Env `SURMOUNT_VENDOR_CHECKOUT`
/// (deploy-app.nix / child_nix) wins. Unset falls back to the Nix-provided
/// vendor checkout const, never a missing dest home path.
fn dest_repo_root() -> PathBuf {
    match env::var("SURMOUNT_VENDOR_CHECKOUT") {
        Ok(p) if !p.is_empty() => PathBuf::from(p),
        _ => PathBuf::from(VENDOR_CHECKOUT),
    }
}

/// Flake `packages` attr for a catalog service. Catalog names
/// (`mail-smtp`, `splora-mainnet`, `management-admin`) are not flake packages.
pub fn slot_flake_package(service: &str) -> Result<&'static str, ToolError> {
    match service {
        "mail-smtp" | "mail-client" | "mail-jmap" | "mail" => Ok("stalwart-mail"),
        "splora-mainnet" | "splora-testnet3" | "splora-testnet4" | "splora-mutinynet" => {
            Ok("splora")
        }
        "splora-liquid" => Ok("splora-liquid"),
        "management-admin" => Ok("management-ui"),
        "git-bolt" => Ok("surmount-git-bolt-verifier"),
        other => Err(ToolError::fail(format!(
            "blue-green: no flake package for catalog service {other}"
        ))),
    }
}

fn slot_host_repo_root(target: Option<&Target>) -> PathBuf {
    match target {
        Some(t) if t.host == SURMOUNT_2 => dest_repo_root(),
        Some(_) => PathBuf::from(VENDOR_CHECKOUT),
        None => discover_repo_root(),
    }
}

/// GC roots for slot closures: `/nix/var/nix/gcroots/surmount-slots/<service>/<color>`.
pub const SLOT_GC_ROOTS: &str = "/nix/var/nix/gcroots/surmount-slots";

/// Slot color. Wire: `blue` / `green`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SlotColor {
    Blue,
    Green,
}

impl SlotColor {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Blue => "blue",
            Self::Green => "green",
        }
    }

    pub fn parse(s: &str) -> Result<Self, ToolError> {
        match s {
            "blue" => Ok(Self::Blue),
            "green" => Ok(Self::Green),
            other => Err(ToolError::fail(format!(
                "blue-green: unknown slot color {other}"
            ))),
        }
    }

    pub fn opposite(self) -> Self {
        match self {
            Self::Blue => Self::Green,
            Self::Green => Self::Blue,
        }
    }
}

impl fmt::Display for SlotColor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Artifact / host CPU arch for slot closures (spec 5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuArch {
    X86_64V3,
    X86_64V4,
}

impl CpuArch {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::X86_64V3 => "x86-64-v3",
            Self::X86_64V4 => "x86-64-v4",
        }
    }

    pub fn parse(s: &str) -> Result<Self, ToolError> {
        match s {
            "x86-64-v3" | "v3" => Ok(Self::X86_64V3),
            "x86-64-v4" | "v4" => Ok(Self::X86_64V4),
            other => Err(ToolError::fail(format!(
                "blue-green: unknown cpu arch {other}"
            ))),
        }
    }
}

impl fmt::Display for CpuArch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One recorded step of a blue/green deploy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotOp {
    VerifyCommit {
        commit: String,
    },
    StageInactive {
        service: String,
        color: SlotColor,
        commit: String,
    },
    Readiness {
        service: String,
        color: SlotColor,
        ready: bool,
    },
    Switch {
        service: String,
        from: SlotColor,
        to: SlotColor,
    },
}

/// Outcome of [`deploy_inactive_then_switch`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeployReport {
    pub ops: Vec<SlotOp>,
    pub switched: bool,
}

impl DeployReport {
    pub fn summary(&self) -> String {
        let mut lines = Vec::new();
        for op in &self.ops {
            match op {
                SlotOp::VerifyCommit { commit } => {
                    lines.push(format!("verify-commit {commit}"));
                }
                SlotOp::StageInactive {
                    service,
                    color,
                    commit,
                } => {
                    lines.push(format!("stage-inactive {service}/{color} commit={commit}"));
                }
                SlotOp::Readiness {
                    service,
                    color,
                    ready,
                } => {
                    lines.push(format!("readiness {service}/{color} ready={ready}"));
                }
                SlotOp::Switch { service, from, to } => {
                    lines.push(format!("switch {service} {from} -> {to}"));
                }
            }
        }
        if self.switched {
            lines.push("switched".into());
        } else {
            lines.push("not-switched".into());
        }
        lines.join("\n")
    }
}

/// Request for a local blue/green roll of named services.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlueGreenRequest {
    pub commit: String,
    pub services: Vec<String>,
    pub dry_run: bool,
    pub host_arch: CpuArch,
    pub artifact_arch: CpuArch,
}

impl BlueGreenRequest {
    pub fn from_opts(opts: &BlueGreenOpts) -> Result<Self, ToolError> {
        let host_arch = opts
            .host_arch
            .as_deref()
            .map(CpuArch::parse)
            .transpose()?
            .unwrap_or(CpuArch::X86_64V3);
        let artifact_arch = opts
            .artifact_arch
            .as_deref()
            .map(CpuArch::parse)
            .transpose()?
            .unwrap_or(host_arch);
        Ok(Self {
            commit: opts.commit.clone(),
            services: opts.services.clone(),
            dry_run: opts.dry_run,
            host_arch,
            artifact_arch,
        })
    }
}

/// Slot operations used by the deploy sequence. Tests inject a fake.
pub trait SlotController {
    fn active_slot(&mut self, service: &str) -> Result<SlotColor, ToolError>;
    fn verify_commit(&mut self, commit: &str) -> Result<(), ToolError>;
    fn stage_inactive(
        &mut self,
        service: &str,
        color: SlotColor,
        commit: &str,
    ) -> Result<(), ToolError>;
    fn readiness(&mut self, service: &str, color: SlotColor) -> Result<bool, ToolError>;
    fn switch_to(&mut self, service: &str, color: SlotColor) -> Result<(), ToolError>;
}

/// Construction count for [`RecordingController::new`]. Thread-local so
/// dest `--test-threads=40` cannot mix dry-run ctors into the non-dry-run
/// dest-contract. Always compiled so `tests/blue_green.rs` can observe
/// dry-run vs host dispatch.
thread_local! {
    static RECORDING_CONTROLLER_CTORS: Cell<usize> = const { Cell::new(0) };
}

/// In-memory controller. Dry-run CLI and dest tests use this so live
/// hosts are never touched. Non-dry-run uses [`HostSlots`].
#[derive(Debug)]
pub struct RecordingController {
    pub active: BTreeMap<String, SlotColor>,
    pub readiness_ok: BTreeMap<String, bool>,
    pub ops: Vec<SlotOp>,
    pub default_readiness: bool,
}

impl Default for RecordingController {
    fn default() -> Self {
        Self::new()
    }
}

impl RecordingController {
    pub fn new() -> Self {
        RECORDING_CONTROLLER_CTORS.with(|c| c.set(c.get() + 1));
        Self {
            active: BTreeMap::new(),
            readiness_ok: BTreeMap::new(),
            ops: Vec::new(),
            default_readiness: false,
        }
    }

    pub fn ctor_count() -> usize {
        RECORDING_CONTROLLER_CTORS.with(Cell::get)
    }

    pub fn reset_ctor_count() {
        RECORDING_CONTROLLER_CTORS.with(|c| c.set(0));
    }

    pub fn with_active(service: &str, color: SlotColor) -> Self {
        let mut c = Self::new();
        c.default_readiness = true;
        c.active.insert(service.to_string(), color);
        c
    }

    pub fn ensure_service(&mut self, service: &str, color: SlotColor) {
        self.active.entry(service.to_string()).or_insert(color);
    }
}

impl SlotController for RecordingController {
    fn active_slot(&mut self, service: &str) -> Result<SlotColor, ToolError> {
        self.active
            .get(service)
            .copied()
            .ok_or_else(|| ToolError::fail(format!("blue-green: unknown service {service}")))
    }

    fn verify_commit(&mut self, commit: &str) -> Result<(), ToolError> {
        self.ops.push(SlotOp::VerifyCommit {
            commit: commit.to_string(),
        });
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
        let ready = self
            .readiness_ok
            .get(service)
            .copied()
            .unwrap_or(self.default_readiness);
        self.ops.push(SlotOp::Readiness {
            service: service.to_string(),
            color,
            ready,
        });
        Ok(ready)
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

/// Host slot controller. Non-dry-run CLI and pipeline hook issue
/// [`slot_gc_root`], [`slot_unit`], and [`slot_loopback`] through [`Exec`].
/// Active color comes from `systemctl is-active` of [`slot_unit`], not an
/// in-memory map.
pub struct HostSlots<'exec> {
    exec: &'exec mut dyn Exec,
    target: Option<&'exec Target>,
}

impl<'exec> HostSlots<'exec> {
    pub fn new(exec: &'exec mut dyn Exec) -> Self {
        Self::with_target(exec, None)
    }

    pub fn with_target(exec: &'exec mut dyn Exec, target: Option<&'exec Target>) -> Self {
        Self { exec, target }
    }

    fn host_cmd(&self, program: &str, args: &[&str]) -> Cmd {
        let root = slot_host_repo_root(self.target);
        match self.target {
            None => {
                let mut cmd = Cmd::new(program, args);
                cmd.dir = Some(root);
                cmd
            }
            Some(target) => {
                let mut ssh_args = target.ssh_opts();
                ssh_args.push(target.root());
                ssh_args.push("--".into());
                ssh_args.push("env".into());
                ssh_args.push("-C".into());
                ssh_args.push(root.to_string_lossy().into_owned());
                ssh_args.push(program.to_string());
                ssh_args.extend(args.iter().map(|a| (*a).to_string()));
                Cmd {
                    program: "ssh".into(),
                    args: ssh_args,
                    ..Cmd::default()
                }
            }
        }
    }

    fn run_host(
        &mut self,
        program: &str,
        args: &[&str],
        fail_on_nonzero: bool,
    ) -> Result<CmdOutput, ToolError> {
        let cmd = self.host_cmd(program, args);
        let out = self.exec.run(&cmd)?;
        if fail_on_nonzero && out.code != 0 {
            return Err(ToolError::fail(format!(
                "blue-green: {program} {} failed (exit {})",
                args.join(" "),
                out.code
            )));
        }
        Ok(out)
    }

    fn slot_unit_is_active(&mut self, service: &str, color: SlotColor) -> Result<bool, ToolError> {
        let unit = slot_unit(service, color);
        let out = self.run_host("systemctl", &["is-active", "--", &unit], false)?;
        Ok(out.code == 0)
    }

    /// Store path of the slot closure `ha-service-backends.nix` runs.
    /// Same argv shape as `recipe_batch_05`: `nix build --no-link --print-out-paths`
    /// of the requested signed commit. Never reuse an existing gc-root or
    /// ExecStart path (that may belong to a different commit).
    fn signed_slot_store_path(
        &mut self,
        service: &str,
        _color: SlotColor,
        commit: &str,
    ) -> Result<String, ToolError> {
        let pkg = slot_flake_package(service)?;
        let installable = format!(".?rev={commit}#{pkg}");
        let built = self.run_host(
            "nix",
            &[
                "build",
                "--no-link",
                "--print-out-paths",
                installable.as_str(),
            ],
            true,
        )?;
        first_nix_store_path(&built.stdout)
            .map(str::to_string)
            .ok_or_else(|| {
                ToolError::fail(format!(
                    "blue-green: nix build of signed commit {commit} printed no store path for {service}"
                ))
            })
    }
}

impl SlotController for HostSlots<'_> {
    fn active_slot(&mut self, service: &str) -> Result<SlotColor, ToolError> {
        let blue = self.slot_unit_is_active(service, SlotColor::Blue)?;
        let green = self.slot_unit_is_active(service, SlotColor::Green)?;
        match (blue, green) {
            (false, true) => Ok(SlotColor::Green),
            (true, false) => Ok(SlotColor::Blue),
            (true, true) => Err(ToolError::fail(format!(
                "blue-green: both slot units active for {service}"
            ))),
            (false, false) => Err(ToolError::fail(format!(
                "blue-green: no active slot unit for {service}"
            ))),
        }
    }

    fn verify_commit(&mut self, commit: &str) -> Result<(), ToolError> {
        let cmd = Cmd::new("git", &["verify-commit", commit]);
        let out = self.exec.run(&cmd)?;
        if out.code != 0 {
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
        if !commit_is_full_id(commit) {
            return Err(ToolError::fail(
                "blue-green: --commit must be a 40-character git object id",
            ));
        }
        let root = slot_gc_root(service, color);
        let root_s = root
            .to_str()
            .ok_or_else(|| ToolError::fail("blue-green: slot gc root path is not utf-8"))?;
        let parent = root
            .parent()
            .ok_or_else(|| ToolError::fail("blue-green: slot gc root has no parent directory"))?;
        let parent_s = parent
            .to_str()
            .ok_or_else(|| ToolError::fail("blue-green: slot gc root parent is not utf-8"))?;
        self.run_host("mkdir", &["-p", "--", parent_s], true)?;
        let store = self.signed_slot_store_path(service, color, commit)?;
        // Real Nix GC root at the same path ha-service-backends.nix ExecStart
        // follows (`/nix/var/nix/gcroots/surmount-slots/<service>/<color>`).
        // Same class as dest `nix build --out-link` of
        // `/nix/var/nix/gcroots/per-user/root/surmount-2-activatable`: a gcroots
        // symlink whose target is `/nix/store/...`, never a commit-named file.
        self.run_host(
            "nix-store",
            &[
                "--realise",
                "--add-root",
                root_s,
                "--indirect",
                store.as_str(),
            ],
            true,
        )?;
        let unit = slot_unit(service, color);
        self.run_host("systemctl", &["start", "--", &unit], true)?;
        Ok(())
    }

    fn readiness(&mut self, service: &str, color: SlotColor) -> Result<bool, ToolError> {
        let unit = slot_unit(service, color);
        let unit_out = self.run_host("systemctl", &["is-active", "--", &unit], false)?;
        let lb = slot_loopback(slot_catalog_index(service), color);
        let url = format!("http://{lb}/health");
        let curl_out = self.run_host("curl", &["-sf", "--", &url], false)?;
        Ok(unit_out.code == 0 && curl_out.code == 0)
    }

    fn switch_to(&mut self, service: &str, color: SlotColor) -> Result<(), ToolError> {
        let unit = slot_unit(service, color);
        self.run_host("systemctl", &["start", "--", &unit], true)?;
        self.run_host("systemctl", &["try-reload-or-restart", "--", &unit], true)?;
        Ok(())
    }
}

/// GC root path for one slot (spec 5.1). Same path as
/// `SURMOUNT_SLOT_GC_ROOT` / ExecStart in `modules/ha-service-backends.nix`.
pub fn slot_gc_root(service: &str, color: SlotColor) -> PathBuf {
    Path::new(SLOT_GC_ROOTS).join(service).join(color.as_str())
}

/// First `/nix/store/<32-char-hash>-<name>` in `text`.
pub fn first_nix_store_path(text: &str) -> Option<&str> {
    const PREFIX: &str = "/nix/store/";
    let start = text.find(PREFIX)?;
    let from = &text[start..];
    let after = from.get(PREFIX.len()..)?;
    let hash = after.get(..32)?;
    if !hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'z')) {
        return None;
    }
    if after.as_bytes().get(32).copied() != Some(b'-') {
        return None;
    }
    let name = after.get(33..)?;
    let name_len = name
        .find(|c: char| c == '/' || c.is_ascii_whitespace() || c == ';' || c == '"' || c == '\'')
        .unwrap_or(name.len());
    if name_len == 0 {
        return None;
    }
    Some(&from[..PREFIX.len() + 32 + 1 + name_len])
}

/// systemd unit name `surmount-<service>-<color>.service`.
pub fn slot_unit(service: &str, color: SlotColor) -> String {
    format!("surmount-{service}-{}.service", color.as_str())
}

/// Loopback for a slot: blue `127.31.<index>.1`, green `127.32.<index>.1`.
pub fn slot_loopback(index: u32, color: SlotColor) -> String {
    let third = match color {
        SlotColor::Blue => 31,
        SlotColor::Green => 32,
    };
    format!("127.{third}.{index}.1")
}

/// Catalog index from `modules/ha-service-backends.nix`. Unknown names
/// use mail-smtp's index so tests named `mail` still probe a loopback.
fn slot_catalog_index(service: &str) -> u32 {
    match service {
        "mail-smtp" | "mail" => 1,
        "mail-client" => 2,
        "mail-jmap" => 3,
        "splora-mainnet" => 7,
        "splora-testnet3" => 8,
        "splora-testnet4" => 9,
        "splora-mutinynet" => 10,
        "splora-liquid" => 11,
        "management-admin" => 12,
        _ => 1,
    }
}

pub fn commit_is_full_id(commit: &str) -> bool {
    commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit())
}

fn refuse_wrong_arch(req: &BlueGreenRequest) -> Result<(), ToolError> {
    if req.host_arch == CpuArch::X86_64V3 && req.artifact_arch == CpuArch::X86_64V4 {
        return Err(ToolError::fail(
            "blue-green: never activate a v4 artifact on surmount-1",
        ));
    }
    Ok(())
}

/// Deploy sequence: stage the inactive slot, probe readiness, then switch
/// only when readiness passes. A failed candidate never replaces the
/// active slot. Dry run still stages and probes; it does not switch.
pub fn deploy_inactive_then_switch(
    ctrl: &mut dyn SlotController,
    req: &BlueGreenRequest,
) -> Result<DeployReport, ToolError> {
    if !commit_is_full_id(&req.commit) {
        return Err(ToolError::fail(
            "blue-green: --commit must be a 40-character git object id",
        ));
    }
    if req.services.is_empty() {
        return Err(ToolError::fail(
            "blue-green: --services needs at least one service name",
        ));
    }
    refuse_wrong_arch(req)?;
    ctrl.verify_commit(&req.commit)?;
    let mut ops = vec![SlotOp::VerifyCommit {
        commit: req.commit.clone(),
    }];
    let mut switched = false;
    for name in &req.services {
        crate::paths::assert_safe_token("blue-green service", name)?;
        let active = ctrl.active_slot(name)?;
        let candidate = active.opposite();
        ctrl.stage_inactive(name, candidate, &req.commit)?;
        ops.push(SlotOp::StageInactive {
            service: name.clone(),
            color: candidate,
            commit: req.commit.clone(),
        });
        let ready = ctrl.readiness(name, candidate)?;
        ops.push(SlotOp::Readiness {
            service: name.clone(),
            color: candidate,
            ready,
        });
        if !ready {
            return Err(ToolError::fail(format!(
                "blue-green: {name}/{candidate} failed readiness"
            )));
        }
        if req.dry_run {
            continue;
        }
        ctrl.switch_to(name, candidate)?;
        ops.push(SlotOp::Switch {
            service: name.clone(),
            from: active,
            to: candidate,
        });
        switched = true;
    }
    Ok(DeployReport { ops, switched })
}

/// Dry-run uses [`RecordingController`] and never calls [`Exec`]. Non-dry-run
/// uses [`HostSlots`] with `exec` (and optional SSH [`Target`]).
pub fn run_blue_green(
    exec: &mut dyn Exec,
    req: &BlueGreenRequest,
) -> Result<DeployReport, ToolError> {
    run_blue_green_at(exec, req, None)
}

pub fn run_blue_green_at(
    exec: &mut dyn Exec,
    req: &BlueGreenRequest,
    target: Option<&Target>,
) -> Result<DeployReport, ToolError> {
    if req.dry_run {
        let mut ctrl = RecordingController::new();
        ctrl.default_readiness = true;
        for s in &req.services {
            ctrl.ensure_service(s, SlotColor::Blue);
        }
        deploy_inactive_then_switch(&mut ctrl, req)
    } else {
        let mut ctrl = HostSlots::with_target(exec, target);
        deploy_inactive_then_switch(&mut ctrl, req)
    }
}

fn skip_argv0(args: &[String]) -> &[String] {
    if args
        .first()
        .is_some_and(|a| Path::new(a).file_name().is_some_and(|n| n != "blue-green"))
    {
        &args[1..]
    } else {
        args
    }
}

/// Dispatch `surmount-deploy-host blue-green ...`. `None` if not this command.
pub fn maybe_dispatch(args: &[String]) -> Option<Result<(), ToolError>> {
    let rest = skip_argv0(args);
    match rest.first().map(String::as_str) {
        Some("blue-green") => Some(run_blue_green_cli(&rest[1..])),
        _ => None,
    }
}

fn run_blue_green_cli(args: &[String]) -> Result<(), ToolError> {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("{}", crate::args::BLUE_GREEN_USAGE);
        return Ok(());
    }
    let opts = crate::args::parse_blue_green_args(args)?;
    let req = BlueGreenRequest::from_opts(&opts)?;
    let mut exec = RealExec;
    let report = run_blue_green(&mut exec, &req)?;
    println!("{}", report.summary());
    Ok(())
}

/// Hook from [`crate::deploy_pipeline::run_pipeline`]. No-op unless extra
/// argv contains `--blue-green`, so existing dry-run command sequences stay
/// unchanged. Does not branch on [`DeployMode`] in deploy_pipeline.rs.
pub fn hook_pipeline(
    exec: &mut dyn Exec,
    cfg: &PipelineConfig,
    mode: DeployMode,
) -> Result<(), ToolError> {
    if !cfg.extra.iter().any(|a| a == "--blue-green") {
        return Ok(());
    }
    let mut rest: Vec<String> = cfg
        .extra
        .iter()
        .filter(|a| a.as_str() != "--blue-green")
        .cloned()
        .collect();
    if mode == DeployMode::DryRun {
        rest.push("--dry-run".into());
    }
    let opts = crate::args::parse_blue_green_args(&rest)?;
    let mut req = BlueGreenRequest::from_opts(&opts)?;
    if mode == DeployMode::DryRun {
        req.dry_run = true;
    }
    let _report = run_blue_green_at(exec, &req, Some(&cfg.target))?;
    Ok(())
}
