//! Child nix, nix-instantiate, ssh, and deploy-rs-switch argv0 dispatch.
//!
//! Frozen `SURMOUNT_FROZEN_SSH`, vendor `store_args`, `--checksigs`.
//! Never `require-sigs` false. Never wrap-authored `--no-check-sigs`.
//! Sign is on horizon, not `/root/keys`.

use std::env;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::ToolError;
use crate::nix_conf::{client_jobs, detect_gccarch_host, extra_system_features};

const LIVE_SSH: &str = "/run/current-system/sw/bin/ssh";
const VENDOR_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const NO_CHECK_SIGS: &str = "--no-check-sigs";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChildArgv0 {
    Nix,
    NixInstantiate,
    Ssh,
    DeployRsSwitch,
}

pub(crate) fn maybe_dispatch(args: &[String]) -> Option<Result<(), ToolError>> {
    match classify_argv0(args)? {
        ChildArgv0::Nix => Some(run_child_nix(&args[1..])),
        ChildArgv0::NixInstantiate => Some(run_child_nix_instantiate(&args[1..])),
        ChildArgv0::Ssh => Some(run_child_ssh(&args[1..])),
        ChildArgv0::DeployRsSwitch => Some(run_deploy_rs_switch(&args[1..])),
    }
}

pub(crate) fn classify_argv0(args: &[String]) -> Option<ChildArgv0> {
    let argv0 = file_name(args.first()?);
    match argv0.as_str() {
        "nix" => Some(ChildArgv0::Nix),
        "nix-instantiate" => Some(ChildArgv0::NixInstantiate),
        "ssh" => Some(ChildArgv0::Ssh),
        "deploy-rs-switch" => Some(ChildArgv0::DeployRsSwitch),
        _ => None,
    }
}

fn file_name(arg: &str) -> String {
    Path::new(arg)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(arg)
        .to_string()
}

fn strip_no_check_sigs(args: &[String]) -> Vec<String> {
    args.iter()
        .filter(|a| a.as_str() != NO_CHECK_SIGS)
        .cloned()
        .collect()
}

/// Bound vendor `--store` uses vendor state. Unbound uses the extra store.
pub(crate) fn store_args_for(nix_store: &str, extra: &str, extra_nix: &str) -> Vec<String> {
    if stores_are_bound(nix_store, extra_nix) {
        vec![
            "--store".into(),
            format!("local?store=/nix/store&state={extra}/nix/var/nix"),
        ]
    } else {
        vec!["--store".into(), extra.to_string()]
    }
}

fn stores_are_bound(a: &str, b: &str) -> bool {
    let Ok(ma) = fs::metadata(a) else {
        return false;
    };
    let Ok(mb) = fs::metadata(b) else {
        return false;
    };
    ma.dev() == mb.dev() && ma.ino() == mb.ino()
}

fn vendor_store() -> String {
    env::var("SURMOUNT_VENDOR_STORE").unwrap_or_else(|_| VENDOR_STORE.to_string())
}

fn vendor_nix_store(extra: &str) -> String {
    env::var("SURMOUNT_VENDOR_NIX_STORE").unwrap_or_else(|_| format!("{extra}/nix/store"))
}

fn live_store_args() -> Vec<String> {
    let extra = vendor_store();
    let extra_nix = vendor_nix_store(&extra);
    store_args_for("/nix/store", &extra, &extra_nix)
}

pub(crate) fn host_aware_nix_options() -> Vec<String> {
    let host = detect_gccarch_host();
    let jobs = client_jobs(host);
    let features = extra_system_features(host);
    vec![
        "--option".into(),
        "builders".into(),
        String::new(),
        "--option".into(),
        "max-jobs".into(),
        jobs.to_string(),
        "--option".into(),
        "cores".into(),
        jobs.to_string(),
        "--option".into(),
        "extra-system-features".into(),
        features.to_string(),
    ]
}

fn nix_bin() -> PathBuf {
    crate::tool_path::resolve_tool("nix")
}

fn nix_instantiate_bin() -> PathBuf {
    let nix = nix_bin();
    if let Some(dir) = nix.parent() {
        let cand = dir.join("nix-instantiate");
        if cand.is_file() {
            return cand;
        }
    }
    crate::tool_path::resolve_tool("nix-instantiate")
}

fn run_child_nix(args: &[String]) -> Result<(), ToolError> {
    let rest = strip_no_check_sigs(args);
    let mut cmd = Command::new(nix_bin());
    cmd.args(live_store_args());
    cmd.args(host_aware_nix_options());
    cmd.args(&rest);
    let err = cmd.exec();
    Err(ToolError::fail(format!("exec child nix failed: {err}")))
}

fn run_child_nix_instantiate(args: &[String]) -> Result<(), ToolError> {
    let rest = strip_no_check_sigs(args);
    let mut cmd = Command::new(nix_instantiate_bin());
    cmd.args(live_store_args());
    cmd.args(host_aware_nix_options());
    cmd.args(&rest);
    let err = cmd.exec();
    Err(ToolError::fail(format!(
        "exec child nix-instantiate failed: {err}"
    )))
}

