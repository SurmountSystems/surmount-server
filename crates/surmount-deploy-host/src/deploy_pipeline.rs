//! Rust building blocks for `just deploy` / `just deploy-dry-run` /
//! `just deploy-copy-rehearsal`: horizon HEAD -> vendor checkout sync,
//! live-disk vs live-DB copy rehearsal, and the deploy-rs argv.
//!
//! Every command goes through [`Exec`], so the whole flow is unit tested
//! with a scripted fake. Remote steps run `bash -s` over ssh with the
//! script on stdin: root's login shell never parses the script, and no
//! argument is re-split by ssh.

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;

use crate::cap_stream::cap_stream;
use crate::error::ToolError;

/// Vendor checkout on the deploy target. Git runs there as nixbuilder.
pub const VENDOR_CHECKOUT: &str = "/mnt/hdd/projects/server";
/// Vendor Nix store inside the vendor checkout.
pub const VENDOR_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
/// `--store` flag for the vendor store (literal so contracts can see it).
pub const VENDOR_STORE_FLAG: &str = "--store /mnt/hdd/projects/server/vendor/nix-store";

/// Default deploy target host.
pub const DEFAULT_HOST: &str = "surmount-1";

/// One command: program, argv, extra env, optional stdin, optional cwd.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Cmd {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
    pub stdin: Option<String>,
    pub dir: Option<PathBuf>,
}

impl Cmd {
    pub fn new(program: &str, args: &[&str]) -> Self {
        Self {
            program: program.to_string(),
            args: args.iter().map(|a| (*a).to_string()).collect(),
            ..Self::default()
        }
    }
}

/// Captured result of one command.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CmdOutput {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl CmdOutput {
    pub fn ok(stdout: &str) -> Self {
        Self {
            code: 0,
            stdout: stdout.to_string(),
            stderr: String::new(),
        }
    }
}

/// Runs commands. [`RealExec`] spawns processes; tests script a fake.
pub trait Exec {
    fn run(&mut self, cmd: &Cmd) -> Result<CmdOutput, ToolError>;

    /// Run with inherited stdout/stderr (long, interactive steps) and
    /// return the exit code. Fakes record it through [`Exec::run`].
    fn stream(&mut self, cmd: &Cmd) -> Result<i32, ToolError> {
        let out = self.run(cmd)?;
        eprint!("{}", out.stderr);
        Ok(out.code)
    }

    /// Capture stdout while streaming stderr live. Fakes that only
    /// implement [`Exec::run`] keep working.
    fn run_stream_stderr(&mut self, cmd: &Cmd) -> Result<CmdOutput, ToolError> {
        self.run(cmd)
    }
}

/// Spawns real processes. stderr is captured and echoed on failure.
pub struct RealExec;

impl Exec for RealExec {
    fn stream(&mut self, cmd: &Cmd) -> Result<i32, ToolError> {
        let mut c = Command::new(&cmd.program);
        c.args(&cmd.args).stdin(Stdio::null());
        for (k, v) in &cmd.env {
            c.env(k, v);
        }
        if let Some(dir) = &cmd.dir {
            c.current_dir(dir);
        }
        let status = c
            .status()
            .map_err(|e| ToolError::fail(format!("could not run {}: {e}", cmd.program)))?;
        Ok(status.code().unwrap_or(1))
    }

    fn run(&mut self, cmd: &Cmd) -> Result<CmdOutput, ToolError> {
        let mut c = Command::new(&cmd.program);
        c.args(&cmd.args);
        for (k, v) in &cmd.env {
            c.env(k, v);
        }
        if let Some(dir) = &cmd.dir {
            c.current_dir(dir);
        }
        c.stdin(if cmd.stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
        c.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = c
            .spawn()
            .map_err(|e| ToolError::fail(format!("could not run {}: {e}", cmd.program)))?;
        if let Some(input) = &cmd.stdin {
            use std::io::Write;
            let mut stdin = child
                .stdin
                .take()
                .ok_or_else(|| ToolError::fail("child stdin missing"))?;
            stdin.write_all(input.as_bytes())?;
        }
        let out = child.wait_with_output()?;
        Ok(CmdOutput {
            code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        })
    }

    fn run_stream_stderr(&mut self, cmd: &Cmd) -> Result<CmdOutput, ToolError> {
        run_stream_stderr_to(cmd, std::io::stderr())
    }
}

/// Capture stdout; copy child stderr onto `sink` while the child still runs.
fn run_stream_stderr_to<W>(cmd: &Cmd, mut sink: W) -> Result<CmdOutput, ToolError>
where
    W: Write + Send,
{
    let mut c = Command::new(&cmd.program);
    c.args(&cmd.args);
    for (k, v) in &cmd.env {
        c.env(k, v);
    }
    if let Some(dir) = &cmd.dir {
        c.current_dir(dir);
    }
    c.stdin(if cmd.stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    });
    c.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = c
        .spawn()
        .map_err(|e| ToolError::fail(format!("could not run {}: {e}", cmd.program)))?;
    if let Some(input) = &cmd.stdin {
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| ToolError::fail("child stdin missing"))?;
        stdin.write_all(input.as_bytes())?;
    }
    let mut stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| ToolError::fail("child stderr missing"))?;
    let mut stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| ToolError::fail("child stdout missing"))?;
    thread::scope(|s| {
        let reader = s.spawn(|| -> Result<Vec<u8>, ToolError> {
            let mut captured = Vec::new();
            let mut buf = [0u8; 8192];
            loop {
                match stderr_pipe.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        sink.write_all(&buf[..n])?;
                        sink.flush()?;
                        captured.extend_from_slice(&buf[..n]);
                    }
                    Err(e) => {
                        return Err(ToolError::fail(format!("deploy: stderr: {e}")));
                    }
                }
            }
            Ok(captured)
        });
        let mut stdout_bytes = Vec::new();
        stdout_pipe
            .read_to_end(&mut stdout_bytes)
            .map_err(|e| ToolError::fail(format!("deploy: stdout: {e}")))?;
        let status = child
            .wait()
            .map_err(|e| ToolError::fail(format!("deploy: wait: {e}")))?;
        let stderr_bytes = reader
            .join()
            .map_err(|_| ToolError::fail("deploy: stderr reader panicked"))??;
        Ok(CmdOutput {
            code: status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&stdout_bytes).into_owned(),
            stderr: cap_stream(&String::from_utf8_lossy(&stderr_bytes)),
        })
    })
}

pub use crate::bus_relay_key_preflight::activation_secrets_preflight_script;
pub use crate::bus_relay_key_preflight::bus_relay_key_preflight_script;
pub use crate::deploy_surmount_2::bootloader_preflight_script;
pub use crate::deploy_surmount_2::stage_surmount_2_path_flake_script;
pub use crate::deploy_surmount_2::unit_preflight_script;

/// Quote one word for bash (single quotes).
pub fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// Bash body that stages a 0700 path: flake. Horizon and the remote vendor
/// build run this via bash so Fake Exec can still no-op it.
pub fn stage_path_flake_script(
    checkout: &Path,
    staging: &Path,
    host_local: &Path,
    excludes: &Path,
) -> String {
    let mut s = String::new();
    s.push_str("set -eu\n");
    s.push_str("checkout=");
    s.push_str(&sh_quote(&checkout.to_string_lossy()));
    s.push('\n');
    s.push_str("staging=");
    s.push_str(&sh_quote(&staging.to_string_lossy()));
    s.push('\n');
    s.push_str("host_local=");
    s.push_str(&sh_quote(&host_local.to_string_lossy()));
    s.push('\n');
    s.push_str("excludes=");
    s.push_str(&sh_quote(&excludes.to_string_lossy()));
    s.push('\n');
    // Brace regex is not a format! placeholder.
    s.push_str(
        r#"if [ ! -d "$checkout" ]; then
  echo "vendor checkout is not a directory: $checkout" >&2
  exit 1
fi
if [ ! -r "$excludes" ]; then
  echo "rsync exclude list is not readable: $excludes" >&2
  exit 1
fi
if [ ! -d "$host_local" ]; then
  echo "host-local dir missing or not a directory: $host_local" >&2
  exit 1
fi
if [ ! -f "$host_local/authorized_keys" ]; then
  echo "lockout risk: no usable SSH authorized key under $host_local" >&2
  exit 1
fi
if ! grep -E -q '^(ssh-(ed25519|rsa)|ecdsa-sha2-nistp(256|384|521)|sk-ssh-ed25519@openssh.com|sk-ecdsa-sha2-nistp256@openssh.com) ' "$host_local/authorized_keys"; then
  echo "lockout risk: no usable SSH authorized key under $host_local" >&2
  exit 1
fi
umask 077
mkdir -p -- "$staging"
chmod 0700 -- "$staging"
rsync -a --no-owner --no-group --delete --delete-excluded \
  --exclude-from="$excludes" \
  --exclude /host-local/ \
  "$checkout"/ "$staging"/
chmod 0700 -- "$staging"
rm -rf -- "$staging/host-local"
cp -a --no-preserve=ownership "$host_local" "$staging/host-local"
for p in vendor .git target crates/target; do
  if [ -e "$staging/$p" ]; then
    echo "staged path: flake still contains $p" >&2
    exit 1
  fi
done
if find "$staging" -maxdepth 1 -name 'result*' -print -quit | grep -q .; then
  echo "staged path: flake still contains a result* leftover" >&2
  exit 1
fi
"#,
    );
    s
}

pub(crate) fn bash_stdin(script: &str) -> Cmd {
    Cmd {
        program: "bash".into(),
        args: vec!["-s".into()],
        stdin: Some(script.to_string()),
        ..Cmd::default()
    }
}

