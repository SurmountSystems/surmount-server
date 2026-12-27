use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::args::{DeployOpts, Mode, USAGE, validate_secrets_kind};
use crate::error::ToolError;
use crate::keys::check_host_local;
use crate::local_on_target::{self, ExecHere, LOCAL_SHELL};
use crate::paths::{
    assert_safe_token, discover_repo_root, is_path_under_root, is_public_product_path, realpath_m,
    shell_quote,
};

const RSYNC_EXCLUDES: &[&str] = &[
    "--exclude",
    ".git/",
    "--exclude",
    "result",
    "--exclude",
    "result-*",
    "--exclude",
    "crates/target/",
    "--exclude",
    "target/",
    "--exclude",
    "vendor/",
    "--exclude",
    "host-local/",
    "--exclude",
    "**/host-local/",
    "--exclude",
    ".agents/",
    "--exclude",
    ".env",
    "--exclude",
    ".env.*",
    "--exclude",
    "*.pem",
    "--exclude",
    "*.agekey",
    "--exclude",
    "*.p12",
    "--exclude",
    "*.pfx",
    "--exclude",
    "id_ed25519",
    "--exclude",
    "id_rsa",
    "--exclude",
    "id_ecdsa",
    "--exclude",
    "id_dsa",
    "--exclude",
    "keys.txt",
    "--exclude",
    "secrets.yaml",
    "--exclude",
    "secrets.yml",
    "--exclude",
    "secrets/",
    "--exclude",
    "**/secrets.yaml",
    "--exclude",
    "**/secrets.yml",
];

const POST_SMOKE_TAIL: &str = r#"
deploy-host: post-switch smoke is automatic (generation + units + loopback /health).
Optional deeper checks (operator):
  # When public HTTPS is live:
  #   SURMOUNT_E2E_HOST=1 SURMOUNT_E2E_BASE_URL=https://... just e2e-host
  # DNS / TLS / mail ports:
  #   nix run .#surmount-domain-audit -- --help
  # Re-run smoke only:
  #   ssh -- <target> surmount-deploy-host-post-switch-smoke

If switch hangs on "reloading user units for root":
  Prefer a second SSH session before risky switches. See
  docs/deploy-host-local.md (activation reliability) and docs/OPS.md.
  Verify generation + units with post-switch smoke after recovery.
"#;

pub fn run<I, S>(args: I) -> Result<(), ToolError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let owned: Vec<String> = args.into_iter().map(|s| s.as_ref().to_string()).collect();
    if let Some(done) = crate::child_nix::maybe_dispatch(&owned) {
        return done;
    }
    if let Some(done) = crate::recipe_batch_01::dispatch(&owned) {
        return done;
    }
    if let Some(done) = crate::recipe_batch_02::dispatch(&owned) {
        return done;
    }
    if let Some(done) = crate::recipe_batch_03::dispatch(&owned) {
        return done;
    }
    if let Some(done) = crate::recipe_batch_04::dispatch(&owned) {
        return done;
    }
    if let Some(done) = crate::recipe_batch_05::dispatch(&owned) {
        return done;
    }
    if let Some(done) = crate::update_maintenance::maybe_dispatch(&owned) {
        return done;
    }
    if let Some(done) = crate::blue_green::maybe_dispatch(&owned) {
        return done;
    }
    if let Some(done) = crate::ha_bootstrap::maybe_dispatch(&owned) {
        return done.map_err(|e| ToolError {
            message: e.message,
            exit_code: e.exit_code,
        });
    }
    if let Some(done) = crate::production_disk::maybe_dispatch(&owned) {
        return done.map_err(|e| ToolError {
            message: e.message,
            exit_code: e.exit_code,
        });
    }
    match crate::args::parse_args(owned.iter().map(String::as_str))? {
        Mode::Help => {
            print!("{USAGE}");
            Ok(())
        }
        Mode::Run(opts) => run_deploy(opts),
    }
}