fn frozen_ssh() -> Result<PathBuf, ToolError> {
    if let Ok(p) = env::var("SURMOUNT_FROZEN_SSH") {
        let path = PathBuf::from(&p);
        if path.is_file() {
            return Ok(path);
        }
    }
    let live = env::var("SURMOUNT_LIVE_SSH").unwrap_or_else(|_| LIVE_SSH.to_string());
    fs::canonicalize(&live).map_err(|err| {
        ToolError::fail(format!(
            "frozen ssh: readlink -f of {live} failed: {err}; unique remaining Could not find executable 'ssh'"
        ))
    })
}

fn run_child_ssh(args: &[String]) -> Result<(), ToolError> {
    let frozen = frozen_ssh()?;
    let mut cmd = Command::new(&frozen);
    cmd.env("SURMOUNT_FROZEN_SSH", &frozen);
    cmd.args(args);
    let err = cmd.exec();
    Err(ToolError::fail(format!(
        "exec frozen ssh {} failed: {err}",
        frozen.display()
    )))
}

/// Stage the leftover `.#deploy-rs-switch` path: flake once, before either
/// `--dry-activate` or the real deploy exec. Host-local defaults to
/// `SURMOUNT_HOST_LOCAL_DEFAULT` and is overridable via `SURMOUNT_HOST_LOCAL_DIR`.
fn stage_leftover_path_flake() -> Result<(), ToolError> {
    let checkout = env::var("SURMOUNT_VENDOR_CHECKOUT")
        .unwrap_or_else(|_| crate::deploy_pipeline::VENDOR_CHECKOUT.to_string());
    let staging = env::var("SURMOUNT_PATH_FLAKE_STAGING")
        .unwrap_or_else(|_| "/root/surmount-path-flake".to_string());
    let host_local = env::var("SURMOUNT_HOST_LOCAL_DIR")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            env::var("SURMOUNT_HOST_LOCAL_DEFAULT")
                .ok()
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| "/root/surmount-server/host-local".to_string());
    let excludes = env::var("SURMOUNT_PATH_FLAKE_EXCLUDES")
        .unwrap_or_else(|_| format!("{checkout}/nix/path-flake-rsync-excludes.txt"));
    crate::deploy_pipeline::stage_path_flake(
        Path::new(&checkout),
        Path::new(&staging),
        Path::new(&host_local),
        Path::new(&excludes),
    )
}