/// Stage a 0700 path: flake using rsync. Same contract as
/// [`stage_path_flake_script`]. Tests call this; the pipeline uses the bash
/// body through Exec so Fake tests stay on Exec.
pub fn stage_path_flake(
    checkout: &Path,
    staging: &Path,
    host_local: &Path,
    excludes: &Path,
) -> Result<(), ToolError> {
    if !checkout.is_dir() {
        return Err(ToolError::fail(format!(
            "vendor checkout is not a directory: {}",
            checkout.display()
        )));
    }
    if std::fs::File::open(excludes).is_err() {
        return Err(ToolError::fail(format!(
            "rsync exclude list is not readable: {}",
            excludes.display()
        )));
    }
    crate::keys::check_host_local(host_local, &mut std::io::stderr())?;

    std::fs::create_dir_all(staging)?;
    std::fs::set_permissions(staging, std::fs::Permissions::from_mode(0o700))?;

    let checkout_slash = format!("{}/", checkout.display());
    let staging_slash = format!("{}/", staging.display());
    let excludes_arg = format!("--exclude-from={}", excludes.display());
    let status = Command::new("rsync")
        .args([
            "-a",
            "--no-owner",
            "--no-group",
            "--delete",
            "--delete-excluded",
            excludes_arg.as_str(),
            "--exclude",
            "/host-local/",
            checkout_slash.as_str(),
            staging_slash.as_str(),
        ])
        .status()
        .map_err(|e| ToolError::fail(format!("could not run rsync: {e}")))?;
    if !status.success() {
        return Err(ToolError::fail(format!(
            "rsync failed (exit {})",
            status.code().unwrap_or(1)
        )));
    }
    std::fs::set_permissions(staging, std::fs::Permissions::from_mode(0o700))?;

    let staged_hl = staging.join("host-local");
    match std::fs::symlink_metadata(&staged_hl) {
        Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(&staged_hl)?,
        Ok(_) => std::fs::remove_file(&staged_hl)?,
        Err(_) => {}
    }
    let host_local_s = host_local
        .to_str()
        .ok_or_else(|| ToolError::fail("host-local path is not UTF-8"))?;
    let staged_hl_s = staged_hl
        .to_str()
        .ok_or_else(|| ToolError::fail("staged host-local path is not UTF-8"))?;
    let cp = Command::new("cp")
        .args(["-a", "--no-preserve=ownership", host_local_s, staged_hl_s])
        .status()
        .map_err(|e| ToolError::fail(format!("could not run cp: {e}")))?;
    if !cp.success() {
        return Err(ToolError::fail(format!(
            "cp host-local failed (exit {})",
            cp.code().unwrap_or(1)
        )));
    }

    for p in ["vendor", ".git", "target", "crates/target"] {
        if std::fs::symlink_metadata(staging.join(p)).is_ok() {
            return Err(ToolError::fail(format!(
                "staged path: flake still contains {p}"
            )));
        }
    }
    if let Ok(rd) = std::fs::read_dir(staging) {
        for ent in rd.flatten() {
            let name = ent.file_name();
            if name.to_string_lossy().starts_with("result") {
                return Err(ToolError::fail(
                    "staged path: flake still contains a result* leftover",
                ));
            }
        }
    }
    Ok(())
}

/// The deploy target and how to reach it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub host: String,
    pub ssh_key: PathBuf,
}

impl Target {
    pub fn new(host: &str, ssh_key: &Path) -> Result<Self, ToolError> {
        let plain = !host.is_empty()
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
            && !host.starts_with(['-', '.']);
        if !plain {
            return Err(ToolError::fail(format!(
                "deploy: host must be a plain host name: {host:?}"
            )));
        }
        Ok(Self {
            host: host.to_string(),
            ssh_key: ssh_key.to_path_buf(),
        })
    }

    pub fn root(&self) -> String {
        format!("root@{}", self.host)
    }

    /// ssh options shared by ssh, scp, rsync -e and NIX_SSHOPTS.
    pub fn ssh_opts(&self) -> Vec<String> {
        vec![
            "-o".into(),
            format!("IdentityFile={}", self.ssh_key.display()),
            "-o".into(),
            "BatchMode=yes".into(),
            "-o".into(),
            "IdentitiesOnly=yes".into(),
        ]
    }

    /// `ssh <opts> root@HOST -- bash -s` with SCRIPT on stdin.
    pub fn bash(&self, script: &str) -> Cmd {
        let mut args = self.ssh_opts();
        args.extend([self.root(), "--".into(), "bash".into(), "-s".into()]);
        Cmd {
            program: "ssh".into(),
            args,
            stdin: Some(format!(
                "set -euo pipefail\nexport PATH=/run/current-system/sw/bin:$PATH\n{script}\n"
            )),
            ..Cmd::default()
        }
    }
}

pub(crate) fn checked(exec: &mut dyn Exec, cmd: &Cmd, what: &str) -> Result<String, ToolError> {
    let out = exec.run(cmd)?;
    if out.code != 0 {
        let mut reason = out.stderr.trim_end().to_string();
        if reason.is_empty() {
            reason = out.stdout.trim_end().to_string();
        }
        if reason.is_empty() {
            reason = "no error text".into();
        } else {
            reason = cap_stream(&reason);
        }
        return Err(ToolError::fail(format!(
            "deploy: {what} failed (exit {}): {reason}",
            out.code
        )));
    }
    Ok(out.stdout)
}

pub(crate) fn checked_stream_stderr(
    exec: &mut dyn Exec,
    cmd: &Cmd,
    what: &str,
) -> Result<String, ToolError> {
    let out = exec.run_stream_stderr(cmd)?;
    if out.code != 0 {
        let mut reason = out.stderr.trim_end().to_string();
        if reason.is_empty() {
            reason = out.stdout.trim_end().to_string();
        }
        if reason.is_empty() {
            reason = "no error text".into();
        } else {
            reason = cap_stream(&reason);
        }
        return Err(ToolError::fail(format!(
            "deploy: {what} failed (exit {}): {reason}",
            out.code
        )));
    }
    Ok(out.stdout)
}

fn nixbuilder_git(args: &str) -> String {
    format!(
        "runuser -u nixbuilder -- git -C {} {args}",
        sh_quote(VENDOR_CHECKOUT)
    )
}

/// Outcome of [`sync_vendor_checkout`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VendorSync {
    AlreadyAt(String),
    FastForwarded { from: String, to: String },
}

/// Local horizon checks: no tracked changes and no untracked files, HEAD on a
/// branch. Runs before any remote step so a dirty or detached tree touches
/// nothing on the host.
pub fn require_clean_branch(exec: &mut dyn Exec, repo: &Path) -> Result<String, ToolError> {
    let git = |args: &[&str]| {
        let mut cmd = Cmd::new("git", args);
        cmd.dir = Some(repo.to_path_buf());
        cmd
    };
    let dirty = checked(exec, &git(&["status", "--porcelain"]), "git status")?;
    if !dirty.trim().is_empty() {
        return Err(ToolError::fail(format!(
            "deploy: this repo has uncommitted tracked changes or untracked files; commit or add them first (nothing is deployed from a dirty tree)\n{dirty}"
        )));
    }
    let head = checked(exec, &git(&["rev-parse", "HEAD"]), "git rev-parse HEAD")?
        .trim()
        .to_string();
    let branch = exec.run(&git(&["symbolic-ref", "--short", "-q", "HEAD"]))?;
    if branch.code != 0 || branch.stdout.trim().is_empty() {
        return Err(ToolError::fail(
            "deploy: HEAD is detached; check out a branch before deploying",
        ));
    }
    Ok(head)
}

/// Bring the target's vendor checkout to this repo's HEAD.
///
/// Fails closed on: tracked changes or untracked files here, detached HEAD,
/// tracked changes or untracked files in the vendor checkout, a vendor
/// commit this repo does not have, a non-fast-forward, a post-merge rev
/// that is not HEAD, or any file under the vendor `.git` not owned by
/// nixbuilder.
pub fn sync_vendor_checkout(
    exec: &mut dyn Exec,
    repo: &Path,
    target: &Target,
    tmp_bundle: &Path,
) -> Result<VendorSync, ToolError> {
    let head = require_clean_branch(exec, repo)?;
    let git = |args: &[&str]| {
        let mut cmd = Cmd::new("git", args);
        cmd.dir = Some(repo.to_path_buf());
        cmd
    };

    let vendor_dirty = checked(
        exec,
        &target.bash(&nixbuilder_git("status --porcelain")),
        "vendor git status",
    )?;
    if !vendor_dirty.trim().is_empty() {
        return Err(ToolError::fail(format!(
            "deploy: vendor checkout {}:{VENDOR_CHECKOUT} has tracked changes or untracked files\n{vendor_dirty}",
            target.host
        )));
    }
    let vendor_rev = checked(
        exec,
        &target.bash(&nixbuilder_git("rev-parse HEAD")),
        "vendor git rev-parse",
    )?
    .trim()
    .to_string();
    if vendor_rev == head {
        eprintln!("deploy: vendor checkout is already at {head}");
        return Ok(VendorSync::AlreadyAt(head));
    }
    let known = exec.run(&git(&[
        "cat-file",
        "-e",
        &format!("{vendor_rev}^{{commit}}"),
    ]))?;
    if known.code != 0 {
        return Err(ToolError::fail(format!(
            "deploy: vendor commit {vendor_rev} is not in this repo"
        )));
    }
    let ff = exec.run(&git(&["merge-base", "--is-ancestor", &vendor_rev, &head]))?;
    if ff.code != 0 {
        return Err(ToolError::fail(format!(
            "deploy: vendor commit {vendor_rev} is not an ancestor of HEAD {head}; refusing a non-fast-forward"
        )));
    }

    let bundle = tmp_bundle.display().to_string();
    let result = (|| {
        checked(
            exec,
            &git(&[
                "bundle",
                "create",
                &bundle,
                "HEAD",
                &format!("^{vendor_rev}"),
            ]),
            "git bundle create",
        )?;
        let remote_dir = checked(
            exec,
            &target.bash(
                "d=$(mktemp -d /tmp/surmount-vendor-sync.XXXXXX)\nchown nixbuilder: \"$d\"\nprintf '%s\\n' \"$d\"",
            ),
            "remote mktemp",
        )?
        .trim()
        .to_string();
        if !remote_dir.starts_with("/tmp/surmount-vendor-sync.") {
            return Err(ToolError::fail(format!(
                "deploy: unexpected remote temp dir {remote_dir:?}"
            )));
        }
        let remote_bundle = format!("{remote_dir}/head.bundle");
        let mut scp_args = target.ssh_opts();
        scp_args.extend([bundle.clone(), format!("{}:{remote_bundle}", target.root())]);
        let scp = Cmd {
            program: "scp".into(),
            args: scp_args,
            ..Cmd::default()
        };
        let merged = checked(exec, &scp, "scp bundle").and_then(|_| {
            checked(
                exec,
                &target.bash(&format!(
                    "chown nixbuilder: {rb}\n{fetch}\n{merge}\n{rev}",
                    rb = sh_quote(&remote_bundle),
                    fetch =
                        nixbuilder_git(&format!("fetch --quiet {} HEAD", sh_quote(&remote_bundle))),
                    merge = nixbuilder_git("merge --ff-only --quiet FETCH_HEAD"),
                    rev = nixbuilder_git("rev-parse HEAD"),
                )),
                "vendor fetch and fast-forward",
            )
        });
        let cleanup = checked(
            exec,
            &target.bash(&format!("rm -rf -- {}", sh_quote(&remote_dir))),
            "remote bundle cleanup",
        );
        let merged = merged?;
        cleanup?;
        Ok(merged)
    })();
    let _ = std::fs::remove_file(tmp_bundle);
    let new_rev = result?
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .unwrap_or("")
        .to_string();
    if new_rev != head {
        return Err(ToolError::fail(format!(
            "deploy: vendor checkout is at {new_rev:?} after fast-forward, not HEAD {head}"
        )));
    }
    let foreign = checked(
        exec,
        &target.bash(&format!(
            "find {} ! -user nixbuilder -print -quit",
            sh_quote(&format!("{VENDOR_CHECKOUT}/.git"))
        )),
        "vendor .git ownership check",
    )?;
    if !foreign.trim().is_empty() {
        return Err(ToolError::fail(format!(
            "deploy: vendor .git has a file not owned by nixbuilder: {}",
            foreign.trim()
        )));
    }
    eprintln!("deploy: vendor checkout fast-forwarded {vendor_rev} -> {head}");
    Ok(VendorSync::FastForwarded {
        from: vendor_rev,
        to: head,
    })
}