fn run_deploy(opts: DeployOpts) -> Result<(), ToolError> {
    let repo_root = discover_repo_root();
    let mut notes = io::stderr();

    if !opts.skip_host_local_check {
        let Some(hl) = opts.host_local.as_ref() else {
            return Err(ToolError::fail(
                "host-local required for safety checks: pass --host-local DIR or SURMOUNT_HOST_LOCAL_DIR (or --skip-host-local-check)",
            ));
        };
        check_host_local(hl, &mut notes)?;
    }

    let mut secrets_install_sh: Option<PathBuf> = None;
    let mut secrets_staging_canon: Option<PathBuf> = None;
    if opts.install_secrets {
        let Some(host_id) = opts.secrets_host_id.as_ref() else {
            return Err(ToolError::fail(
                "install-secrets requires --secrets-host-id ID or SURMOUNT_SECRETS_HOST_ID (logical host id for the install bridge; never a committed public IP)",
            ));
        };
        if host_id.starts_with('-') {
            return Err(ToolError::fail(format!(
                "secrets-host-id must not start with '-': option-shaped values are rejected (got {host_id})"
            )));
        }
        assert_safe_token("secrets-host-id", host_id)?;

        let src_count = usize::from(opts.secrets_staging.is_some())
            + usize::from(opts.secrets_from_secret_service);
        if src_count == 0 {
            return Err(ToolError::fail(
                "install-secrets requires a source: --secrets-staging DIR or --secrets-from-secret-service (or matching env). Default deploy does not auto-install secrets. See docs/SECRETS.md",
            ));
        }
        if src_count > 1 {
            return Err(ToolError::fail(
                "install-secrets: choose exactly one source (staging or secret-service), not both",
            ));
        }
        if let Some(stg) = opts.secrets_staging.as_ref() {
            if !stg.is_dir() {
                return Err(ToolError::fail(format!(
                    "secrets staging dir missing or not a directory: {}",
                    stg.display()
                )));
            }
            let canon = realpath_m(stg);
            if is_path_under_root(&repo_root, &canon) {
                return Err(ToolError::fail(format!(
                    "refuse: secrets staging must be outside the public git work tree ({}). Public rsync of the flake would copy staging payloads into the remote checkout. Use a private path outside the repo. See docs/SECRETS.md and docs/hygiene.md",
                    stg.display()
                )));
            }
            secrets_staging_canon = Some(canon);
        }
        for kind in &opts.secrets_require_kinds {
            validate_secrets_kind(kind)?;
        }
        let sh = resolve_secrets_install()?;
        secrets_install_sh = Some(sh);
    }

    let hl_rsync_flags: &[&str] = if opts.host_local_delete {
        &["-az", "--delete"]
    } else {
        &["-az"]
    };

    if let Some(dest) = opts.sync_host_local_into.as_ref() {
        if is_public_product_path(dest, &repo_root) {
            return Err(ToolError::fail(format!(
                "refuse: will not copy host-local into public product path ({}). Host-local stays off git (hosts/, secrets/). See docs/deploy-host-local.md and docs/hygiene.md",
                dest.display()
            )));
        }
        let Some(hl) = opts.host_local.as_ref() else {
            return Err(ToolError::fail(
                "--sync-host-local-into requires --host-local",
            ));
        };
        if opts.dry_run {
            println!(
                "deploy-host: dry-run: would rsync host-local -> {} (private destination; flags: {})",
                dest.display(),
                hl_rsync_flags.join(" ")
            );
        } else {
            fs::create_dir_all(dest)?;
            rsync_local(hl_rsync_flags, hl, dest)?;
            println!(
                "deploy-host: synced host-local to private destination {}",
                dest.display()
            );
        }
    }

    let hostname = local_on_target::current_hostname();
    let here = ExecHere {
        hostname: &hostname,
        euid: local_on_target::current_euid(),
    };
    if !opts.skip_sync
        && let Some(argv) = tree_rsync_argv(&repo_root, &opts.target, &opts.remote_dir, here)
    {
        ssh_run(
            &opts.target,
            &format!("mkdir -p {}", shell_quote(&opts.remote_dir)),
        )?;
        run_tree_rsync(
            &argv,
            local_on_target::rsync_invokes_ssh(&opts.target, here),
        )?;
    }

    if opts.host_local.is_some() && !opts.skip_host_local_check {
        let remote_hl = format!("{}/host-local", opts.remote_dir.trim_end_matches('/'));
        if let Some(hl) = opts.host_local.as_ref() {
            ssh_run(
                &opts.target,
                &format!("mkdir -p {}", shell_quote(&remote_hl)),
            )?;
            rsync_remote(hl_rsync_flags, &[], hl, &opts.target, &remote_hl)?;
        }
    } else if opts.skip_host_local_check {
        eprintln!(
            "deploy-host: note: --skip-host-local-check set: skipping host-local key checks and remote host-local rsync"
        );
    }

    if opts.install_secrets {
        let sh = secrets_install_sh.expect("checked above");
        let mut secrets_cmd: Vec<String> = vec![sh.to_string_lossy().into_owned()];
        if opts.dry_run {
            secrets_cmd.push("--dry-run".into());
        }
        if let Some(canon) = secrets_staging_canon.as_ref() {
            secrets_cmd.push("--from-staging".into());
            secrets_cmd.push(canon.to_string_lossy().into_owned());
        } else if let Some(stg) = opts.secrets_staging.as_ref() {
            secrets_cmd.push("--from-staging".into());
            secrets_cmd.push(stg.to_string_lossy().into_owned());
        }
        if opts.secrets_from_secret_service {
            secrets_cmd.push("--from-secret-service".into());
        }
        secrets_cmd.push("--host-id".into());
        secrets_cmd.push(opts.secrets_host_id.clone().unwrap());
        secrets_cmd.push("--target".into());
        secrets_cmd.push(opts.target.clone());
        for kind in &opts.secrets_require_kinds {
            secrets_cmd.push("--require-kind".into());
            secrets_cmd.push(kind.clone());
        }
        if opts.dry_run {
            print!("deploy-host: dry-run: would run secrets-install-host:");
            for a in &secrets_cmd {
                print!(" {}", shell_quote(a));
            }
            println!();
        } else {
            eprintln!(
                "deploy-host: running secrets-install-host (host-id={}; values not logged)",
                opts.secrets_host_id.as_deref().unwrap_or("")
            );
            // The bridge may already have written host secrets. Do not retry it.
            run_cmd(&secrets_cmd)?;
        }
    }

    let checkout = repo_root.to_string_lossy();
    let build_dir = local_on_target::nix_build_dir(&checkout, &opts.remote_dir, &opts.target, here);
    let rebuild_flake_ref = format!("path:{build_dir}#{}", opts.flake_attr);
    if opts.dry_run {
        // Build only. Do not switch, do not touch the system profile,
        // and do not run post-switch smoke.
        let build_remote_cmd = build_remote_command(&rebuild_flake_ref);
        let (finish, _build_stdout) = ssh_captured_bash_script(&opts.target, &build_remote_cmd);
        let build_rc = build_outcome(finish)?;
        nix_build_exit(build_rc)?;
        println!("deploy-host: nix build finished; the running generation was not switched");
        let _ = io::stdout().flush();
        return Ok(());
    }

    let rebuild_remote_cmd = switch_remote_command(&rebuild_flake_ref);
    let smoke_name = smoke_remote_name();
    let smoke_remote_cmd = smoke_remote_command(&smoke_name);

    // One switch attempt. A drop after this starts may have changed the host.
    // Capture stdout so the built-generation line can be read, and copy
    // both streams through so a non-zero rebuild's own error stays visible.
    let (finish, rebuild_stdout) = ssh_captured_bash_script(&opts.target, &rebuild_remote_cmd);
    let built_generation = parse_built_generation(&rebuild_stdout);
    if let RemoteFinish::Connection { code } = &finish {
        eprintln!("deploy-host: nix build exit={}", ssh_status_label(*code));
    }
    let rebuild_rc = switch_outcome(finish)?;
    eprintln!("deploy-host: nix build exit={rebuild_rc}");
    eprintln!(
        "deploy-host: running post-switch smoke on {} (after a finished rebuild)",
        opts.target
    );
    let smoke_rc = match retry_remote(&format!("post-switch smoke ssh -- {}", opts.target), || {
        ssh_finish(&opts.target, &smoke_remote_cmd)
    }) {
        Ok(code) => code,
        Err(err) => {
            return Err(ToolError::fail(format!(
                "{err}; not starting a second switch"
            )));
        }
    };
    eprintln!("deploy-host: post-switch smoke exit={smoke_rc}");

    print!("{POST_SMOKE_TAIL}");
    let _ = io::stdout().flush();
    if rebuild_rc != 0 && smoke_rc != 0 {
        return Err(ToolError::fail(format!(
            "nix build failed (exit {rebuild_rc}) and post-switch smoke failed (exit {smoke_rc})"
        )));
    }
    if rebuild_rc != 0 {
        // Smoke 0 is not a successful deploy. A non-zero switch, including
        // switch-to-configuration exit 4 when a unit failed, fails this
        // process even if the booted generation matches and smoke exits 0.
        let mut detail =
            format!("nix build failed (exit {rebuild_rc}); post-switch smoke exit={smoke_rc}");
        if smoke_rc == 0
            && let Some(built_n) = built_generation
            && read_profile_generation(&opts.target) == Some(built_n)
        {
            detail.push_str(&format!(
                "; generation {built_n} is the generation the switch built"
            ));
        }
        detail.push_str(" (activation may still have applied; inspect host)");
        return Err(ToolError::fail(detail));
    }
    if smoke_rc != 0 {
        return Err(ToolError::fail(format!(
            "post-switch smoke failed (exit {smoke_rc}); units or /health not green"
        )));
    }
    Ok(())
}