fn run_deploy_rs_switch(args: &[String]) -> Result<(), ToolError> {
    stage_leftover_path_flake()?;
    let frozen = frozen_ssh()?;
    let bin = env::var("SURMOUNT_DEPLOY_RS_BIN").unwrap_or_else(|_| "deploy".to_string());
    let node = env::var("SURMOUNT_DEPLOY_RS_NODE")
        .unwrap_or_else(|_| "path:/root/surmount-path-flake#mail-vps".to_string());
    let mut cmd = Command::new(&bin);
    cmd.env("SURMOUNT_FROZEN_SSH", &frozen);
    cmd.arg("--skip-checks");
    cmd.arg("--checksigs");
    cmd.arg(&node);
    let dry = args
        .iter()
        .any(|a| a == "--dry-run" || a == "--dry-activate")
        || env::var("SURMOUNT_DEPLOY_RS_DRY_ACTIVATE").ok().as_deref() == Some("1");
    if dry {
        cmd.arg("--dry-activate");
    }
    cmd.args(
        args.iter()
            .filter(|a| a.as_str() != "--dry-run" && a.as_str() != "--dry-activate"),
    );
    let err = cmd.exec();
    Err(ToolError::fail(format!(
        "exec deploy-rs-switch failed: {err}"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nix_conf::{DEST_CLIENT_JOBS, MAIL_VPS_JOBS, client_jobs, extra_system_features};
    use crate::nix_conf::{GCCARCH_X86_64_V3, GCCARCH_X86_64_V4, GccarchHost};

    #[test]
    fn argv0_classifies_child_wrap_names() {
        assert_eq!(
            classify_argv0(&["/out/bin/nix".into()]),
            Some(ChildArgv0::Nix)
        );
        assert_eq!(
            classify_argv0(&["nix-instantiate".into()]),
            Some(ChildArgv0::NixInstantiate)
        );
        assert_eq!(classify_argv0(&["ssh".into()]), Some(ChildArgv0::Ssh));
        assert_eq!(
            classify_argv0(&["deploy-rs-switch".into()]),
            Some(ChildArgv0::DeployRsSwitch)
        );
        assert_eq!(classify_argv0(&["surmount-deploy-host".into()]), None);
    }

    #[test]
    fn dest_client_options_are_zero_mail_stays_32() {
        assert_eq!(client_jobs(GccarchHost::Dest), DEST_CLIENT_JOBS);
        assert_eq!(client_jobs(GccarchHost::Dest), "0");
        assert_eq!(client_jobs(GccarchHost::MailVps), MAIL_VPS_JOBS);
        let dest = extra_system_features(GccarchHost::Dest);
        assert!(dest.contains(GCCARCH_X86_64_V3) && dest.contains(GCCARCH_X86_64_V4));
        let mail = extra_system_features(GccarchHost::MailVps);
        assert!(mail.contains(GCCARCH_X86_64_V3) && !mail.contains(GCCARCH_X86_64_V4));
    }

    #[test]
    fn store_args_bound_uses_vendor_state_unbound_uses_extra() {
        let bound = store_args_for("/nix/store", "/tmp/not-a-vendor-store", "/nix/store");
        assert_eq!(
            bound,
            vec![
                "--store".to_string(),
                "local?store=/nix/store&state=/tmp/not-a-vendor-store/nix/var/nix".to_string(),
            ]
        );
        let unbound = store_args_for(
            "/nix/store",
            "/no-such-vendor-store-l3c1",
            "/no-such-vendor-store-l3c1/nix/store",
        );
        assert_eq!(
            unbound,
            vec![
                "--store".to_string(),
                "/no-such-vendor-store-l3c1".to_string(),
            ]
        );
        assert!(
            unbound.iter().all(|a| a != "require-sigs" && a != "false"),
            "never require-sigs false: {unbound:?}"
        );
    }

    #[test]
    fn child_nix_drops_wrap_authored_no_check_sigs() {
        let got = strip_no_check_sigs(&[
            "copy".into(),
            "--to".into(),
            "ssh://root@surmount-1".into(),
            NO_CHECK_SIGS.into(),
        ]);
        assert!(!got.iter().any(|a| a == NO_CHECK_SIGS), "{got:?}");
        assert!(got.contains(&"copy".to_string()));
        assert!(got.contains(&"ssh://root@surmount-1".to_string()));
    }

    #[test]
    fn host_aware_options_never_use_mail_jobs_on_dest_blob() {
        let opts = host_aware_nix_options();
        assert!(
            !opts
                .windows(2)
                .any(|w| w[0] == "--option" && w[1] == "require-sigs"),
            "{opts:?}"
        );
        assert!(!opts.iter().any(|a| a == NO_CHECK_SIGS), "{opts:?}");
        let jobs_at = opts
            .windows(3)
            .find(|w| w[0] == "--option" && w[1] == "max-jobs")
            .expect("max-jobs");
        assert!(
            jobs_at[2] == DEST_CLIENT_JOBS || jobs_at[2] == MAIL_VPS_JOBS,
            "client max-jobs must be dest 0 or mail 32, never 80: {opts:?}"
        );
        assert_ne!(
            jobs_at[2], "80",
            "client jobs are not dest daemon 80: {opts:?}"
        );
    }

    #[test]
    fn deploy_app_stages_path_flake_once_before_checksigs_exec() {
        let src = include_str!("child_nix.rs");
        let start = src
            .find("fn run_deploy_rs_switch")
            .expect("run_deploy_rs_switch");
        let rest = &src[start..];
        let end = rest.find("\n#[cfg(test)]").unwrap_or(rest.len());
        let body = &rest[..end];
        assert_eq!(
            body.matches("stage_leftover_path_flake").count(),
            1,
            "path: flake staging must run exactly once before leftover deploy-rs exec"
        );
        let stage = body.find("stage_leftover_path_flake").expect("stage");
        let exec = body.find("cmd.exec()").expect("exec");
        assert!(
            stage < exec,
            "path: flake staging must run before every leftover deploy exec"
        );
        assert!(
            body.contains("--checksigs"),
            "leftover deploy-rs-switch must keep --checksigs"
        );
        assert!(
            !body.contains("/root/keys") && !body.contains("require-sigs"),
            "sign is on horizon, never require-sigs false"
        );
        assert!(
            body.contains("SURMOUNT_FROZEN_SSH"),
            "leftover deploy-rs-switch must pin frozen SURMOUNT_FROZEN_SSH for child ssh"
        );
        assert!(
            !body.contains("IdentityFile") && !body.contains("/root/.ssh/id_ed25519"),
            "already-root leftover wrap must not pass ssh IdentityFile"
        );
    }

    #[test]
    fn leftover_child_ssh_execs_frozen_env_without_identity_file() {
        let src = include_str!("child_nix.rs");
        let prod = src.split("#[cfg(test)]").next().unwrap_or(src);
        assert!(
            prod.contains("SURMOUNT_FROZEN_SSH") && prod.contains("fn run_child_ssh"),
            "child ssh must exec frozen SURMOUNT_FROZEN_SSH"
        );
        let start = prod.find("fn run_child_ssh").expect("run_child_ssh");
        let rest = &prod[start..];
        let end = rest.find("\nfn ").unwrap_or(rest.len());
        let body = &rest[..end];
        assert!(
            body.contains("SURMOUNT_FROZEN_SSH") && body.contains("frozen_ssh"),
            "child ssh must exec frozen SURMOUNT_FROZEN_SSH"
        );
        assert!(
            !body.contains("IdentityFile") && !body.contains("/root/.ssh/id_ed25519"),
            "already-root leftover child ssh must not pass IdentityFile; unique remaining no such identity: /root/.ssh/id_ed25519"
        );
        assert!(
            !prod.contains("pkgs.openssh"),
            "child ssh must not wrap pkgs.openssh"
        );
    }
}