/// Live-disk vs live-DB rehearsal counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rehearsal {
    pub already_present: usize,
    pub would_copy: usize,
}

/// Paths whose base name maps to an object in `nix path-info --json
/// --json-format 2` output. Fails closed when the document is not
/// format 2.
pub fn valid_paths_format_2(json: &str) -> Result<(String, BTreeSet<String>), ToolError> {
    let v: serde_json::Value = serde_json::from_str(json)
        .map_err(|e| ToolError::fail(format!("deploy: path-info JSON does not parse: {e}")))?;
    let bad = || ToolError::fail("deploy: path-info JSON is not --json-format 2");
    if v.get("version").and_then(serde_json::Value::as_u64) != Some(2) {
        return Err(bad());
    }
    let dir = v
        .get("storeDir")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(bad)?
        .to_string();
    let info = v
        .get("info")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(bad)?;
    let valid = info
        .iter()
        .filter(|(_, entry)| entry.is_object())
        .map(|(base, _)| format!("{dir}/{base}"))
        .collect();
    Ok((dir, valid))
}

/// Count present vs missing closure paths; fail on a path that is valid
/// in the live DB and missing on the live disk.
pub fn rehearsal_report(
    closure: &[String],
    live_json: &str,
    missing_on_disk: &[String],
) -> Result<Rehearsal, ToolError> {
    let (dir, valid) = valid_paths_format_2(live_json)?;
    if let Some(p) = closure.iter().find(|p| !p.starts_with(&format!("{dir}/"))) {
        return Err(ToolError::fail(format!(
            "deploy: closure path {p} is outside {dir}"
        )));
    }
    let bad: Vec<&String> = missing_on_disk
        .iter()
        .filter(|p| valid.contains(*p))
        .collect();
    if !bad.is_empty() {
        let list: Vec<&str> = bad.iter().map(|s| s.as_str()).collect();
        return Err(ToolError::fail(format!(
            "deploy: {} path(s) live-DB-valid and missing on live disk: {}",
            bad.len(),
            list.join(" ")
        )));
    }
    Ok(Rehearsal {
        already_present: closure.len() - missing_on_disk.len(),
        would_copy: missing_on_disk.len(),
    })
}

fn lines(s: &str) -> Vec<String> {
    s.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

/// Run the copy rehearsal for TOPLEVEL on TARGET (read-only there).
pub fn copy_rehearsal(
    exec: &mut dyn Exec,
    target: &Target,
    vendor_store: &str,
    toplevel: &str,
) -> Result<Rehearsal, ToolError> {
    if !vendor_store.starts_with('/') || vendor_store.contains(['\'', '\n']) {
        return Err(ToolError::fail(
            "deploy: vendor store must be an absolute path",
        ));
    }
    if !toplevel.starts_with("/nix/store/") || toplevel.contains(['\'', '\n']) {
        return Err(ToolError::fail(
            "deploy: toplevel must be a /nix/store path",
        ));
    }
    let nix = "ionice -c 3 nice -n 19 nix --extra-experimental-features nix-command";
    let closure = lines(&checked(
        exec,
        &target.bash(&format!(
            "unset NIX_STORE\n{nix} --store {} path-info -r {}",
            sh_quote(vendor_store),
            sh_quote(toplevel)
        )),
        "vendor path-info -r",
    )?);
    if closure.is_empty() {
        return Err(ToolError::fail(
            "deploy: vendor path-info -r returned no paths",
        ));
    }
    let list = closure.join("\n");
    // path-info exits 1 when some paths are not valid (they print null).
    let live = exec.run(&target.bash(&format!(
        "unset NIX_STORE\n{nix} path-info --stdin --json --json-format 2 <<'SURMOUNT_PATHS'\n{list}\nSURMOUNT_PATHS"
    )))?;
    if live.code != 0 && live.code != 1 {
        return Err(ToolError::fail(format!(
            "deploy: live path-info --stdin exited {}",
            live.code
        )));
    }
    let missing = lines(&checked(
        exec,
        &target.bash(&format!(
            "while IFS= read -r p; do [ -e \"$p\" ] || printf '%s\\n' \"$p\"; done <<'SURMOUNT_PATHS'\n{list}\nSURMOUNT_PATHS"
        )),
        "live disk check",
    )?);
    rehearsal_report(&closure, &live.stdout, &missing)
}

/// SSH-class paths compared between live `/run/current-system` and the
/// candidate. A difference requires `sshd.service` in "would restart".
pub const SSH_CLASS_PATHS: &[&str] = &[
    "sw/bin/sshd",
    "sw/bin/ssh",
    "sw/lib/libc.so.6",
    "sw/lib/libpam.so.0",
    "sw/lib/security/pam_unix.so",
    "sw/lib/libnss_files.so.2",
    "sw/bin/nscd",
    "sw/bin/sshguard",
    "etc/systemd/system/sshd.service",
    "etc/systemd/system/sshguard.service",
    "systemd/system/sshd.service",
    "systemd/system/sshguard.service",
];

/// Remote half of the preflight: fail-closed existence checks, then the
/// facts Rust decides on (`PAIR` lines and dry-activate output).
pub fn preflight_script(activatable: &str) -> String {
    let mut s = format!(
        r#"activatable={a}
[ -e "$activatable" ] || {{ echo "deploy-preflight: activatable is not on the live store" >&2; exit 1; }}
[ -e "$activatable/bin/switch-to-configuration" ] || {{ echo "deploy-preflight: candidate has no bin/switch-to-configuration" >&2; exit 1; }}
current=/nix/var/nix/profiles/system
[ -e "$current" ] || {{ echo "deploy-preflight: current system profile is missing" >&2; exit 1; }}
if [ ! -e "$current/deploy-rs-activate" ] && [ ! -e "$current/bin/switch-to-configuration" ]; then
  echo "deploy-preflight: current system profile cannot be reactivated (no deploy-rs-activate and no bin/switch-to-configuration)" >&2
  exit 1
fi
live=$(readlink -f /run/current-system)
{{ [ -n "$live" ] && [ -e "$live" ]; }} || {{ echo "deploy-preflight: live current-system is missing" >&2; exit 1; }}
store_of() {{ if [ -e "$1" ] || [ -L "$1" ]; then readlink -f "$1" || true; fi; }}
"#,
        a = sh_quote(activatable)
    );
    for rel in SSH_CLASS_PATHS {
        s.push_str(&format!(
            "printf 'PAIR\\t%s\\t%s\\t%s\\n' {rel} \"$(store_of \"$live/{rel}\")\" \"$(store_of \"$activatable/{rel}\")\"\n",
            rel = sh_quote(rel)
        ));
    }
    s.push_str(
        "dry_ec=0\ndry_out=$(\"$activatable/bin/switch-to-configuration\" dry-activate 2>&1) || dry_ec=$?\nprintf 'DRYEC\\t%s\\n' \"$dry_ec\"\nprintf '%s\\n' \"$dry_out\"\n",
    );
    s
}

/// Units named in a dry-activate section line or its continuation lines.
fn units_in(text: &str) -> impl Iterator<Item = &str> {
    text.split([',', ' '])
        .map(str::trim)
        .filter(|u| !u.is_empty())
}

/// Decide the preflight from the remote facts. Same rules as the old
/// Preflight rule: when an SSH-class store path differs, sshd.service
/// must be in "would restart" and not in "would NOT restart". "would NOT
/// stop" is not a failure. Exit 127 from dry-activate is.
pub fn preflight_decide(facts: &str) -> Result<(), ToolError> {
    let mut differ = Vec::new();
    let mut dry_ec = None;
    let mut dry = Vec::new();
    for line in facts.lines() {
        if dry_ec.is_some() {
            dry.push(line.trim_end_matches('\r'));
        } else if let Some(rest) = line.strip_prefix("PAIR\t") {
            let mut f = rest.splitn(3, '\t');
            let (rel, left, right) = (
                f.next().unwrap_or(""),
                f.next().unwrap_or(""),
                f.next().unwrap_or(""),
            );
            if !(left.is_empty() && right.is_empty()) && left != right {
                differ.push(rel.to_string());
            }
        } else if let Some(ec) = line.strip_prefix("DRYEC\t") {
            dry_ec =
                Some(ec.trim().parse::<i32>().map_err(|_| {
                    ToolError::fail("deploy-preflight: bad dry-activate exit code")
                })?);
        }
    }
    match dry_ec {
        None => {
            return Err(ToolError::fail(
                "deploy-preflight: remote facts are incomplete (no dry-activate result)",
            ));
        }
        Some(127) => {
            return Err(ToolError::fail(
                "deploy-preflight: switch-to-configuration dry-activate could not run",
            ));
        }
        Some(_) => {}
    }
    #[derive(PartialEq)]
    enum Section {
        None,
        Restart,
        NotRestart,
    }
    let mut section = Section::None;
    let (mut restart, mut not_restart) = (false, false);
    for line in dry {
        let rest = line.split_once(':').map_or("", |(_, r)| r);
        if line.starts_with("would NOT restart") {
            section = Section::NotRestart;
            not_restart |= units_in(rest).any(|u| u == "sshd.service");
        } else if line.starts_with("would restart") {
            section = Section::Restart;
            restart |= units_in(rest).any(|u| u == "sshd.service");
        } else if line.starts_with("would") {
            section = Section::None;
        } else if section == Section::Restart {
            restart |= units_in(line).any(|u| u == "sshd.service");
        } else if section == Section::NotRestart {
            not_restart |= units_in(line).any(|u| u == "sshd.service");
        }
    }
    if !differ.is_empty() {
        if !restart {
            return Err(ToolError::fail(format!(
                "deploy-preflight: SSH-class store paths differ ({}) and sshd.service is not in would restart",
                differ.join(", ")
            )));
        }
        if not_restart {
            return Err(ToolError::fail(format!(
                "deploy-preflight: SSH-class store paths differ ({}) and sshd.service is in would NOT restart",
                differ.join(", ")
            )));
        }
    }
    Ok(())
}

/// Run the preflight for ACTIVATABLE on TARGET.
pub fn preflight(exec: &mut dyn Exec, target: &Target, activatable: &str) -> Result<(), ToolError> {
    let facts = checked(
        exec,
        &target.bash(&preflight_script(activatable)),
        "preflight",
    )?;
    preflight_decide(&facts)
}

/// Deploy or dry run. The only difference anywhere is `--dry-activate`
/// on the final deploy-rs call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeployMode {
    Deploy,
    DryRun,
}