fn smoke_remote_name() -> String {
    env::var("SURMOUNT_DEPLOY_SMOKE_BIN")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "surmount-deploy-host-post-switch-smoke".to_string())
}

/// sshd runs root's login shell on this argv. On surmount-1 that shell
/// is fish, and fish cannot parse `if ...; then ...; fi`. Call bash
/// explicitly. This is not `bash -s`. The switch script owns stdin.
fn smoke_remote_command(smoke: &str) -> String {
    format!(
        "{bash} -c \"if command -v {smoke} >/dev/null 2>&1; then {smoke}; else echo 'deploy-host: remote smoke missing (surmount-deploy-host-post-switch-smoke not on PATH after switch)' >&2; exit 1; fi\"",
        bash = REMOTE_BASH,
    )
}

fn resolve_secrets_install() -> Result<PathBuf, ToolError> {
    if let Ok(p) = env::var("SURMOUNT_DEPLOY_SECRETS_INSTALL")
        && !p.is_empty()
    {
        let pb = PathBuf::from(&p);
        if pb.is_file() {
            return Ok(pb);
        }
        return Err(ToolError::fail(format!(
            "secrets-install bridge missing: {p}"
        )));
    }
    if let Ok(p) = which("secrets-install-host") {
        return Ok(p);
    }
    if let Ok(p) = which("surmount-secrets-install-host") {
        return Ok(p);
    }
    Err(ToolError::fail(
        "secrets-install-host not on PATH. Install the crate (nix run .#secrets-install-host) or set SURMOUNT_DEPLOY_SECRETS_INSTALL. Default deploy does not auto-install secrets.",
    ))
}

fn which(name: &str) -> Result<PathBuf, ()> {
    if let Ok(paths) = env::var("PATH") {
        for dir in paths.split(':') {
            let p = Path::new(dir).join(name);
            if p.is_file() {
                return Ok(p);
            }
        }
    }
    Err(())
}

fn ssh_bin() -> String {
    env::var("SURMOUNT_DEPLOY_SSH")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            crate::tool_path::default_ssh_binary()
                .to_string_lossy()
                .into_owned()
        })
}

/// True when the operator asked for a root login (rebuild needs root, not nixbuilder).
fn target_user_is_root(target: &str) -> bool {
    local_on_target::target_user_is_root(target)
}

fn operator_ssh_identity(target: &str) -> Option<PathBuf> {
    if let Ok(p) = env::var("SURMOUNT_DEPLOY_SSH_IDENTITY")
        && !p.is_empty()
    {
        return Some(PathBuf::from(p));
    }
    if !target_user_is_root(target) {
        return None;
    }
    let home = env::var("HOME").ok()?;
    let id = PathBuf::from(home).join(".ssh/id_ed25519");
    if id.is_file() { Some(id) } else { None }
}

/// Keepalives for flaky laptop NAT, plus laptop key when target is root@...
/// Host `surmount-1` in ssh_config is IdentitiesOnly + nixbuilder; that key is
/// not root. Passing -i id_ed25519 lets ssh try the operator key without a
/// second Host alias.
fn ssh_extra_args(target: &str) -> Vec<String> {
    let mut v = vec![
        "-o".to_string(),
        "BatchMode=yes".to_string(),
        "-o".to_string(),
        "ServerAliveInterval=30".to_string(),
        "-o".to_string(),
        "ServerAliveCountMax=10".to_string(),
        "-o".to_string(),
        "TCPKeepAlive=yes".to_string(),
    ];
    if let Some(id) = operator_ssh_identity(target) {
        v.push("-i".to_string());
        v.push(id.to_string_lossy().into_owned());
    }
    v
}

fn ssh_rsh(target: &str) -> String {
    let mut parts = vec![ssh_bin()];
    parts.extend(ssh_extra_args(target));
    parts
        .into_iter()
        .map(|p| shell_quote(&p))
        .collect::<Vec<_>>()
        .join(" ")
}

/// OpenSSH client failure is 255. A remote command that finished uses its
/// own status, including 1. No code means the client died on a signal.
const SSH_ATTEMPTS: u32 = 3;

/// NixOS system bash. sshd runs root's login shell (`fish -c <remote argv>`).
/// A bare `name=value` in that argv is a fish syntax error before
/// the system build. The POSIX script stays on stdin of `bash -s`.
const REMOTE_BASH: &str = LOCAL_SHELL;

/// Remote argv fish can parse. The gccarch assignment is not in this argv.
fn posix_script_remote_argv() -> &'static [&'static str] {
    &[REMOTE_BASH, "-s"]
}

#[derive(Debug, PartialEq, Eq)]
enum RemoteFinish {
    Exited(i32),
    Connection { code: Option<i32> },
    Local(String),
}

fn classify_ssh_code(code: Option<i32>) -> RemoteFinish {
    match code {
        Some(255) | None => RemoteFinish::Connection { code },
        Some(other) => RemoteFinish::Exited(other),
    }
}

/// rsync passes ssh's 255 through. 10, 30, and 35 are socket and timeout exits.
fn classify_rsync_code(code: Option<i32>) -> RemoteFinish {
    match code {
        Some(10 | 30 | 35 | 255) | None => RemoteFinish::Connection { code },
        Some(other) => RemoteFinish::Exited(other),
    }
}

fn ssh_status_label(code: Option<i32>) -> String {
    match code {
        Some(code) => code.to_string(),
        None => "signal".to_string(),
    }
}

/// One remote build. Same gccarch bootstrap as `switch_remote_command`,
/// then `nix build` of the toplevel with `--no-link`. Does not switch
/// and does not read or write `/nix/var/nix/profiles/system`.
/// `--keep-going` is only on this build so one dry-run lists every
/// failure. The switch command does not use it.
fn daemon_job_show_lines() -> &'static str {
    r#"deploy_host_show_jobs=$(nix config show max-jobs 2>/dev/null || true)
deploy_host_show_cores=$(nix config show cores 2>/dev/null || true)
printf '%s\n' "deploy-host: nix config show max-jobs=$deploy_host_show_jobs cores=$deploy_host_show_cores""#
}