/// deploy-rs argv (after the program) for the staged path flake.
pub fn deploy_rs_args(
    mode: DeployMode,
    target: &Target,
    stage: &Path,
    extra: &[String],
) -> Vec<String> {
    let mut args = vec![
        "--skip-checks".to_string(),
        "--remote-build".to_string(),
        "--ssh-opts".to_string(),
        target.ssh_opts().join(" "),
        "--temp-path".to_string(),
        "/run/deploy-rs".to_string(),
        format!("path:{}#mail-vps", stage.display()),
    ];
    if mode == DeployMode::DryRun {
        args.push("--dry-activate".to_string());
    }
    args.extend(extra.iter().cloned());
    args
}

/// deploy-rs argv for TARGET_KIND's deploy-rs node and the staged path
/// flake. mail-vps is [`deploy_rs_args`] unchanged; surmount-2 swaps only
/// the node name.
pub fn deploy_rs_args_for(
    target_kind: DeployTarget,
    mode: DeployMode,
    target: &Target,
    stage: &Path,
    extra: &[String],
) -> Vec<String> {
    let mut args = deploy_rs_args(mode, target, stage, extra);
    if target_kind == DeployTarget::Surmount2 {
        let mail = format!("path:{}#mail-vps", stage.display());
        for a in &mut args {
            if *a == mail {
                *a = format!("path:{}#{}", stage.display(), target_kind.deploy_rs_node());
            }
        }
    }
    args
}

/// Which system a deploy builds and activates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeployTarget {
    /// Default: the surmount-1 mail host (deploy-rs node mail-vps), built in
    /// the vendor store on the target.
    MailVps,
    /// surmount-2 (deploy-rs node surmount-2), built on surmount-2 itself
    /// from a `git archive` of HEAD plus `host-local-surmount-2`.
    Surmount2,
}

impl DeployTarget {
    /// deploy-rs node name in nix/deploy-node.nix.
    pub fn deploy_rs_node(self) -> &'static str {
        match self {
            Self::MailVps => "mail-vps",
            Self::Surmount2 => "surmount-2",
        }
    }
}

/// Positional target name that selects [`DeployTarget::Surmount2`].
pub const SURMOUNT_2: &str = "surmount-2";

/// Split deploy args into (target kind, SSH host, deploy-rs extras).
/// A bare positional `surmount-2` selects surmount-2. Everything else keeps
/// [`split_host_arg`] semantics: default surmount-1, `--host HOST`.
pub fn split_deploy_args(
    args: &[String],
) -> Result<(DeployTarget, String, Vec<String>), ToolError> {
    let (host, rest) = split_host_arg(args)?;
    let positional = rest.iter().filter(|a| *a == SURMOUNT_2).count();
    if positional == 0 {
        return Ok((DeployTarget::MailVps, host, rest));
    }
    if positional > 1 {
        return Err(ToolError::fail("deploy: surmount-2 given more than once"));
    }
    let host_flag_given = args
        .iter()
        .any(|a| a == "--host" || a.starts_with("--host="));
    if host_flag_given && host != SURMOUNT_2 {
        return Err(ToolError::fail(format!(
            "deploy: positional surmount-2 conflicts with --host {host}"
        )));
    }
    let rest = rest.into_iter().filter(|a| a != SURMOUNT_2).collect();
    Ok((DeployTarget::Surmount2, SURMOUNT_2.to_string(), rest))
}

/// Resolve the SSH key path from HOME (optional SURMOUNT_SSH_KEY file
/// path override).
pub fn ssh_key_path(env: &dyn Fn(&str) -> Option<String>) -> Result<PathBuf, ToolError> {
    if let Some(k) = env("SURMOUNT_SSH_KEY").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(k));
    }
    let home = env("HOME")
        .filter(|h| !h.is_empty())
        .ok_or_else(|| ToolError::fail("deploy: HOME is not set"))?;
    Ok(PathBuf::from(home).join(".ssh/id_ed25519"))
}

/// Parsed `deploy-copy-rehearsal [--host HOST] [--vendor-store DIR] TOPLEVEL`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RehearsalArgs {
    pub host: String,
    pub vendor_store: String,
    pub toplevel: String,
}

pub fn parse_rehearsal_args(args: &[String]) -> Result<RehearsalArgs, ToolError> {
    const USAGE: &str = "usage: deploy-copy-rehearsal [--host HOST] [--vendor-store DIR] TOPLEVEL";
    let (host, rest) = split_host_arg(args)?;
    let mut vendor_store = VENDOR_STORE.to_string();
    let mut toplevel = None;
    let mut it = rest.into_iter();
    while let Some(a) = it.next() {
        if a == "--vendor-store" {
            vendor_store = it.next().ok_or_else(|| ToolError::fail(USAGE))?;
        } else if let Some(v) = a.strip_prefix("--vendor-store=") {
            vendor_store = v.to_string();
        } else if a.starts_with('-') || toplevel.is_some() {
            return Err(ToolError::fail(USAGE));
        } else {
            toplevel = Some(a);
        }
    }
    Ok(RehearsalArgs {
        host,
        vendor_store,
        toplevel: toplevel.ok_or_else(|| ToolError::fail(USAGE))?,
    })
}

/// `nix run .#deploy-copy-rehearsal -- ...`: read-only on the target.
pub fn run_copy_rehearsal_cli(
    exec: &mut dyn Exec,
    args: &[String],
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<Rehearsal, ToolError> {
    let a = parse_rehearsal_args(args)?;
    let target = Target::new(&a.host, &ssh_key_path(env)?)?;
    let r = copy_rehearsal(exec, &target, &a.vendor_store, &a.toplevel)?;
    println!("already-present: {}", r.already_present);
    println!("would-copy: {}", r.would_copy);
    Ok(r)
}

/// Everything the pipeline needs, resolved before any step runs.
#[derive(Debug, Clone)]
pub struct PipelineConfig {
    pub repo: PathBuf,
    pub host_local_src: PathBuf,
    pub builder_key_file: PathBuf,
    pub target: Target,
    pub extra: Vec<String>,
    /// Which system to build and activate (positional `surmount-2` or default).
    pub deploy_target: DeployTarget,
    /// Horizon GC root directory (`~/.cache/ser-gcroots`).
    pub horizon_gcroots: PathBuf,
}

/// Builder signing public key (the private half stays on horizon).
pub const BUILDER_PUBLIC_KEY: &str =
    "surmount-builder-1:2wSqYlhUy5k5Sd7qixG6sHxkOt6CU3IIL8Ty3ZKC01I=";

const HOST_LOCAL_DST: &str = "/root/surmount-server/host-local";
const PATH_FLAKE: &str = "/root/surmount-path-flake";
const PROFILE_ATTR: &str = "deploy.nodes.mail-vps.profiles.system.path";
/// The activatable profile in the staged path flake on the host. Never a
/// git+file or path: flake of the vendor checkout (libgit2 ownership).
const STAGED_PROFILE: &str =
    "path:/root/surmount-path-flake#deploy.nodes.mail-vps.profiles.system.path";
/// The staged path: flake reference (with host-local) on the host.
const PATH_FLAKE_REF: &str = "path:/root/surmount-path-flake";

/// Nix system of this build (horizon and surmount-1 share it).
pub(crate) fn nix_system() -> Result<&'static str, ToolError> {
    match std::env::consts::ARCH {
        "x86_64" => Ok("x86_64-linux"),
        "aarch64" => Ok("aarch64-linux"),
        other => Err(ToolError::fail(format!("deploy: unsupported arch {other}"))),
    }
}

/// Split `--host HOST` / `--host=HOST` out of ARGS; the rest pass through.
pub fn split_host_arg(args: &[String]) -> Result<(String, Vec<String>), ToolError> {
    let mut host = DEFAULT_HOST.to_string();
    let mut rest = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--host" {
            host = it
                .next()
                .ok_or_else(|| ToolError::fail("deploy: --host needs a host name"))?
                .clone();
        } else if let Some(h) = a.strip_prefix("--host=") {
            host = h.to_string();
        } else {
            rest.push(a.clone());
        }
    }
    Ok((host, rest))
}