fn build_remote_command(flake_ref: &str) -> String {
    let (guard, nix_flake_ref) = crate::path_flake_staging::guard_and_flake_ref(flake_ref);
    let store = crate::paths::outer_vendor_store_uri();
    let bootstrap = crate::nix_store_flags::nix_store_on_config_show(
        &crate::nix_conf::gccarch_bootstrap_remote(),
        store.as_deref(),
    );
    let show =
        crate::nix_store_flags::nix_store_on_config_show(daemon_job_show_lines(), store.as_deref());
    let build = crate::nixos_rebuild_bin::build_line_in_store(&nix_flake_ref, store.as_deref());
    let tools = crate::tool_path::remote_tool_path_prefix();
    format!("{tools}{bootstrap}\n{show}\n{guard}{build}")
}

/// One remote switch. Prints `synthetic-built-generation:` after the rebuild.
/// Before that build, bootstrap `gccarch-x86-64-v3` on the running daemon
/// when `nix config show` system-features omits it. The bootstrap writes
/// `/run/surmount-nix.conf` and bind-mounts it. That bind does not survive
/// reboot. A new profile link (`system-N-link`) is the generation the switch
/// built. The same link name as before the switch is `unchanged`, not a
/// generation. The fake ssh matches `*nix build*` before `*readlink*`
/// and does not run this script; it prints the same generation line itself.
fn switch_remote_command(flake_ref: &str) -> String {
    let (guard, nix_flake_ref) = crate::path_flake_staging::guard_and_flake_ref(flake_ref);
    let bootstrap = crate::nix_conf::gccarch_bootstrap_remote();
    let show = daemon_job_show_lines();
    let rebuild = crate::nixos_rebuild_bin::switch_line(&nix_flake_ref);
    let switch = [
        "before=$(readlink /nix/var/nix/profiles/system 2>/dev/null || true)",
        // 32 matches surmount.remoteBuilder.maxJobs and buildCores.
        // cores 0 would use every online CPU. Do not pass cores 0.
        rebuild.as_str(),
        "rc=$?",
        "after=$(readlink /nix/var/nix/profiles/system 2>/dev/null || true)",
        "if [ -n \"$after\" ] && [ \"$after\" != \"$before\" ]; then printf '%s\\n' \"synthetic-built-generation: $after\"; else printf '%s\\n' \"synthetic-built-generation: unchanged\"; fi",
        "exit \"$rc\"",
    ]
    .join("; ");
    format!("{bootstrap}\n{show}\n{guard}{switch}")
}

/// Later readlink. The fake ssh prints the booted generation number for any
/// command whose last argument contains `readlink`. On the host this is the
/// profile link `system-N-link`, which switch updates. `/run/booted-system`
/// stays on the previous boot until reboot, so it is not that generation.
const PROFILE_GENERATION_REMOTE: &str = "readlink /nix/var/nix/profiles/system";

fn parse_generation_token(token: &str) -> Option<u64> {
    let token = token.trim();
    if token.is_empty() {
        return None;
    }
    if token.bytes().all(|b| b.is_ascii_digit()) {
        return token.parse::<u64>().ok().filter(|n| *n > 0);
    }
    let name = token.rsplit('/').next().unwrap_or(token);
    let rest = name.strip_prefix("system-")?;
    let num = rest.strip_suffix("-link")?;
    if num.is_empty() || !num.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    num.parse::<u64>().ok().filter(|n| *n > 0)
}

fn parse_generation_text(text: &str) -> Option<u64> {
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        return parse_generation_token(line);
    }
    None
}

fn parse_built_generation(stdout: &str) -> Option<u64> {
    for line in stdout.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("synthetic-built-generation:") else {
            continue;
        };
        return parse_generation_token(rest);
    }
    None
}

fn read_tee(mut src: impl Read, mut sink: impl Write) -> Vec<u8> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        match src.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                let _ = sink.write_all(&chunk[..n]);
                let _ = sink.flush();
                buf.extend_from_slice(&chunk[..n]);
            }
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    buf
}

fn command_from_argv(argv: &[String]) -> Command {
    match argv.split_first() {
        Some((prog, rest)) if !prog.is_empty() => {
            let mut cmd = Command::new(prog);
            cmd.args(rest);
            cmd
        }
        // Empty argv is not an ssh client and is not a successful build.
        _ => {
            let mut cmd = Command::new(REMOTE_BASH);
            cmd.arg("-c").arg("exit 1");
            cmd
        }
    }
}

/// SSH client argv, unless this process is already root on `host`.
/// Vendor `--store` same-host dry-run also local-execs when
/// `/etc/hostname` is missing. That case does not spawn ssh.
/// Local-exec uses wrap `pkgs.bash` when `/run/current-system` dangles.
fn ssh_command_args(host: &str, remote_args: &[&str]) -> Command {
    let hostname = local_on_target::current_hostname();
    let here = ExecHere {
        hostname: &hostname,
        euid: local_on_target::current_euid(),
    };
    let checkout = discover_repo_root();
    let checkout_s = checkout.to_string_lossy();
    let local_exec = local_on_target::vendor_root_local_exec(host, here, &checkout_s);
    let extra = if local_exec {
        Vec::new()
    } else {
        ssh_extra_args(host)
    };
    let local_shell = if local_exec {
        crate::tool_path::default_bash_binary()
            .to_string_lossy()
            .into_owned()
    } else {
        REMOTE_BASH.to_string()
    };
    let argv = local_on_target::remote_exec_argv_for_checkout(
        &ssh_bin(),
        &extra,
        host,
        remote_args,
        &local_shell,
        here,
        &checkout_s,
    );
    command_from_argv(&argv)
}

fn ssh_command(host: &str, remote_cmd: &str) -> Command {
    ssh_command_args(host, &[remote_cmd])
}

/// `bash -s`. The caller writes the POSIX script to stdin. Fish never
/// sees `deploy_host_gccarch_feature=...`.
fn ssh_bash_stdin_command(host: &str) -> Command {
    ssh_command_args(host, posix_script_remote_argv())
}

/// Local exec of the ssh program. Retry only ETXTBSY (os error 26).
///
/// A shebang script the caller just closed can still be busy when exec
/// starts it. On the Nix builder that is the `fake-ssh` script this
/// crate's tests pass through `SURMOUNT_DEPLOY_SSH`. Each attempt is a
/// new `Command`. Any other spawn error returns on the first try. The
/// last ETXTBSY returns that error and is not a successful smoke. The
/// program did not start, so this is not a second remote switch.
fn retry_local_exec<T>(mut once: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    const ATTEMPTS: u32 = 5;
    for attempt in 0..ATTEMPTS {
        match once() {
            Ok(value) => return Ok(value),
            Err(err) if err.raw_os_error() == Some(26) && attempt + 1 < ATTEMPTS => {
                std::thread::sleep(std::time::Duration::from_millis(
                    20 * u64::from(attempt + 1),
                ));
            }
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::from_raw_os_error(26))
}

/// Run one SSH. Copy stdout and stderr through as they arrive so a long
/// rebuild stays visible, and return stdout for the generation line.
/// Stderr is not dropped.
fn collect_ssh_child(mut child: std::process::Child) -> (RemoteFinish, String) {
    let Some(stdout) = child.stdout.take() else {
        return (
            RemoteFinish::Local("ssh stdout missing".to_string()),
            String::new(),
        );
    };
    let Some(stderr) = child.stderr.take() else {
        return (
            RemoteFinish::Local("ssh stderr missing".to_string()),
            String::new(),
        );
    };
    let err_thread = std::thread::spawn(move || {
        let _ = read_tee(stderr, io::stderr());
    });
    let out_buf = read_tee(stdout, io::stdout());
    let _ = err_thread.join();
    let finish = match child.wait() {
        Ok(status) => classify_ssh_code(status.code()),
        Err(e) => RemoteFinish::Local(format!("ssh failed: {e}")),
    };
    (finish, String::from_utf8_lossy(&out_buf).into_owned())
}

fn ssh_captured(host: &str, remote_cmd: &str) -> (RemoteFinish, String) {
    let child = match retry_local_exec(|| {
        let mut cmd = ssh_command(host, remote_cmd);
        cmd.stdin(Stdio::inherit())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cmd.spawn()
    }) {
        Ok(child) => child,
        Err(e) => {
            return (
                RemoteFinish::Local(format!("ssh failed: {e}")),
                String::new(),
            );
        }
    };
    collect_ssh_child(child)
}

/// Ship a POSIX script without putting `name=value` in the remote argv.
/// A remote exit is kept when the peer closes the pipe early.
fn ssh_captured_bash_script(host: &str, script: &str) -> (RemoteFinish, String) {
    let mut child = match retry_local_exec(|| {
        let mut cmd = ssh_bash_stdin_command(host);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cmd.spawn()
    }) {
        Ok(child) => child,
        Err(e) => {
            return (
                RemoteFinish::Local(format!("ssh failed: {e}")),
                String::new(),
            );
        }
    };
    let Some(mut stdin) = child.stdin.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return (
            RemoteFinish::Local("ssh stdin missing".to_string()),
            String::new(),
        );
    };
    let payload = script.to_string();
    let writer = std::thread::spawn(move || {
        let result = stdin.write_all(payload.as_bytes());
        drop(stdin);
        result
    });
    let (finish, out) = collect_ssh_child(child);
    match writer.join() {
        Ok(Ok(())) => (finish, out),
        Ok(Err(e)) => match finish {
            RemoteFinish::Exited(_) => (finish, out),
            _ => (
                RemoteFinish::Local(format!("ssh stdin write failed: {e}")),
                out,
            ),
        },
        Err(_) => (
            RemoteFinish::Local("ssh stdin write thread failed".to_string()),
            out,
        ),
    }
}

fn read_profile_generation(host: &str) -> Option<u64> {
    let (finish, text) = ssh_captured(host, PROFILE_GENERATION_REMOTE);
    match finish {
        RemoteFinish::Exited(0) => parse_generation_text(&text),
        _ => None,
    }
}

fn ssh_finish(host: &str, remote_cmd: &str) -> RemoteFinish {
    match retry_local_exec(|| ssh_command(host, remote_cmd).status()) {
        Ok(status) => classify_ssh_code(status.code()),
        Err(e) => RemoteFinish::Local(format!("ssh failed: {e}")),
    }
}

/// Retry a connection drop. A finished remote status, including exit 1, returns immediately.
fn retry_remote<F>(what: &str, mut once: F) -> Result<i32, ToolError>
where
    F: FnMut() -> RemoteFinish,
{
    let mut last = RemoteFinish::Connection { code: None };
    for attempt in 1..=SSH_ATTEMPTS {
        match once() {
            RemoteFinish::Exited(code) => return Ok(code),
            RemoteFinish::Local(msg) => return Err(ToolError::fail(msg)),
            finish @ RemoteFinish::Connection { .. } => {
                last = finish;
                if attempt == SSH_ATTEMPTS {
                    break;
                }
                eprintln!(
                    "deploy-host: connection failed (attempt {attempt} of {SSH_ATTEMPTS}); retrying {what}"
                );
            }
        }
    }
    let shown = match &last {
        RemoteFinish::Connection { code } => ssh_status_label(*code),
        _ => "signal".to_string(),
    };
    Err(ToolError::fail(format!(
        "connection failed after {SSH_ATTEMPTS} attempts: {what} exited {shown}"
    )))
}

/// A non-zero nix build stays an error. Exit 0 is the only success.
/// This does not switch the running generation.
pub fn nix_build_exit(code: i32) -> Result<(), ToolError> {
    if code == 0 {
        Ok(())
    } else {
        Err(ToolError::fail(format!(
            "nix build failed (exit {code}); the running generation was not switched"
        )))
    }
}

/// The build is one attempt. It must not fall through into a switch.
fn build_outcome(finish: RemoteFinish) -> Result<i32, ToolError> {
    match finish {
        RemoteFinish::Exited(code) => Ok(code),
        RemoteFinish::Connection { code } => {
            let shown = ssh_status_label(code);
            Err(ToolError::fail(format!(
                "connection failed during nix build (ssh status {shown}); not switching the running generation"
            )))
        }
        RemoteFinish::Local(msg) => Err(ToolError::fail(format!(
            "connection failed during nix build ({msg}); not switching the running generation"
        ))),
    }
}

/// The switch is one attempt. Never call this in a retry loop.
fn switch_outcome(finish: RemoteFinish) -> Result<i32, ToolError> {
    match finish {
        RemoteFinish::Exited(code) => Ok(code),
        RemoteFinish::Connection { code } => {
            let shown = ssh_status_label(code);
            Err(ToolError::fail(format!(
                "connection failed during nix build (ssh status {shown}); not starting a second switch"
            )))
        }
        RemoteFinish::Local(msg) => Err(ToolError::fail(format!(
            "connection failed during nix build ({msg}); not starting a second switch"
        ))),
    }
}

fn ssh_run(host: &str, remote_cmd: &str) -> Result<(), ToolError> {
    let code = retry_remote(&format!("ssh -- {host}"), || ssh_finish(host, remote_cmd))?;
    if code == 0 {
        Ok(())
    } else {
        Err(ToolError::fail(format!("ssh -- {host} exited {code}")))
    }
}