impl PipelineConfig {
    /// Resolve from HOME (never a hardcoded user) with the optional file
    /// path overrides SURMOUNT_SSH_KEY and SURMOUNT_BUILDER_SECRET_KEY_FILE.
    pub fn resolve(
        repo: PathBuf,
        args: &[String],
        env: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Self, ToolError> {
        let home = PathBuf::from(
            env("HOME")
                .filter(|h| !h.is_empty())
                .ok_or_else(|| ToolError::fail("deploy: HOME is not set"))?,
        );
        let ssh_key = ssh_key_path(env)?;
        let builder_key_file = env("SURMOUNT_BUILDER_SECRET_KEY_FILE")
            .filter(|v| !v.is_empty())
            .map_or_else(
                || home.join(".ssh/surmount-builder-1.nix-signing.sec"),
                PathBuf::from,
            );
        let (deploy_target, host, extra) = split_deploy_args(args)?;
        let host_local_src = match deploy_target {
            DeployTarget::MailVps => home.join(".local/share/surmount/host-local"),
            DeployTarget::Surmount2 => repo.join("host-local-surmount-2"),
        };
        Ok(Self {
            repo,
            host_local_src,
            builder_key_file,
            target: Target::new(&host, &ssh_key)?,
            extra,
            deploy_target,
            horizon_gcroots: home.join(".cache/ser-gcroots"),
        })
    }
}

/// Step 1: local key and host-local validation. Never reads key contents
/// beyond opening the file to prove it is readable.
pub(crate) fn validate_local(cfg: &PipelineConfig) -> Result<(), ToolError> {
    if std::fs::File::open(&cfg.builder_key_file).is_err() || !cfg.builder_key_file.is_file() {
        return Err(ToolError::fail(
            "deploy: builder signing key file is missing or unreadable (default ~/.ssh/surmount-builder-1.nix-signing.sec, override SURMOUNT_BUILDER_SECRET_KEY_FILE)",
        ));
    }
    if !cfg.target.ssh_key.is_file() {
        return Err(ToolError::fail(
            "deploy: SSH key file is missing (default ~/.ssh/id_ed25519, override SURMOUNT_SSH_KEY)",
        ));
    }
    if !cfg.host_local_src.is_dir() {
        return Err(ToolError::fail(match cfg.deploy_target {
            DeployTarget::MailVps => {
                "deploy: ~/.local/share/surmount/host-local is missing".to_string()
            }
            DeployTarget::Surmount2 => {
                format!("deploy: {} is missing", cfg.host_local_src.display())
            }
        }));
    }
    if cfg.deploy_target == DeployTarget::Surmount2 {
        crate::keys::check_host_local(&cfg.host_local_src, &mut std::io::stderr())?;
    }
    Ok(())
}

/// Step 2: no vendor --store client may be running (COUNT=0).
pub fn require_idle(exec: &mut dyn Exec, target: &Target) -> Result<(), ToolError> {
    let ps = checked(exec, &target.bash("ps -eo comm,args"), "ps")?;
    if ps.lines().any(|l| l.contains(VENDOR_STORE_FLAG)) {
        return Err(ToolError::fail(
            "deploy: vendor Nix occupancy is not COUNT=0",
        ));
    }
    Ok(())
}

/// Relative names under ROOT, like `find ROOT -mindepth 1 -printf '%P\n'`.
fn local_names(root: &Path) -> Result<BTreeSet<String>, ToolError> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeSet<String>) -> Result<(), ToolError> {
        let entries = std::fs::read_dir(dir)
            .map_err(|e| ToolError::fail(format!("deploy: read {}: {e}", dir.display())))?;
        for entry in entries {
            let entry = entry.map_err(|e| ToolError::fail(format!("deploy: {e}")))?;
            let path = entry.path();
            let rel = path
                .strip_prefix(root)
                .map_err(|e| ToolError::fail(format!("deploy: {e}")))?;
            out.insert(rel.to_string_lossy().into_owned());
            let meta = std::fs::symlink_metadata(&path)
                .map_err(|e| ToolError::fail(format!("deploy: {e}")))?;
            if meta.is_dir() {
                walk(root, &path, out)?;
            }
        }
        Ok(())
    }
    let mut out = BTreeSet::new();
    walk(root, root, &mut out)?;
    Ok(out)
}

/// Step 3: exact-sync host-local, then prove no stray files remain.
fn sync_host_local(exec: &mut dyn Exec, cfg: &PipelineConfig) -> Result<(), ToolError> {
    let t = &cfg.target;
    checked(
        exec,
        &t.bash(&format!("mkdir -p {}", sh_quote(HOST_LOCAL_DST))),
        "mkdir host-local",
    )?;
    let src = format!("{}/", cfg.host_local_src.display());
    let dst = format!("{}:{HOST_LOCAL_DST}/", t.root());
    let rsh = format!("ssh {}", t.ssh_opts().join(" "));
    checked(
        exec,
        &Cmd::new("rsync", &["-a", "--delete", "-e", &rsh, &src, &dst]),
        "rsync host-local",
    )?;
    let remote: BTreeSet<String> = lines(&checked(
        exec,
        &t.bash(&format!(
            "find {} -mindepth 1 -printf '%P\\n'",
            sh_quote(HOST_LOCAL_DST)
        )),
        "find host-local",
    )?)
    .into_iter()
    .collect();
    if remote != local_names(&cfg.host_local_src)? {
        return Err(ToolError::fail(
            "deploy: host-local exact-sync failed; stray files remain",
        ));
    }
    Ok(())
}

/// Step 5: stage the path flake on the host and build in the vendor store.
fn vendor_build(exec: &mut dyn Exec, t: &Target) -> Result<String, ToolError> {
    let excludes = format!("{VENDOR_CHECKOUT}/nix/path-flake-rsync-excludes.txt");
    let stage = stage_path_flake_script(
        Path::new(VENDOR_CHECKOUT),
        Path::new(PATH_FLAKE),
        Path::new(HOST_LOCAL_DST),
        Path::new(&excludes),
    );
    let mut script = format!(
        "cd {vc}\nunset NIX_STORE\nexport MAKEFLAGS=-j32 NIX_BUILD_CORES=32 CARGO_BUILD_JOBS=32\nexport SURMOUNT_HOST_LOCAL_DIR={hl}\n",
        vc = sh_quote(VENDOR_CHECKOUT),
        hl = sh_quote(HOST_LOCAL_DST),
    );
    script.push_str(&stage);
    // Rust 1.101.0 floor on the staged flake (host-local included). The
    // .drv graph floor needs no outputs, so it fails a leak before the
    // profile build. The runtime closure floor walks the built toplevel.
    // Neither prints to stdout; the profile path stays the last line.
    let system = nix_system()?;
    let floor = |check: &str| {
        format!(
            "\nionice -c 3 nice -n 19 nix {VENDOR_STORE_FLAG} --extra-experimental-features 'nix-command flakes' --option max-jobs 32 --option cores 32 build --no-link {attr}",
            attr = sh_quote(&format!("{PATH_FLAKE_REF}#checks.{system}.{check}")),
        )
    };
    script.push_str(&floor("rustc-floor-mail-vps-build-graph"));
    // dest dest-eval dest dest-eval-contracts is instantiate-only. Dest
    // client 0 (builders empty, max-jobs 0, cores 0) stays on this attr.
    // Do not print a path; the profile path stays the last stdout line.
    script.push_str(&format!(
        "\nionice -c 3 nice -n 19 nix {VENDOR_STORE_FLAG} --extra-experimental-features 'nix-command flakes' --option builders '' --option max-jobs 0 --option cores 0 build --no-link {attr}",
        attr = sh_quote(&format!("{PATH_FLAKE_REF}#checks.{system}.dest-eval-contracts")),
    ));
    script.push_str(&format!(
        "\nionice -c 3 nice -n 19 nix {VENDOR_STORE_FLAG} --extra-experimental-features 'nix-command flakes' --option max-jobs 32 --option cores 32 build --no-link --print-out-paths {attr}",
        attr = sh_quote(STAGED_PROFILE),
    ));
    script.push_str(&floor("rustc-floor-mail-vps"));
    let out = checked_stream_stderr(exec, &t.bash(&script), "vendor-store build")?;
    let path = out
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string();
    if !path.starts_with("/nix/store/") {
        return Err(ToolError::fail(
            "deploy: vendor-store build printed an empty activatable path",
        ));
    }
    Ok(path)
}

/// Step 6b: live /nix must hold the NAR size plus a 10 percent margin.
fn require_headroom(exec: &mut dyn Exec, t: &Target, path: &str) -> Result<(), ToolError> {
    let nar_line = checked(
        exec,
        &t.bash(&format!(
            "nix --store {} --extra-experimental-features nix-command path-info -S {}",
            sh_quote(VENDOR_STORE),
            sh_quote(path)
        )),
        "path-info -S",
    )?;
    let parse = |s: &str, what: &str| {
        s.split_whitespace()
            .last()
            .and_then(|n| n.parse::<u64>().ok())
            .ok_or_else(|| ToolError::fail(format!("deploy: could not parse {what}")))
    };
    let nar = parse(&nar_line, "NAR size")?;
    let avail = parse(
        &checked(
            exec,
            &t.bash("df -B1 --output=avail /nix | tail -n 1"),
            "df /nix",
        )?,
        "/nix avail",
    )?;
    if avail < nar.saturating_add(nar / 10) {
        return Err(ToolError::fail(
            "deploy: live /nix avail is short of NAR size plus 10 percent margin",
        ));
    }
    Ok(())
}

/// Removes horizon temp dirs on every exit path.
pub(crate) struct TempDirs(pub(crate) Vec<PathBuf>);