/// Public-tree rsync argv. `None` means the checkout stays where it is.
///
/// `rsync_remote` used to build a copy of `/mnt/hdd/projects/server/`
/// onto `/root/surmount-server` or `root@surmount-1:/root/surmount-server/`.
/// This function is that builder. The same-host checkout returns `None`.
/// A push from another host still returns an argv, and that argv
/// excludes `vendor/`.
pub fn tree_rsync_argv(
    checkout: &Path,
    target: &str,
    remote_dir: &str,
    here: ExecHere<'_>,
) -> Option<Vec<String>> {
    let checkout_s = checkout.to_string_lossy();
    if local_on_target::same_host_checkout_skips_tree_copy(&checkout_s, target, here) {
        return None;
    }
    let src_s = format!("{}/", checkout_s.trim().trim_end_matches('/'));
    let dest_s = local_on_target::rsync_dest(target, remote_dir, here);
    let mut argv = Vec::with_capacity(8 + RSYNC_EXCLUDES.len());
    argv.push("rsync".to_string());
    if local_on_target::rsync_invokes_ssh(target, here) {
        argv.push("-e".to_string());
        argv.push(ssh_rsh(target));
    }
    argv.push("-az".to_string());
    argv.push("--delete".to_string());
    argv.extend(RSYNC_EXCLUDES.iter().map(|s| (*s).to_string()));
    argv.push(src_s);
    argv.push(dest_s);
    Some(argv)
}

fn spawn_rsync_status(argv: &[String]) -> io::Result<std::process::ExitStatus> {
    let mut cmd = Command::new(&argv[0]);
    if argv.len() > 1 {
        cmd.args(&argv[1..]);
    }
    cmd.status()
}

fn run_tree_rsync(argv: &[String], via_ssh: bool) -> Result<(), ToolError> {
    if argv.first().map(String::as_str) != Some("rsync") {
        return Err(ToolError::fail("tree rsync argv must start with rsync"));
    }
    if !via_ssh {
        let dest = argv.last().map(String::as_str).unwrap_or("");
        let trimmed = dest.trim_end_matches('/');
        let dest_path = Path::new(trimmed);
        if !dest_path.is_absolute() {
            return Err(ToolError::fail(
                "refusing local rsync: remote dir is not an absolute path",
            ));
        }
        fs::create_dir_all(dest_path)?;
        let st = retry_local_exec(|| spawn_rsync_status(argv))
            .map_err(|e| ToolError::fail(format!("rsync failed: {e}")))?;
        if st.success() {
            Ok(())
        } else {
            Err(ToolError::fail("rsync exited non-zero"))
        }
    } else {
        let code = retry_remote("rsync", || {
            match retry_local_exec(|| spawn_rsync_status(argv)) {
                Ok(status) => classify_rsync_code(status.code()),
                Err(e) => RemoteFinish::Local(format!("rsync failed: {e}")),
            }
        })?;
        if code == 0 {
            Ok(())
        } else {
            Err(ToolError::fail(format!("rsync exited {code}")))
        }
    }
}

fn rsync_local(flags: &[&str], src: &Path, dest: &Path) -> Result<(), ToolError> {
    rsync_paths(flags, &[], src, dest)
}

fn rsync_paths(flags: &[&str], extra: &[&str], src: &Path, dest: &Path) -> Result<(), ToolError> {
    let src_s = format!("{}/", src.display());
    let dest_s = format!("{}/", dest.display());
    // Same ETXTBSY cap as the fake-ssh exec. The dry-run rsync is a
    // script the test just closed. status() is the spawn.
    let st = retry_local_exec(|| {
        let mut cmd = Command::new("rsync");
        cmd.args(flags).args(extra).arg(&src_s).arg(&dest_s);
        cmd.status()
    })
    .map_err(|e| ToolError::fail(format!("rsync failed: {e}")))?;
    if st.success() {
        Ok(())
    } else {
        Err(ToolError::fail("rsync exited non-zero"))
    }
}

fn rsync_remote(
    flags: &[&str],
    extra: &[&str],
    src: &Path,
    target: &str,
    remote_dir: &str,
) -> Result<(), ToolError> {
    let hostname = local_on_target::current_hostname();
    let here = ExecHere {
        hostname: &hostname,
        euid: local_on_target::current_euid(),
    };
    let checkout = discover_repo_root();
    let checkout_s = checkout.to_string_lossy();
    if local_on_target::same_host_checkout_skips_tree_copy(&src.to_string_lossy(), target, here) {
        // Checkout is already the build directory on this host.
        // Do not rsync it onto remote_dir, and do not copy vendor/.
        return Ok(());
    }
    let local_exec = local_on_target::vendor_root_local_exec(target, here, &checkout_s);
    if local_exec || !local_on_target::rsync_invokes_ssh(target, here) {
        // Vendor chroot can hide `/etc/hostname`, so rsync_dest would
        // still use ssh syntax. Local dest is the remote dir itself.
        let dest_s = format!("{}/", remote_dir.trim_end_matches('/'));
        // trim_end_matches('/') turns "/" into empty. Do not rsync onto cwd.
        let trimmed = dest_s.trim_end_matches('/');
        let dest = Path::new(trimmed);
        if !dest.is_absolute() {
            return Err(ToolError::fail(
                "refusing local rsync: remote dir is not an absolute path",
            ));
        }
        fs::create_dir_all(dest)?;
        return rsync_paths(flags, extra, src, dest);
    }
    let src_s = format!("{}/", src.display());
    let dest_s = local_on_target::rsync_dest(target, remote_dir, here);
    let code = retry_remote("rsync", || {
        match retry_local_exec(|| {
            let mut cmd = Command::new("rsync");
            cmd.arg("-e").arg(ssh_rsh(target));
            cmd.args(flags).args(extra).arg(&src_s).arg(&dest_s);
            cmd.status()
        }) {
            Ok(status) => classify_rsync_code(status.code()),
            Err(e) => RemoteFinish::Local(format!("rsync failed: {e}")),
        }
    })?;
    if code == 0 {
        Ok(())
    } else {
        Err(ToolError::fail(format!("rsync exited {code}")))
    }
}

fn run_cmd(argv: &[String]) -> Result<(), ToolError> {
    if argv.is_empty() {
        return Err(ToolError::fail("empty command"));
    }
    let mut c = Command::new(&argv[0]);
    if argv.len() > 1 {
        c.args(&argv[1..]);
    }
    c.stdin(Stdio::inherit());
    let st = c
        .status()
        .map_err(|e| ToolError::fail(format!("failed to start {}: {e}", argv[0])))?;
    if st.success() {
        Ok(())
    } else {
        Err(ToolError::fail(format!(
            "{} exited {}",
            argv[0],
            st.code().unwrap_or(1)
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_rsync_skips_workspace_cargo_target() {
        let mut patterns = Vec::new();
        let mut flags = RSYNC_EXCLUDES.iter();
        while let Some(flag) = flags.next() {
            assert_eq!(*flag, "--exclude");
            patterns.push(*flags.next().expect("exclude pattern"));
        }
        assert!(
            patterns.contains(&"target/"),
            "workspace cargo target must stay off the wire: {patterns:?}"
        );
        assert!(
            patterns.contains(&"crates/target/"),
            "crate cargo target must stay off the wire: {patterns:?}"
        );
        assert!(
            patterns.contains(&"vendor/"),
            "vendor must stay off the wire: {patterns:?}"
        );
    }

    #[test]
    fn root_at_host_is_root_user() {
        assert!(target_user_is_root("root@surmount-1"));
        assert!(target_user_is_root("root"));
        assert!(!target_user_is_root("surmount-1"));
        assert!(!target_user_is_root("nixbuilder@surmount-1"));
    }

    #[test]
    fn extra_args_include_keepalives() {
        let a = ssh_extra_args("example.test");
        let joined = a.join(" ");
        assert!(joined.contains("ServerAliveInterval=30"), "{joined}");
        assert!(joined.contains("ServerAliveCountMax=10"), "{joined}");
        assert!(joined.contains("TCPKeepAlive=yes"), "{joined}");
        assert!(joined.contains("BatchMode=yes"), "{joined}");
    }

    #[test]
    fn ssh_255_is_connection_and_remote_exit_is_not() {
        assert_eq!(
            classify_ssh_code(Some(255)),
            RemoteFinish::Connection { code: Some(255) }
        );
        assert_eq!(
            classify_ssh_code(None),
            RemoteFinish::Connection { code: None }
        );
        assert_eq!(classify_ssh_code(Some(0)), RemoteFinish::Exited(0));
        assert_eq!(classify_ssh_code(Some(1)), RemoteFinish::Exited(1));
    }

    #[test]
    fn rsync_socket_codes_are_connection() {
        for code in [10, 30, 35, 255] {
            assert!(
                matches!(
                    classify_rsync_code(Some(code)),
                    RemoteFinish::Connection { .. }
                ),
                "{code}"
            );
        }
        assert_eq!(classify_rsync_code(Some(1)), RemoteFinish::Exited(1));
        assert_eq!(classify_rsync_code(Some(23)), RemoteFinish::Exited(23));
        assert_eq!(
            classify_rsync_code(None),
            RemoteFinish::Connection { code: None }
        );
    }

    #[test]
    fn retry_repeats_only_connection_failures() {
        let mut calls = 0;
        let err = retry_remote("ssh -- example.test", || {
            calls += 1;
            RemoteFinish::Connection { code: Some(255) }
        })
        .unwrap_err();
        assert_eq!(calls, 3);
        assert!(err.message.contains("connection failed"), "{}", err.message);
        assert!(err.exit_code != 0);

        calls = 0;
        let code = retry_remote("ssh -- example.test", || {
            calls += 1;
            RemoteFinish::Exited(1)
        })
        .unwrap();
        assert_eq!(code, 1);
        assert_eq!(calls, 1);

        calls = 0;
        let err = retry_remote("ssh -- example.test", || {
            calls += 1;
            RemoteFinish::Local("ssh failed: missing".into())
        })
        .unwrap_err();
        assert_eq!(calls, 1);
        assert!(
            !err.message.contains("connection failed"),
            "{}",
            err.message
        );
        assert!(err.message.contains("ssh failed"), "{}", err.message);
    }

    #[test]
    fn switch_drop_is_reported_once() {
        let err = switch_outcome(RemoteFinish::Connection { code: Some(255) }).unwrap_err();
        assert!(err.message.contains("connection failed"), "{}", err.message);
        assert!(
            err.message.contains("not starting a second switch"),
            "{}",
            err.message
        );
        assert!(err.message.contains("255"), "{}", err.message);
        assert_eq!(switch_outcome(RemoteFinish::Exited(1)).unwrap(), 1);
        assert_eq!(switch_outcome(RemoteFinish::Exited(0)).unwrap(), 0);
    }

    #[test]
    fn built_generation_line_ignores_unchanged() {
        assert_eq!(
            parse_built_generation("synthetic-built-generation: 67\n"),
            Some(67)
        );
        assert_eq!(
            parse_built_generation("synthetic-built-generation: unchanged\n"),
            None
        );
        assert_eq!(
            parse_built_generation("noise\nsynthetic-built-generation: system-66-link\n"),
            Some(66)
        );
        assert_eq!(
            parse_built_generation("synthetic-booted-generation: 67\n"),
            None
        );
        assert_eq!(parse_generation_text("67\n"), Some(67));
        assert_eq!(parse_generation_text("system-66-link\n"), Some(66));
        assert_eq!(parse_generation_text(""), None);
        assert_eq!(parse_generation_text("unchanged\n"), None);
    }

    /// Lines before the rebuild command. That command is the one
    /// `nix build`, not a second bootstrap command.
    fn text_before_rebuild_line(cmd: &str, rebuild_at: usize) -> &str {
        match cmd[..rebuild_at].rfind('\n') {
            Some(i) => &cmd[..i],
            None => "",
        }
    }

    #[test]
    fn generation_probe_is_not_a_second_switch() {
        assert!(!PROFILE_GENERATION_REMOTE.contains("nixos-rebuild"));
        assert!(!PROFILE_GENERATION_REMOTE.contains("post-switch-smoke"));
        assert!(PROFILE_GENERATION_REMOTE.contains("readlink"));
        let cmd = switch_remote_command("path:/tmp/repo#mail-vps");
        assert!(cmd.contains("nix build"));
        assert!(cmd.contains("exec result/bin/switch-to-configuration switch"));
        assert!(!cmd.contains("nixos-rebuild"), "{cmd}");
        assert!(!cmd.contains("python"), "{cmd}");
        assert!(cmd.contains("--option max-jobs 32"));
        assert!(cmd.contains("--option cores 32"));
        assert!(!cmd.contains("--keep-going"), "{cmd}");
        assert!(
            cmd.contains(
                "path:$surmount_path_flake_dir#nixosConfigurations.mail-vps.config.system.build.toplevel"
            )
        );
        assert!(cmd.contains("surmount_path_flake_dir=/tmp/repo"), "{cmd}");
        assert!(cmd.contains("--exclude vendor/"), "{cmd}");
        assert!(cmd.contains("/nix/var/nix/profiles/system"));
        assert!(cmd.contains("synthetic-built-generation:"));
        assert!(!cmd.contains("post-switch-smoke"));
        let rebuild_at = cmd
            .find("switch-to-configuration")
            .expect("system build command");
        let bootstrap = text_before_rebuild_line(&cmd, rebuild_at);
        assert!(
            bootstrap.contains("/run/surmount-nix.conf"),
            "bootstrap must run before the system build"
        );
        assert!(
            bootstrap.contains("gccarch-x86-64-v3"),
            "bootstrap must name the missing feature"
        );
        assert!(
            !bootstrap.contains("nixos-rebuild"),
            "bootstrap text must not add a second nixos-rebuild line for the fake ssh log"
        );
        assert!(
            !bootstrap.contains("nix build"),
            "bootstrap text must not add a second nix build"
        );
    }

    #[test]
    fn switch_bootstraps_gccarch_before_the_system_build() {
        let cmd = switch_remote_command("path:/tmp/repo#mail-vps");
        let rebuild_at = cmd.find("switch-to-configuration").expect("rebuild");
        assert!(cmd.find("/run/surmount-nix.conf").unwrap() < rebuild_at);
        assert!(cmd.find("mount --bind").unwrap() < rebuild_at);
        assert!(cmd.find("systemctl restart nix-daemon").unwrap() < rebuild_at);
        assert!(cmd.find("nix config show system-features").unwrap() < rebuild_at);
        assert!(!cmd.contains("nix config show extra-system-features"));
        assert!(cmd.contains("not starting the system build"));
    }

    #[test]
    fn dry_run_command_is_build_and_does_not_switch_or_touch_profile() {
        let cmd = build_remote_command("path:/tmp/repo#mail-vps");
        assert!(
            cmd.contains(
                "nice -n 19 nix build --extra-experimental-features 'nix-command flakes' --keep-going --no-link --print-out-paths --option max-jobs 32 --option cores 32 path:$surmount_path_flake_dir#nixosConfigurations.mail-vps.config.system.build.toplevel"
            ),
            "{cmd}"
        );
        assert!(
            cmd.trim_end().ends_with(
                "path:$surmount_path_flake_dir#nixosConfigurations.mail-vps.config.system.build.toplevel"
            ),
            "{cmd}"
        );
        assert!(cmd.contains("surmount_path_flake_dir=/tmp/repo"), "{cmd}");
        assert!(cmd.contains("--exclude vendor/"), "{cmd}");
        assert!(!cmd.contains("rm -rf -- /mnt/hdd"), "{cmd}");
        assert!(!cmd.contains("nixos-rebuild"), "{cmd}");
        assert!(!cmd.contains("python"), "{cmd}");
        assert!(!cmd.contains("switch-to-configuration"), "{cmd}");
        assert!(!cmd.contains("/nix/var/nix/profiles/system"), "{cmd}");
        assert!(!cmd.contains("nix-env"), "{cmd}");
        assert!(!cmd.contains("nix-collect-garbage"), "{cmd}");
        assert!(!cmd.contains("--upgrade"), "{cmd}");
        assert!(!cmd.contains("post-switch-smoke"), "{cmd}");
        assert!(!cmd.contains("synthetic-built-generation:"), "{cmd}");
        let rebuild_at = cmd
            .find("nice -n 19 nix build")
            .expect("system build command");
        let bootstrap = text_before_rebuild_line(&cmd, rebuild_at);
        assert!(
            bootstrap.contains("/run/surmount-nix.conf"),
            "bootstrap must run before the system build"
        );
        assert!(
            bootstrap.contains("gccarch-x86-64-v3"),
            "bootstrap must name the missing feature"
        );
        assert!(
            !bootstrap.contains("nixos-rebuild"),
            "bootstrap text must not add a second nixos-rebuild line"
        );
        assert!(
            !bootstrap.contains("nix build"),
            "bootstrap text must not add a second nix build"
        );
        let switched = switch_remote_command("path:/tmp/repo#mail-vps");
        assert!(switched.contains("nix build"));
        assert!(switched.contains(
            "nice -n 19 nix build --extra-experimental-features 'nix-command flakes' --print-out-paths --option max-jobs 32 --option cores 32 path:$surmount_path_flake_dir#nixosConfigurations.mail-vps.config.system.build.toplevel --out-link result && nix-env -p /nix/var/nix/profiles/system --set \"$(readlink -f result)\" && (exec result/bin/switch-to-configuration switch)"
        ));
        assert!(
            switched.contains("surmount_path_flake_dir=/tmp/repo"),
            "{switched}"
        );
        assert!(switched.contains("--exclude vendor/"), "{switched}");
        assert!(!switched.contains("nixos-rebuild"), "{switched}");
        assert!(!switched.contains("--keep-going"), "{switched}");
        assert!(!switched.contains("--no-link"), "{switched}");
    }

    #[test]
    fn rebuild_command_does_not_name_nixos_rebuild_or_python() {
        let build = build_remote_command("path:/tmp/repo#mail-vps");
        let switched = switch_remote_command("path:/tmp/repo#mail-vps");
        for cmd in [&build, &switched] {
            assert!(cmd.contains("nix build"), "{cmd}");
            assert!(!cmd.contains("nixos-rebuild"), "{cmd}");
            assert!(!cmd.contains("python"), "{cmd}");
        }
        assert!(!build.contains("switch-to-configuration"), "{build}");
        assert!(
            switched.contains("exec result/bin/switch-to-configuration switch"),
            "{switched}"
        );
    }

    #[test]
    fn remote_argv_is_bash_s_and_the_assignment_stays_posix() {
        let argv = posix_script_remote_argv();
        assert_eq!(argv, ["/run/current-system/sw/bin/bash", "-s"]);
        let joined = argv.join(" ");
        assert!(
            !joined.contains('='),
            "fish must not see a bare assignment in the remote argv: {joined}"
        );
        assert!(
            !joined.contains("set deploy_host_gccarch_feature"),
            "{joined}"
        );
        let script = build_remote_command("path:/tmp/repo#mail-vps");
        assert!(
            script.contains("deploy_host_gccarch_feature=gccarch-x86-64-v3"),
            "the POSIX assignment stays inside the bash script"
        );
        assert!(
            !script.contains("set deploy_host_gccarch_feature"),
            "do not rewrite the assignment as fish set"
        );
        let switched = switch_remote_command("path:/tmp/repo#mail-vps");
        assert!(switched.contains("deploy_host_gccarch_feature=gccarch-x86-64-v3"));
        assert!(!switched.contains("set deploy_host_gccarch_feature"));
    }
}