impl Drop for TempDirs {
    fn drop(&mut self) {
        for d in &self.0 {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

pub(crate) fn fresh_temp(tag: &str) -> Result<PathBuf, ToolError> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!("surmount-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir(&dir)
        .map_err(|e| ToolError::fail(format!("deploy: create {}: {e}", dir.display())))?;
    Ok(dir)
}

/// The whole deploy. Deploy and dry run run every step identically; only
/// the final deploy-rs argv differs (`--dry-activate`).
pub fn run_pipeline(
    exec: &mut dyn Exec,
    cfg: &PipelineConfig,
    mode: DeployMode,
) -> Result<(), ToolError> {
    crate::blue_green::hook_pipeline(exec, cfg, mode)?;
    if cfg.deploy_target == DeployTarget::Surmount2 {
        return crate::deploy_surmount_2::run_surmount_2_pipeline(exec, cfg, mode);
    }
    let t = &cfg.target;
    validate_local(cfg)?;
    let local_head = require_clean_branch(exec, &cfg.repo)?;
    require_idle(exec, t)?;
    sync_host_local(exec, cfg)?;

    let mut temps = TempDirs(Vec::new());
    let bundle_dir = fresh_temp("vendor-bundle")?;
    temps.0.push(bundle_dir.clone());
    let synced = sync_vendor_checkout(exec, &cfg.repo, t, &bundle_dir.join("head.bundle"))?;
    let head = match &synced {
        VendorSync::AlreadyAt(h) => {
            eprintln!("deploy: vendor checkout already at {h}");
            h.clone()
        }
        VendorSync::FastForwarded { from, to } => {
            eprintln!("deploy: vendor checkout fast-forwarded {from} -> {to}");
            to.clone()
        }
    };
    if head != local_head {
        return Err(ToolError::fail(format!(
            "deploy: HEAD moved from {local_head} to {head} during the deploy"
        )));
    }

    require_idle(exec, t)?;
    let activatable = vendor_build(exec, t)?;
    println!("{activatable}");
    let r = copy_rehearsal(exec, t, VENDOR_STORE, &activatable)?;
    eprintln!(
        "deploy-copy-rehearsal: already-present: {} would-copy: {}",
        r.already_present, r.would_copy
    );
    require_headroom(exec, t, &activatable)?;

    require_idle(exec, t)?;
    let key_file = cfg.builder_key_file.display().to_string();
    let store = format!("ssh-ng://{}?remote-store={VENDOR_STORE}", t.root());
    // Signing happens on horizon; the secret key file never leaves it.
    let mut sign_args: Vec<&str> =
        "--extra-experimental-features nix-command store sign -r --key-file"
            .split(' ')
            .collect();
    sign_args.extend([key_file.as_str(), "--store", &store, &activatable]);
    let mut sign = Cmd::new("nix", &sign_args);
    sign.env
        .push(("NIX_SSHOPTS".into(), t.ssh_opts().join(" ")));
    checked(exec, &sign, "nix store sign")?;

    checked(
        exec,
        &t.bash(&format!(
            "extra=()\nif ! nix config show trusted-public-keys | grep -F -q {k}; then extra=(--option extra-trusted-public-keys {k}); fi\nnix --extra-experimental-features 'nix-command flakes' copy --from {vs} --to daemon \"${{extra[@]}}\" {a}",
            k = sh_quote(BUILDER_PUBLIC_KEY),
            vs = sh_quote(VENDOR_STORE),
            a = sh_quote(&activatable)
        )),
        "nix copy to daemon",
    )?;

    crate::deploy_surmount_2::unit_preflight(exec, t, &activatable)?;
    crate::deploy_surmount_2::bus_relay_key_preflight(exec, t, &activatable)?;
    crate::deploy_surmount_2::activation_secrets_preflight(exec, t, &activatable)?;
    preflight(exec, t, &activatable)?;

    let nix_system = nix_system()?;
    let evaluated = checked(
        exec,
        &t.bash(&format!(
            "nix --extra-experimental-features 'nix-command flakes' eval --raw {}",
            sh_quote(STAGED_PROFILE)
        )),
        "remote eval",
    )?;
    if evaluated.trim() != activatable {
        return Err(ToolError::fail(
            "deploy: evaluated profile path does not equal activatable",
        ));
    }

    // Stage the same path flake on horizon from the vendor commit's tree.
    let vendor_rev = checked(
        exec,
        &t.bash(&format!(
            "st_out=$({st})\nif [ -n \"$st_out\" ]; then echo 'deploy: vendor checkout has tracked changes or untracked files' >&2; echo \"$st_out\" >&2; exit 1; fi\n{rp}",
            st = nixbuilder_git("status --porcelain"),
            rp = nixbuilder_git("rev-parse HEAD")
        )),
        "vendor rev",
    )?
    .trim()
    .to_string();
    if vendor_rev != head {
        return Err(ToolError::fail(format!(
            "deploy: vendor checkout moved to {vendor_rev} after sync to {head}"
        )));
    }
    let repo = cfg.repo.display().to_string();
    let src = fresh_temp("deploy-src")?;
    temps.0.push(src.clone());
    let stage = fresh_temp("deploy-stage")?;
    temps.0.push(stage.clone());
    let tar = bundle_dir.join("src.tar");
    let tar_s = tar.display().to_string();
    checked(
        exec,
        &Cmd::new(
            "git",
            &[
                "-C",
                &repo,
                "archive",
                "--format=tar",
                "-o",
                &tar_s,
                &vendor_rev,
            ],
        ),
        "git archive",
    )?;
    let src_s = src.display().to_string();
    let stage_s = stage.display().to_string();
    checked(
        exec,
        &Cmd::new("tar", &["-xf", &tar_s, "-C", &src_s]),
        "tar -x",
    )?;
    let excludes = src.join("nix/path-flake-rsync-excludes.txt");
    let stage_script = stage_path_flake_script(&src, &stage, &cfg.host_local_src, &excludes);
    checked(
        exec,
        &bash_stdin(&stage_script),
        "stage path flake on horizon",
    )?;
    let nixf = ["--extra-experimental-features", "nix-command flakes"];
    let attr = format!("path:{stage_s}#{PROFILE_ATTR}");
    let mut eval = nixf.to_vec();
    eval.extend(["eval", "--builders", "", "--raw", &attr]);
    if checked(exec, &Cmd::new("nix", &eval), "horizon eval")?.trim() != activatable {
        return Err(ToolError::fail(
            "deploy: horizon-staged evaluated profile path does not equal activatable",
        ));
    }
    let drs = format!("path:{stage_s}#packages.{nix_system}.deploy-rs");
    let mut build = nixf.to_vec();
    build.extend([
        "build",
        "--builders",
        "",
        "--no-link",
        "--print-out-paths",
        &drs,
    ]);
    let deploy_bin = checked(exec, &Cmd::new("nix", &build), "build deploy-rs")?
        .trim()
        .to_string();
    let args = deploy_rs_args(mode, t, &stage, &cfg.extra);
    let mut run = Cmd {
        program: format!("{deploy_bin}/bin/deploy"),
        args,
        ..Cmd::default()
    };
    run.env.push(("NIX_CONFIG".into(), "builders =".into()));
    checked(
        exec,
        &t.bash("mkdir -p -- /run/deploy-rs"),
        "mkdir /run/deploy-rs",
    )?;
    let code = exec.stream(&run)?;
    drop(temps);
    if code != 0 {
        return Err(ToolError::fail(format!("deploy: deploy-rs exited {code}")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// Scripted Exec: each call pops the next expected (matcher, output).
    struct Fake {
        script: VecDeque<(String, CmdOutput)>,
        seen: Vec<Cmd>,
    }

    impl Fake {
        fn new(script: Vec<(&str, CmdOutput)>) -> Self {
            Self {
                script: script
                    .into_iter()
                    .map(|(m, o)| (m.to_string(), o))
                    .collect(),
                seen: Vec::new(),
            }
        }
    }

    fn text(cmd: &Cmd) -> String {
        format!(
            "{} {} {}",
            cmd.program,
            cmd.args.join(" "),
            cmd.stdin.clone().unwrap_or_default()
        )
    }

    impl Exec for Fake {
        fn run(&mut self, cmd: &Cmd) -> Result<CmdOutput, ToolError> {
            self.seen.push(cmd.clone());
            let (needle, out) = self
                .script
                .pop_front()
                .unwrap_or_else(|| panic!("unexpected command: {}", text(cmd)));
            assert!(
                text(cmd).contains(&needle),
                "expected a command containing {needle:?}, got {}",
                text(cmd)
            );
            Ok(out)
        }
    }

    fn fail(code: i32) -> CmdOutput {
        CmdOutput {
            code,
            stdout: String::new(),
            stderr: "boom".into(),
        }
    }

    fn target() -> Target {
        Target::new("surmount-1", Path::new("/k/id")).unwrap()
    }

    const HEAD: &str = "1111111111111111111111111111111111111111";
    const OLD: &str = "0000000000000000000000000000000000000000";

    fn sync(fake: &mut Fake) -> Result<VendorSync, ToolError> {
        sync_vendor_checkout(
            fake,
            Path::new("/repo"),
            &target(),
            Path::new("/tmp/b.bundle"),
        )
    }

    #[test]
    fn dirty_repo_fails_closed_before_touching_the_host() {
        let mut fake = Fake::new(vec![("status --porcelain", CmdOutput::ok(" M justfile\n"))]);
        let err = sync(&mut fake).unwrap_err();
        assert!(err.message.contains("uncommitted tracked changes"), "{err}");
        assert!(err.message.contains("untracked files"), "{err}");
        assert!(fake.seen.iter().all(|c| c.program == "git"));
    }

    #[test]
    fn untracked_porcelain_fails_closed() {
        let mut fake = Fake::new(vec![(
            "status --porcelain",
            CmdOutput::ok("?? crates/new.rs\n"),
        )]);
        let err = require_clean_branch(&mut fake, Path::new("/repo")).unwrap_err();
        assert!(err.message.contains("untracked files"), "{err}");
        assert!(err.message.contains("?? crates/new.rs"), "{err}");
        assert!(
            !fake
                .seen
                .iter()
                .any(|c| c.args.iter().any(|a| a == "--untracked-files=no"))
        );
    }

    #[test]
    fn checked_keeps_two_line_stderr() {
        let mut fake = Fake::new(vec![(
            "status --porcelain",
            CmdOutput {
                code: 1,
                stdout: String::new(),
                stderr: "first line of git error\nsecond line of git error\n".into(),
            },
        )]);
        let err = require_clean_branch(&mut fake, Path::new("/repo")).unwrap_err();
        assert!(
            err.message.contains("first line of git error")
                && err.message.contains("second line of git error"),
            "{err}"
        );
    }

    #[test]
    fn detached_head_fails_closed() {
        let mut fake = Fake::new(vec![
            ("status --porcelain", CmdOutput::ok("")),
            ("rev-parse HEAD", CmdOutput::ok(HEAD)),
            ("symbolic-ref", fail(1)),
        ]);
        assert!(sync(&mut fake).unwrap_err().message.contains("detached"));
    }

    #[test]
    fn vendor_at_head_skips_the_bundle() {
        let mut fake = Fake::new(vec![
            ("status --porcelain", CmdOutput::ok("")),
            ("rev-parse HEAD", CmdOutput::ok(HEAD)),
            ("symbolic-ref", CmdOutput::ok("HB-1\n")),
            (
                "runuser -u nixbuilder -- git -C '/mnt/hdd/projects/server' status",
                CmdOutput::ok(""),
            ),
            (
                "runuser -u nixbuilder -- git -C '/mnt/hdd/projects/server' rev-parse HEAD",
                CmdOutput::ok(HEAD),
            ),
        ]);
        assert_eq!(sync(&mut fake).unwrap(), VendorSync::AlreadyAt(HEAD.into()));
        assert!(
            fake.seen
                .iter()
                .all(|c| !c.args.contains(&"bundle".to_string()))
        );
        assert!(fake.script.is_empty());
    }

    #[test]
    fn stale_vendor_is_bundled_and_fast_forwarded_as_nixbuilder() {
        let mut fake = Fake::new(vec![
            ("status --porcelain", CmdOutput::ok("")),
            ("rev-parse HEAD", CmdOutput::ok(HEAD)),
            ("symbolic-ref", CmdOutput::ok("HB-1\n")),
            (
                "nixbuilder -- git -C '/mnt/hdd/projects/server' status --porcelain",
                CmdOutput::ok(""),
            ),
            (
                "nixbuilder -- git -C '/mnt/hdd/projects/server' rev-parse HEAD",
                CmdOutput::ok(OLD),
            ),
            ("cat-file -e", CmdOutput::ok("")),
            ("merge-base --is-ancestor", CmdOutput::ok("")),
            ("bundle create /tmp/b.bundle HEAD ^0000", CmdOutput::ok("")),
            (
                "mktemp -d /tmp/surmount-vendor-sync.",
                CmdOutput::ok("/tmp/surmount-vendor-sync.abc\n"),
            ),
            ("scp", CmdOutput::ok("")),
            (
                "fetch --quiet '/tmp/surmount-vendor-sync.abc/head.bundle' HEAD",
                CmdOutput::ok(&format!("{HEAD}\n")),
            ),
            (
                "rm -rf -- '/tmp/surmount-vendor-sync.abc'",
                CmdOutput::ok(""),
            ),
            ("! -user nixbuilder", CmdOutput::ok("")),
        ]);
        assert_eq!(
            sync(&mut fake).unwrap(),
            VendorSync::FastForwarded {
                from: OLD.into(),
                to: HEAD.into()
            }
        );
        let merge = text(&fake.seen[10]);
        assert!(merge.contains("runuser -u nixbuilder -- git -C '/mnt/hdd/projects/server' merge --ff-only --quiet FETCH_HEAD"), "{merge}");
        assert!(fake.script.is_empty());
    }

    #[test]
    fn dirty_vendor_fails_closed() {
        let mut fake = Fake::new(vec![
            ("status --porcelain", CmdOutput::ok("")),
            ("rev-parse HEAD", CmdOutput::ok(HEAD)),
            ("symbolic-ref", CmdOutput::ok("HB-1\n")),
            ("nixbuilder -- git", CmdOutput::ok(" M flake.nix\n")),
        ]);
        assert!(
            sync(&mut fake)
                .unwrap_err()
                .message
                .contains("has tracked changes or untracked files")
        );
    }

    #[test]
    fn non_fast_forward_fails_closed_without_a_bundle() {
        let mut fake = Fake::new(vec![
            ("status --porcelain", CmdOutput::ok("")),
            ("rev-parse HEAD", CmdOutput::ok(HEAD)),
            ("symbolic-ref", CmdOutput::ok("HB-1\n")),
            ("nixbuilder -- git", CmdOutput::ok("")),
            ("nixbuilder -- git", CmdOutput::ok(OLD)),
            ("cat-file -e", CmdOutput::ok("")),
            ("merge-base --is-ancestor", fail(1)),
        ]);
        assert!(
            sync(&mut fake)
                .unwrap_err()
                .message
                .contains("non-fast-forward")
        );
        assert!(
            fake.seen
                .iter()
                .all(|c| !c.args.contains(&"bundle".to_string()))
        );
    }

    #[test]
    fn failed_fetch_still_cleans_up_the_remote_bundle() {
        let mut fake = Fake::new(vec![
            ("status --porcelain", CmdOutput::ok("")),
            ("rev-parse HEAD", CmdOutput::ok(HEAD)),
            ("symbolic-ref", CmdOutput::ok("HB-1\n")),
            ("nixbuilder -- git", CmdOutput::ok("")),
            ("nixbuilder -- git", CmdOutput::ok(OLD)),
            ("cat-file -e", CmdOutput::ok("")),
            ("merge-base --is-ancestor", CmdOutput::ok("")),
            ("bundle create", CmdOutput::ok("")),
            ("mktemp -d", CmdOutput::ok("/tmp/surmount-vendor-sync.x\n")),
            ("scp", CmdOutput::ok("")),
            ("merge --ff-only", fail(128)),
            ("rm -rf -- '/tmp/surmount-vendor-sync.x'", CmdOutput::ok("")),
        ]);
        assert!(
            sync(&mut fake)
                .unwrap_err()
                .message
                .contains("fast-forward failed")
        );
        assert!(fake.script.is_empty());
    }

    const LIVE: &str = r#"{"info":{"aaa-x":{"narHash":"sha256-x"},"bbb-y":null},"storeDir":"/nix/store","version":2}"#;

    #[test]
    fn rehearsal_parses_format_2_with_serde_json() {
        let closure = vec![
            "/nix/store/aaa-x".to_string(),
            "/nix/store/bbb-y".to_string(),
        ];
        let r = rehearsal_report(&closure, LIVE, &["/nix/store/bbb-y".to_string()]).unwrap();
        assert_eq!(
            r,
            Rehearsal {
                already_present: 1,
                would_copy: 1
            }
        );
        let err = rehearsal_report(&closure, LIVE, &["/nix/store/aaa-x".to_string()]).unwrap_err();
        assert!(err.message.contains("live-DB-valid and missing"), "{err}");
    }

    #[test]
    fn rehearsal_rejects_format_1_and_garbage() {
        let v1 = r#"{"/nix/store/aaa-x":{"narHash":"sha256-x"}}"#;
        assert!(
            valid_paths_format_2(v1)
                .unwrap_err()
                .message
                .contains("not --json-format 2")
        );
        assert!(valid_paths_format_2("[]").is_err());
        assert!(
            valid_paths_format_2("nope")
                .unwrap_err()
                .message
                .contains("does not parse")
        );
        let outside = rehearsal_report(&["/tmp/q".to_string()], LIVE, &[]).unwrap_err();
        assert!(outside.message.contains("outside /nix/store"));
    }

    #[test]
    fn copy_rehearsal_uses_vendor_store_and_json_format_2() {
        let mut fake = Fake::new(vec![
            (
                "--store '/mnt/hdd/projects/server/vendor/nix-store' path-info -r '/nix/store/top'",
                CmdOutput::ok("/nix/store/aaa-x\n/nix/store/bbb-y\n"),
            ),
            (
                "path-info --stdin --json --json-format 2",
                CmdOutput {
                    code: 1,
                    stdout: LIVE.into(),
                    stderr: String::new(),
                },
            ),
            ("while IFS= read -r p", CmdOutput::ok("/nix/store/bbb-y\n")),
        ]);
        let r = copy_rehearsal(&mut fake, &target(), VENDOR_STORE, "/nix/store/top").unwrap();
        assert_eq!(
            r,
            Rehearsal {
                already_present: 1,
                would_copy: 1
            }
        );
        assert!(
            fake.seen
                .iter()
                .all(|c| c.args.contains(&"root@surmount-1".to_string()))
        );
    }

    #[test]
    fn host_is_a_parameter() {
        let t = Target::new("surmount-2", Path::new("/k/id")).unwrap();
        assert_eq!(t.root(), "root@surmount-2");
        assert!(Target::new("bad host", Path::new("/k")).is_err());
        assert!(Target::new("-oProxyCommand=x", Path::new("/k")).is_err());
    }

    #[test]
    fn deploy_and_dry_run_differ_only_in_dry_activate() {
        let t = target();
        let extra = vec!["--debug-logs".to_string()];
        let live = deploy_rs_args(DeployMode::Deploy, &t, Path::new("/s"), &extra);
        let dry = deploy_rs_args(DeployMode::DryRun, &t, Path::new("/s"), &extra);
        let without: Vec<&String> = dry.iter().filter(|a| *a != "--dry-activate").collect();
        assert_eq!(without, live.iter().collect::<Vec<_>>());
        assert_eq!(dry.len(), live.len() + 1);
        assert!(!live.contains(&"--dry-activate".to_string()));
    }

    fn facts(pairs: &[(&str, &str, &str)], ec: i32, dry: &str) -> String {
        let mut s = String::new();
        for (r, l, c) in pairs {
            s.push_str(&format!("PAIR\t{r}\t{l}\t{c}\n"));
        }
        s.push_str(&format!("DRYEC\t{ec}\n{dry}\n"));
        s
    }

    #[test]
    fn preflight_same_ssh_paths_pass_without_sshd_restart() {
        let f = facts(
            &[
                ("sw/bin/sshd", "/nix/store/a", "/nix/store/a"),
                ("sw/bin/nscd", "", ""),
            ],
            0,
            "would restart the following units: nginx.service\nwould NOT stop the following units: x.service",
        );
        preflight_decide(&f).unwrap();
    }

    #[test]
    fn preflight_differing_ssh_paths_need_sshd_in_would_restart() {
        let pairs = [("sw/bin/sshd", "/nix/store/a", "/nix/store/b")];
        let err = preflight_decide(&facts(
            &pairs,
            0,
            "would restart the following units: nginx.service",
        ))
        .unwrap_err();
        assert!(err.message.contains("not in would restart"), "{err}");
        preflight_decide(&facts(
            &pairs,
            0,
            "would restart the following units: nginx.service,\n  sshd.service",
        ))
        .unwrap();
        let err = preflight_decide(&facts(&pairs, 0, "would restart the following units: sshd.service\nwould NOT restart the following units: sshd.service")).unwrap_err();
        assert!(err.message.contains("would NOT restart"), "{err}");
        let one_sided = [("sw/lib/libc.so.6", "", "/nix/store/c")];
        assert!(preflight_decide(&facts(&one_sided, 0, "")).is_err());
    }

    #[test]
    fn preflight_fails_closed_on_127_or_missing_facts() {
        assert!(
            preflight_decide(&facts(&[], 127, ""))
                .unwrap_err()
                .message
                .contains("could not run")
        );
        assert!(
            preflight_decide("PAIR\tsw/bin/sshd\ta\ta\n")
                .unwrap_err()
                .message
                .contains("incomplete")
        );
    }

    #[test]
    fn preflight_script_keeps_every_reactivation_and_ssh_check() {
        let s = preflight_script("/nix/store/cand");
        for needle in [
            "bin/switch-to-configuration\" ] ||",
            "deploy-rs-activate",
            "cannot be reactivated",
            "readlink -f /run/current-system",
            "dry-activate",
        ] {
            assert!(s.contains(needle), "{needle}");
        }
        for rel in SSH_CLASS_PATHS {
            assert!(s.contains(&sh_quote(rel)), "{rel}");
        }
    }

    /// Answers by content so a whole pipeline can run against it.
    struct Responder {
        seen: Vec<Cmd>,
    }

    impl Exec for Responder {
        fn run(&mut self, cmd: &Cmd) -> Result<CmdOutput, ToolError> {
            self.seen.push(cmd.clone());
            let t = text(cmd);
            let head = "1111111111111111111111111111111111111111";
            let out = if t.contains("symbolic-ref") {
                "main\n".into()
            } else if t.contains("rev-parse HEAD") {
                format!("{head}\n")
            } else if t.contains("find '/root/surmount-server/host-local'") {
                "a\n".into()
            } else if t
                .contains("build --no-link --print-out-paths 'path:/root/surmount-path-flake")
                || t.contains("path-info -r")
            {
                "/nix/store/aaaa-system\n".into()
            } else if t.contains("--json-format 2") {
                r#"{"info":{"aaaa-system":{"narSize":1}},"storeDir":"/nix/store","version":2}"#
                    .into()
            } else if t.contains("path-info -S") {
                "/nix/store/aaaa-system 100\n".into()
            } else if t.contains("df -B1") {
                "1000\n".into()
            } else if t.contains("PAIR") {
                "PAIR\tsw/bin/sshd\t/nix/store/s\t/nix/store/s\nDRYEC\t0\n".into()
            } else if t.contains("eval") {
                "/nix/store/aaaa-system".into()
            } else if t.contains("packages.") && t.contains("deploy-rs") {
                "/nix/store/dddd-deploy-rs\n".into()
            } else {
                String::new()
            };
            Ok(CmdOutput::ok(&out))
        }
    }

    fn pipeline_run(mode: DeployMode) -> Vec<Cmd> {
        let home = fresh_temp("pipeline-test-home").unwrap();
        std::fs::create_dir_all(home.join(".ssh")).unwrap();
        std::fs::create_dir_all(home.join(".local/share/surmount/host-local")).unwrap();
        std::fs::write(home.join(".local/share/surmount/host-local/a"), "").unwrap();
        std::fs::write(home.join(".ssh/id_ed25519"), "").unwrap();
        std::fs::write(home.join(".ssh/surmount-builder-1.nix-signing.sec"), "").unwrap();
        let h = home.display().to_string();
        let env = move |k: &str| (k == "HOME").then(|| h.clone());
        let cfg = PipelineConfig::resolve(
            PathBuf::from("/repo"),
            &["--host".into(), "surmount-2".into(), "--debug-logs".into()],
            &env,
        )
        .unwrap();
        let mut r = Responder { seen: Vec::new() };
        run_pipeline(&mut r, &cfg, mode).unwrap();
        std::fs::remove_dir_all(&home).unwrap();
        r.seen
    }

    /// Strip per-run temp names so two runs compare equal.
    fn normalized(cmds: &[Cmd]) -> Vec<String> {
        let tmp = std::env::temp_dir().display().to_string();
        cmds.iter()
            .map(|c| {
                text(c)
                    .split_whitespace()
                    .map(|w| if w.contains(&tmp) { "<tmp>" } else { w })
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect()
    }

    /// The rust 1.101.0 floor runs on the staged path: flake, which holds
    /// host-local, so host-local services (qemu-ga, splora) are checked.
    /// The .drv graph floor runs before the profile build (no outputs
    /// needed); the runtime closure floor runs after it. The profile path
    /// stays the last stdout line.
    #[test]
    fn vendor_build_floor_checks_the_staged_host_local_flake() {
        let cmds = pipeline_run(DeployMode::DryRun);
        let build = cmds
            .iter()
            .map(text)
            .find(|t| t.contains(&sh_quote(STAGED_PROFILE)))
            .expect("vendor-store build");
        let system = nix_system().unwrap();
        let graph = sh_quote(&format!(
            "{PATH_FLAKE_REF}#checks.{system}.rustc-floor-mail-vps-build-graph"
        ));
        let runtime = sh_quote(&format!(
            "{PATH_FLAKE_REF}#checks.{system}.rustc-floor-mail-vps"
        ));
        let i_stage = build
            .find("cp -a --no-preserve=ownership \"$host_local\"")
            .expect("host-local staged");
        let i_graph = build.find(&graph).expect("build-graph floor");
        let i_profile = build.find(&sh_quote(STAGED_PROFILE)).unwrap();
        let i_runtime = build.find(&runtime).expect("runtime floor");
        assert!(i_stage < i_graph, "floor runs on the staged flake");
        assert!(i_graph < i_profile, "graph floor before the profile build");
        assert!(
            i_profile < i_runtime,
            "runtime floor after the profile build"
        );
        let tail = &build[i_profile..];
        assert_eq!(
            tail.matches("--print-out-paths").count(),
            0,
            "only the profile build prints a path: {tail}"
        );
    }

    #[test]
    fn vendor_build_dest_eval_contracts_uses_vendor_store() {
        let cmds = pipeline_run(DeployMode::DryRun);
        let build = cmds
            .iter()
            .map(text)
            .find(|t| t.contains(&sh_quote(STAGED_PROFILE)))
            .expect("vendor-store build");
        let line = build
            .lines()
            .find(|l| l.contains("dest-eval-contracts"))
            .expect("dest-eval-contracts line");
        assert!(
            line.contains(VENDOR_STORE_FLAG),
            "missing VENDOR_STORE_FLAG: {line}"
        );
        assert!(
            line.contains("--option max-jobs 0"),
            "must stay max-jobs 0: {line}"
        );
    }

    #[test]
    fn pipeline_deploy_and_dry_run_differ_only_in_dry_activate() {
        let deploy = normalized(&pipeline_run(DeployMode::Deploy));
        let dry = normalized(&pipeline_run(DeployMode::DryRun));
        assert_eq!(deploy.len(), dry.len());
        let diffs: Vec<_> = deploy.iter().zip(&dry).filter(|(a, b)| a != b).collect();
        assert_eq!(diffs.len(), 1, "{diffs:?}");
        let (d, r) = diffs[0];
        assert_eq!(r.replace(" --dry-activate", ""), *d);
        assert!(d.contains("/nix/store/dddd-deploy-rs/bin/deploy"));
        for step in [
            "ps -eo comm,args",
            "rsync -a --delete",
            "runuser -u nixbuilder -- git -C",
            "rsync -a --no-owner --no-group",
            "--json-format 2",
            "path-info -S",
            "store sign -r",
            "copy --from",
            "unit-preflight:",
            "bus-relay-key-preflight:",
            "activation-secrets-preflight:",
            "dry-activate",
            "eval --builders --raw",
            "root@surmount-2",
            "--debug-logs",
        ] {
            assert!(
                deploy.iter().any(|c| c.contains(step)),
                "missing step {step}"
            );
        }
    }

    #[test]
    fn pipeline_dirty_tree_fails_before_any_remote_step() {
        let home = fresh_temp("pipeline-dirty-home").unwrap();
        std::fs::create_dir_all(home.join(".ssh")).unwrap();
        std::fs::create_dir_all(home.join(".local/share/surmount/host-local")).unwrap();
        std::fs::write(home.join(".ssh/id_ed25519"), "").unwrap();
        std::fs::write(home.join(".ssh/surmount-builder-1.nix-signing.sec"), "").unwrap();
        let h = home.display().to_string();
        let env = move |k: &str| (k == "HOME").then(|| h.clone());
        let cfg = PipelineConfig::resolve(PathBuf::from("/repo"), &[], &env).unwrap();
        let mut fake = Fake::new(vec![("status --porcelain", CmdOutput::ok(" M justfile\n"))]);
        let err = run_pipeline(&mut fake, &cfg, DeployMode::DryRun).unwrap_err();
        std::fs::remove_dir_all(&home).unwrap();
        assert!(
            err.to_string().contains("uncommitted tracked changes")
                && err.to_string().contains("untracked files"),
            "{err}"
        );
        assert_eq!(fake.seen.len(), 1);
        assert_eq!(fake.seen[0].program, "git");
    }

    #[test]
    fn host_arg_defaults_to_surmount_1() {
        let (h, rest) = split_host_arg(&["x".into()]).unwrap();
        assert_eq!((h.as_str(), rest), (DEFAULT_HOST, vec!["x".to_string()]));
        assert_eq!(
            split_host_arg(&["--host=surmount-2".into()]).unwrap().0,
            "surmount-2"
        );
        assert!(split_host_arg(&["--host".into()]).is_err());
    }

    #[test]
    fn rehearsal_args_parse_host_vendor_store_and_toplevel() {
        let a = parse_rehearsal_args(&["/nix/store/x".into()]).unwrap();
        assert_eq!(
            (a.host.as_str(), a.vendor_store.as_str()),
            (DEFAULT_HOST, VENDOR_STORE)
        );
        let a = parse_rehearsal_args(&[
            "--host".into(),
            "surmount-2".into(),
            "--vendor-store".into(),
            "/v".into(),
            "/nix/store/x".into(),
        ])
        .unwrap();
        assert_eq!(
            a,
            RehearsalArgs {
                host: "surmount-2".into(),
                vendor_store: "/v".into(),
                toplevel: "/nix/store/x".into()
            }
        );
        assert!(parse_rehearsal_args(&[]).is_err());
        assert!(parse_rehearsal_args(&["--bogus".into(), "/nix/store/x".into()]).is_err());
        assert!(parse_rehearsal_args(&["/nix/store/x".into(), "/nix/store/y".into()]).is_err());
    }

    #[test]
    fn vendor_store_flag_matches_vendor_store() {
        assert_eq!(VENDOR_STORE_FLAG, format!("--store {VENDOR_STORE}"));
    }

    #[test]
    fn staged_profile_is_the_path_flake_attr() {
        assert_eq!(STAGED_PROFILE, format!("path:{PATH_FLAKE}#{PROFILE_ATTR}"));
    }
}

#[cfg(test)]
#[path = "exec_stream_tests.rs"]
mod exec_stream_tests;
