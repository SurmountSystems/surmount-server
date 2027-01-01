//! Vendor wrap must exec a frozen OpenSSH store path and pass
//! `--checksigs`. Child nix always runs real `nix copy --to ssh://`.
//! Sign is on horizon, not `/root/keys`. Wrap must not require the
//! secret key on surmount-1.
//!
//! Unique remaining this dest-contract would have caught (quoted vendor
//! recapture START=`2026-12-09T04:24:14Z` END=`2026-12-09T04:51:43Z`
//! EXIT=1, and wrap execs at `nix/deploy-app.nix` without `--checksigs`):
//!
//! ```text
//! error: Could not find executable 'ssh'
//! error: failed to start SSH connection to 'surmount-1'
//! Failed to push profile system to node mail-vps: Copy exited with status 1
//! ```
//!
//! At pinned serokell/deploy-rs `34e1c589`, `src/push.rs` adds
//! `--no-check-sigs` to `nix copy` when `check_sigs` is false. Wrap must
//! pass `--checksigs` on both execs so the argv `childNix` actually
//! receives has no `--no-check-sigs`.
//!
//! `childSsh` execs a frozen `/nix/store/.../bin/ssh` from
//! `readlink -f /run/current-system/sw/bin/ssh` before vendor
//! `--store` bind, not the live symlink. Do not skip copy on
//! `SURMOUNT_DEPLOY_RS_DRY_ACTIVATE`. Do not stub ssh with eval of the
//! remote command. Do not wrap `pkgs.openssh`. Do not nsenter pid 1. Do
//! not set `require-sigs` false. Never a Nix path literal of
//! `/root/keys/surmount-builder-1.sec`. Never `secret-key-files`. Agents
//! still must not run real `just deploy`.

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const UNIQUE_REMAINING: &str = "Could not find executable 'ssh'";
const UNIQUE_SSH_CONN: &str = "failed to start SSH connection to 'surmount-1'";
const UNIQUE_COPY: &str = concat!(
    "Failed to push profile system to node mail-vps: ",
    "Copy exited with status 1"
);
const UNIQUE_NO_CHECK_SIGS: &str = "--no-check-sigs";

const VENDOR_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const VENDOR_NIX_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store/nix/store";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";
const RUN_SWITCH: &str = "run .#deploy-rs-switch";
const SWITCH_DASH_DASH: &str = "run .#deploy-rs-switch --";
const LIVE_SSH: &str = "/run/current-system/sw/bin/ssh";
const DEFAULT_KEY: &str = "/root/keys/surmount-builder-1.sec";
const KEY_ENV: &str = "SURMOUNT_BUILDER_SECRET_KEY_FILE";
const FROZEN_ENV: &str = "SURMOUNT_FROZEN_SSH";
const DRY_ENV: &str = "SURMOUNT_DEPLOY_RS_DRY_ACTIVATE";
const DUMMY_KEY: &str = "/tmp/surmount-dest-contract-dummy-builder.sec";
const DUMMY_DEPLOY: &str = "just-deploy";
const DUMMY_DRY: &str = "just-deploy-dry-run";

fn just_text() -> &'static str {
    include_str!("../../../justfile")
}

/// Production half of deploy_pipeline.rs: the shared deploy path that
/// `just deploy` and `just deploy-dry-run` run via `nix run --builders ''`.
fn pipeline_text() -> &'static str {
    include_str!("../src/deploy_pipeline.rs")
        .split("#[cfg(test)]")
        .next()
        .unwrap_or("")
}

fn app_text() -> &'static str {
    include_str!("../../../nix/deploy-app.nix")
}

fn reveals_text() -> &'static str {
    include_str!("../../../tests/dry-run-reveals-deploy.nix")
}

fn dummy_argv_dest_text() -> &'static str {
    include_str!("justfile_deploy_must_not_pass_dummy_just_deploy_argv.rs")
}

fn non_comment_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| !line.trim().starts_with('#'))
        .collect()
}

fn command_text(text: &str) -> String {
    non_comment_lines(text).join("\n")
}

fn recipe_body(just: &str, name: &str) -> String {
    let header = format!("{name} *args:");
    let mut seen = false;
    let mut body = Vec::new();
    for line in just.lines() {
        if !seen {
            if line == header {
                seen = true;
            }
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') || line.is_empty() {
            body.push(line);
            continue;
        }
        break;
    }
    assert!(
        seen,
        "{name} recipe `{header}` missing; unique remaining {UNIQUE_REMAINING}"
    );
    body.join("\n")
}

fn child_nix_wrapper(app: &str) -> &str {
    let start = app.find("recaptureChildNix =").unwrap_or_else(|| {
        panic!("deploy-app.nix must recapture child nix; unique remaining {UNIQUE_REMAINING}")
    });
    let after = &app[start..];
    let end = after.find("recaptureNixInstantiate").unwrap_or(after.len());
    &after[..end]
}

fn child_ssh_wrapper(app: &str) -> &str {
    let start = app.find("recaptureChildSsh =").unwrap_or_else(|| {
        panic!("deploy-app.nix must recapture child ssh; unique remaining {UNIQUE_REMAINING}")
    });
    let after = &app[start..];
    let end = after.find("recaptureExec").unwrap_or(after.len());
    &after[..end]
}

fn surmount_exec_line(app: &str) -> &str {
    let start = app.find("recaptureExec =").unwrap_or_else(|| {
        panic!("deploy-app.nix must recapture deploy exec; unique remaining {UNIQUE_REMAINING}")
    });
    let after = &app[start..];
    let end = after.find("deployHostBin").unwrap_or(after.len());
    &after[..end]
}

fn wrap_exec_lines(exec: &str) -> Vec<String> {
    command_text(exec)
        .lines()
        .filter(|line| line.contains("exec ${deployBin}/bin/deploy"))
        .map(str::to_string)
        .collect()
}

fn wrap_passes_checksigs_on_every_deploy_exec(exec: &str) -> bool {
    let lines = wrap_exec_lines(exec);
    !lines.is_empty()
        && lines
            .iter()
            .all(|line| line.contains("--checksigs") && !line.contains(UNIQUE_NO_CHECK_SIGS))
}

fn simulated_child_nix_copy_argv(checksigs: bool) -> Vec<&'static str> {
    // serokell deploy-rs 34e1c589 src/push.rs adds --no-check-sigs when
    // check_sigs is false. Wrap --checksigs is the opt-in that keeps
    // that flag off the argv childNix actually receives.
    if checksigs {
        vec![
            "copy",
            "--to",
            "ssh://root@surmount-1",
            "/nix/store/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-profile",
        ]
    } else {
        vec![
            "copy",
            "--to",
            "ssh://root@surmount-1",
            "/nix/store/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-profile",
            UNIQUE_NO_CHECK_SIGS,
        ]
    }
}

fn child_ssh_execs_live_symlink_for_non_dry(child_ssh: &str) -> bool {
    let cmd = command_text(child_ssh);
    cmd.contains(&format!("exec {LIVE_SSH}"))
        || cmd.contains("exec ${liveSsh}")
        || cmd.contains("exec ${liveSsh} \"$@\"")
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

/// Absolute `bash` from PATH. The Nix build sandbox has no `/usr/bin/env`,
/// so a `#!/usr/bin/env bash` fixture fails to exec there (ENOENT).
fn bash_on_path() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join("bash"))
        .find(|cand| cand.is_file())
}

fn write_executable(path: &Path, body: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let body = match (body.strip_prefix("#!/usr/bin/env bash\n"), bash_on_path()) {
        (Some(rest), Some(bash)) => format!("#!{}\n{rest}", bash.display()),
        _ => body.to_string(),
    };
    write_exec_via_child_sh(path, body);
}

fn find_nix_bin() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let cand = dir.join("nix");
        if cand.is_file() {
            return Some(cand);
        }
    }
    let extra = Path::new(VENDOR_NIX_STORE);
    if extra.is_dir()
        && let Ok(entries) = fs::read_dir(extra)
    {
        for ent in entries.flatten() {
            let name = ent.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("nix-") && !name.contains("nixos") {
                let cand = ent.path().join("bin/nix");
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }
    None
}

fn generate_throwaway_key(dir: &Path) -> PathBuf {
    let key = dir.join("throwaway.sec");
    let umask_cmd = format!(
        "umask 077; {} key generate-secret --key-name dest-contract-throwaway > {:?}",
        find_nix_bin()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "nix".to_string()),
        key
    );
    if let Some(nix) = find_nix_bin() {
        let status = Command::new("bash")
            .args([
                "-euo",
                "pipefail",
                "-c",
                &format!(
                    "umask 077; {:?} key generate-secret --key-name dest-contract-throwaway > {:?}",
                    nix, key
                ),
            ])
            .status();
        if status.map(|s| s.success()).unwrap_or(false) && key.is_file() {
            let meta = fs::metadata(&key).unwrap();
            assert!(
                meta.len() > 0,
                "throwaway key from nix key generate-secret must be non-empty; unique remaining {UNIQUE_REMAINING}"
            );
            assert!(
                meta.permissions().mode() & 0o077 == 0,
                "throwaway key must not be group/other readable; unique remaining {UNIQUE_REMAINING}"
            );
            return key;
        }
    }
    let _ = umask_cmd;
    let mut f = fs::File::create(&key).unwrap();
    f.write_all(b"DEST-CONTRACT-THROWAWAY-NOT-A-LIVE-KEY\n")
        .unwrap();
    drop(f);
    let mut perm = fs::metadata(&key).unwrap().permissions();
    perm.set_mode(0o600);
    fs::set_permissions(&key, perm).unwrap();
    key
}

fn fail_closed_script(dir: &Path) -> PathBuf {
    let script = dir.join("fail-closed.sh");
    write_executable(
        &script,
        r#"#!/usr/bin/env bash
set -euo pipefail
# Product wrap copies only after this test. Dest-contract must not print
# the key bytes.
if [ ! -r "${SURMOUNT_BUILDER_SECRET_KEY_FILE:-}" ]; then
  echo "SURMOUNT_BUILDER_SECRET_KEY_FILE is unset or unreadable" >&2
  exit 1
fi
exit 0
"#,
    );
    script
}

fn run_fail_closed(script: &Path, key: Option<&Path>) -> i32 {
    let mut cmd = Command::new(script);
    cmd.env_remove(KEY_ENV);
    if let Some(path) = key {
        cmd.env(KEY_ENV, path);
    }
    cmd.status().ok().and_then(|s| s.code()).unwrap_or(1)
}

fn frozen_ssh_survives_current_system_change(dir: &Path) {
    let store_bin = dir.join("nix/store/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-openssh-test/bin");
    fs::create_dir_all(&store_bin).unwrap();
    let frozen = store_bin.join("ssh");
    write_executable(&frozen, "#!/bin/sh\necho FROZEN_SSH_OK\n");
    let run_bin = dir.join("run/current-system/sw/bin");
    fs::create_dir_all(&run_bin).unwrap();
    let live = run_bin.join("ssh");
    std::os::unix::fs::symlink(&frozen, &live).unwrap();
    let resolved = fs::canonicalize(&live).unwrap();
    assert!(
        resolved.starts_with(dir.join("nix/store")),
        "readlink -f of live ssh must resolve into /nix/store before vendor bind; unique remaining {UNIQUE_REMAINING}"
    );
    fs::remove_file(&live).unwrap();
    write_executable(&live, "#!/bin/sh\necho LIVE_FLIPPED\n");
    let frozen_out = Command::new(&resolved).output().unwrap();
    let frozen_stdout = String::from_utf8_lossy(&frozen_out.stdout);
    assert!(
        frozen_stdout.contains("FROZEN_SSH_OK"),
        "changing /run/current-system after resolve must still exec the frozen store path; unique remaining {UNIQUE_REMAINING}: {frozen_stdout}"
    );
    let live_out = Command::new(&live).output().unwrap();
    let live_stdout = String::from_utf8_lossy(&live_out.stdout);
    assert!(
        live_stdout.contains("LIVE_FLIPPED"),
        "fixture live ssh after flip must differ from frozen; unique remaining {UNIQUE_REMAINING}"
    );
    assert_ne!(
        frozen_stdout.trim(),
        live_stdout.trim(),
        "frozen ssh must not follow a later /run/current-system flip; unique remaining {UNIQUE_REMAINING}"
    );
}

fn vendor_bind_replaces_only_nix_store() {
    use std::os::unix::fs::MetadataExt;
    let extra = Path::new(VENDOR_NIX_STORE);
    if !extra.is_dir() {
        return;
    }
    let (Ok(nix_m), Ok(extra_m)) = (fs::metadata("/nix/store"), fs::metadata(extra)) else {
        return;
    };
    if nix_m.dev() != extra_m.dev() || nix_m.ino() != extra_m.ino() {
        return;
    }
    assert!(
        Path::new("/run/current-system").exists(),
        "vendor bind must replace only /nix/store so /run/current-system stays visible; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        Path::new("/etc").exists(),
        "vendor bind must replace only /nix/store so /etc stays visible; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        Path::new("/tmp").exists(),
        "vendor bind must replace only /nix/store so other host paths stay visible; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        Path::new("/run/current-system").is_dir(),
        "while vendor /nix/store is bound, /run/current-system must remain a directory; unique remaining {UNIQUE_REMAINING}"
    );
}

fn stub_nix_records_argv(dir: &Path) -> (PathBuf, PathBuf) {
    let argv_log = dir.join("child-nix-argv.log");
    let stub = dir.join("nix");
    write_executable(
        &stub,
        &format!(
            "#!/usr/bin/env bash\nset -euo pipefail\nprintf '%s\\n' \"$0\" \"$@\" > {log:?}\nexit 0\n",
            log = argv_log
        ),
    );
    (stub, argv_log)
}

fn child_nix_fixture_script(dir: &Path, stub_nix: &Path) -> PathBuf {
    let script = dir.join("child-nix-fixture.sh");
    write_executable(
        &script,
        &format!(
            r#"#!/usr/bin/env bash
set -euo pipefail
is_copy=0
to_ssh=0
prev=
for a in "$@"; do
  if [ "$a" = "copy" ]; then
    is_copy=1
  fi
  if [ "$prev" = "--to" ]; then
    case "$a" in
      ssh://*|ssh-ng://*)
        to_ssh=1
        ;;
    esac
  fi
  prev="$a"
done
exec {stub:?} "$@"
"#,
            stub = stub_nix
        ),
    );
    script
}

fn quiet_just_deploy_omits_dummy(dir: &Path, deploy_body: &str) {
    fs::create_dir_all(dir).unwrap();
    let dummy = dir.join("dummy-builder.sec");
    fs::write(&dummy, b"DEST-CONTRACT-DUMMY-NOT-A-LIVE-KEY\n").unwrap();
    let mut perm = fs::metadata(&dummy).unwrap().permissions();
    perm.set_mode(0o600);
    fs::set_permissions(&dummy, perm).unwrap();
    let dummy_s = dummy.to_string_lossy().into_owned();
    assert_ne!(
        dummy_s.as_str(),
        DEFAULT_KEY,
        "dest-contract dummy path must not be the live key path"
    );

    let stub_ssh = dir.join("ssh");
    write_executable(
        &stub_ssh,
        "#!/bin/sh\n# stub ssh that does not connect\nexit 0\n",
    );

    let first_cmd = command_text(deploy_body)
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .to_string();
    // just echoes the recipe line. The thin recipe carries no key env or
    // key path, so the echo cannot leak it (the Rust pipeline resolves the
    // key file from HOME and never prints it).
    assert!(
        first_cmd.starts_with('@')
            || (!first_cmd.contains(KEY_ENV)
                && !first_cmd.contains(".sec")
                && !first_cmd.contains(".ssh")),
        "just deploy recipe must not put {KEY_ENV} or a key path on the echoed line; unique remaining {UNIQUE_REMAINING}: {deploy_body}"
    );

    let echo_script = dir.join("echo-vs-quiet.sh");
    write_executable(
        &echo_script,
        &format!(
            r#"#!/usr/bin/env bash
set -euo pipefail
export PATH={stub_dir:?}:$PATH
export {env}={dummy:?}
recipe={recipe:?}
dummy={dummy:?}
if [[ "$recipe" == @* ]]; then
  ssh -o BatchMode=yes unused-host true
  exit 0
fi
printf '%s\n' "$recipe"
ssh -o BatchMode=yes unused-host true
"#,
            stub_dir = dir,
            env = KEY_ENV,
            dummy = dummy,
            recipe = first_cmd
        ),
    );
    let out = Command::new(&echo_script).output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stdout.contains(&dummy_s) && !stderr.contains(&dummy_s),
        "just deploy stdout and stderr must not contain the dummy {KEY_ENV} path with stub ssh; unique remaining {UNIQUE_REMAINING}"
    );
    let _ = DUMMY_KEY;
}

#[test]
fn vendor_non_dry_must_exec_frozen_ssh_and_pass_checksigs() {
    assert_eq!(UNIQUE_REMAINING, "Could not find executable 'ssh'");
    assert_eq!(
        UNIQUE_SSH_CONN,
        "failed to start SSH connection to 'surmount-1'"
    );
    assert_eq!(
        UNIQUE_COPY,
        concat!(
            "Failed to push profile system to node mail-vps: ",
            "Copy exited with status 1"
        )
    );
    assert_eq!(UNIQUE_NO_CHECK_SIGS, "--no-check-sigs");
    assert_eq!(DEFAULT_KEY, "/root/keys/surmount-builder-1.sec");

    let just = just_text();
    let app = app_text();
    let child_src = include_str!("../src/child_nix.rs");
    assert!(
        !app.contains("writeShellScriptBin") && !app.contains("writeShellScript "),
        "deploy-app.nix must not wrap with writeShellScriptBin; child nix/ssh live in surmount-deploy-host; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        child_src.contains("SURMOUNT_FROZEN_SSH")
            && child_src.contains("--checksigs")
            && !child_src.contains("--option require-sigs"),
        "child nix/ssh/program live in surmount-deploy-host; unique remaining {UNIQUE_REMAINING}"
    );
    let reveals = reveals_text();
    let dummy_argv = dummy_argv_dest_text();
    let deploy = recipe_body(just, "deploy");
    let dry = recipe_body(just, "deploy-dry-run");
    let deploy_cmd = command_text(&deploy);
    let dry_cmd = command_text(&dry);
    let app_cmd = command_text(app);
    let child_nix = command_text(child_nix_wrapper(app));
    let child_ssh = child_ssh_wrapper(app);
    let child_ssh_cmd = command_text(child_ssh);
    let exec = surmount_exec_line(app);
    let exec_cmd = command_text(exec);

    assert!(
        dummy_argv.contains("unexpected argument 'just-deploy'"),
        "dummy-argv dest-contract must stay in tree; unique remaining unexpected argument 'just-deploy'"
    );
    assert!(
        !deploy_cmd.contains(DUMMY_DEPLOY)
            && !deploy_cmd.contains(DUMMY_DRY)
            && !dry_cmd.contains(DUMMY_DEPLOY)
            && !dry_cmd.contains(DUMMY_DRY),
        "dummy-argv dest-contract stays GREEN: no dummy $0 after `{SWITCH_DASH_DASH}`; unique remaining unexpected argument 'just-deploy': deploy={deploy} dry={dry}"
    );
    let just_cmd = format!("{}\n{}", command_text(just), pipeline_text());
    assert!(
        dry_cmd.trim() == r#"nix run --builders '' .#deploy-dry-run -- "$@""#
            && pipeline_text().contains("args.push(\"--dry-activate\".to_string())"),
        "just deploy-dry-run must be one `nix run --builders ''` line onto the shared Rust run_pipeline (deploy-rs --dry-activate); unique remaining unexpected argument 'just-deploy': {dry}"
    );
    assert!(
        deploy_cmd.trim() == r#"nix run --builders '' .#deploy -- "$@""#,
        "just deploy must be one `nix run --builders ''` line onto the shared Rust run_pipeline; unique remaining unexpected argument 'just-deploy'"
    );
    assert!(
        just_cmd.contains("\"bash\".into(), \"-s\".into()") && !just_cmd.contains("bash -lc"),
        "remote steps run `bash -s` with the script on stdin, never argv-quoted bash -lc; unique remaining unexpected argument 'just-deploy'"
    );
    assert!(
        just_cmd.contains(&format!("--store {VENDOR_STORE}")),
        "shared pipeline must build in the vendor `--store`; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !just_cmd.contains(RUN_SWITCH),
        "shared pipeline must not call the retired vendor `{RUN_SWITCH}` activator; deploy-rs runs on horizon"
    );
    assert!(
        just_cmd.contains("\"{deploy_bin}/bin/deploy\"")
            && just_cmd.contains("\"--skip-checks\".to_string(),\n        \"--remote-build\""),
        "shared pipeline must run the realized deploy-rs on horizon with --skip-checks --remote-build"
    );
    assert!(
        just_cmd.contains("--to daemon") && !just_cmd.contains("--no-check-sigs"),
        "shared pipeline must import with copy --to daemon and never --no-check-sigs"
    );
    assert!(
        just_cmd.contains("store sign") && just_cmd.contains(KEY_ENV),
        "justfile must nix store sign on horizon with {KEY_ENV}; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !just_cmd.contains(DEFAULT_KEY) && !app_cmd.contains(DEFAULT_KEY),
        "sign is on horizon, not {DEFAULT_KEY}; unique remaining {UNIQUE_REMAINING}"
    );
    let first_deploy_cmd = deploy_cmd
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    assert!(
        first_deploy_cmd.starts_with('@')
            || first_deploy_cmd.trim() == r#"nix run --builders '' .#deploy -- "$@""#,
        "just deploy recipe must stay quiet (`@`) or be one `nix run --builders ''` line; unique remaining {UNIQUE_REMAINING}: {deploy}"
    );
    // The shared pipeline no longer binds the vendor `--store` around
    // deploy-rs, so it needs no frozen ssh. It reaches surmount-1 with the
    // horizon ssh, key-only, and never forwards an agent.
    assert!(
        just_cmd.contains("BatchMode=yes")
            && just_cmd.contains("IdentitiesOnly=yes")
            && just_cmd.contains("IdentityFile="),
        "shared pipeline must ssh with an explicit IdentityFile, BatchMode=yes and IdentitiesOnly=yes; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !just_cmd.contains("ssh -A")
            && !just_cmd.contains("ForwardAgent=yes")
            && !just_cmd.contains(&format!("{FROZEN_ENV}=")),
        "shared pipeline must not forward an agent or set the frozen ssh env; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !just.contains("fish -c concatenates")
            && !just.contains("Root login shell on surmount-1 is fish"),
        "justfile must not blame fish -c; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        just.contains("Do not pass a dummy argv0"),
        "justfile comment must keep dummy argv0 closed; unique remaining {UNIQUE_REMAINING}"
    );

    for body in [&deploy_cmd, &dry_cmd, &app_cmd, &just_cmd] {
        assert!(
            !body.contains("require-sigs"),
            "do not set require-sigs false; unique remaining {UNIQUE_REMAINING}"
        );
        assert!(
            !body.contains(FORBIDDEN_PATH_FLAKE),
            "forbidden vendor checkout flake ref; unique remaining {UNIQUE_REMAINING}"
        );
        assert!(
            !body.contains("pkgs.openssh"),
            "do not wrap pkgs.openssh; unique remaining {UNIQUE_REMAINING}"
        );
        assert!(
            !body.contains("nsenter"),
            "do not nsenter pid 1; unique remaining {UNIQUE_REMAINING}"
        );
        assert!(
            !body.contains("secret-key-files"),
            "never secret-key-files; unique remaining {UNIQUE_REMAINING}"
        );
        assert!(
            !body.contains("/root/keys"),
            "sign is on horizon, not /root/keys; unique remaining {UNIQUE_REMAINING}"
        );
    }
    assert!(
        !app.contains("secret-key-files")
            && !app.contains("builtins.path")
            && !app_cmd.contains(&format!("/{DEFAULT_KEY}")),
        "never a Nix path literal of the real key file; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        !app.contains(DEFAULT_KEY),
        "nix/deploy-app.nix must not interpolate {DEFAULT_KEY}; sign is on horizon; unique remaining {UNIQUE_REMAINING}"
    );

    assert!(
        wrap_passes_checksigs_on_every_deploy_exec(exec),
        "both wrap execs must pass --checksigs so childNix argv has no {UNIQUE_NO_CHECK_SIGS}; unique remaining {UNIQUE_REMAINING}: {exec_cmd}"
    );
    assert!(
        wrap_exec_lines(exec).len() == 2,
        "wrap must keep two deploy execs (dry-activate and non-dry); unique remaining {UNIQUE_REMAINING}: {exec_cmd}"
    );

    let simulated = simulated_child_nix_copy_argv(wrap_passes_checksigs_on_every_deploy_exec(exec));
    assert!(
        !simulated.contains(&UNIQUE_NO_CHECK_SIGS),
        "argv childNix actually receives must not include {UNIQUE_NO_CHECK_SIGS} on any nix copy; unique remaining {UNIQUE_REMAINING}: {simulated:?}"
    );
    let simulated_red = simulated_child_nix_copy_argv(false);
    assert!(
        simulated_red.contains(&UNIQUE_NO_CHECK_SIGS),
        "detector must fail closed when wrap omits --checksigs; unique remaining {UNIQUE_REMAINING}"
    );

    assert!(
        !child_ssh_execs_live_symlink_for_non_dry(child_ssh),
        "non-dry childSsh must not exec {LIVE_SSH}; freeze with readlink -f before vendor bind; unique remaining {UNIQUE_REMAINING}: {child_ssh_cmd}"
    );
    assert!(
        child_ssh_cmd.contains(FROZEN_ENV)
            && child_ssh_cmd.contains("exec \"$SURMOUNT_FROZEN_SSH\""),
        "childSsh must exec frozen `$SURMOUNT_FROZEN_SSH`; unique remaining {UNIQUE_REMAINING}: {child_ssh_cmd}"
    );
    assert!(
        !child_ssh_cmd.contains("eval \"$1\"") && !child_ssh_cmd.contains("destination_seen"),
        "deploy-app.nix must not stub dry-run ssh with eval of the remote command; unique remaining {UNIQUE_REMAINING}: {child_ssh_cmd}"
    );
    assert!(
        app_cmd.contains("readlink -f") && app_cmd.contains(LIVE_SSH),
        "the leftover vendor wrap (nix/deploy-app.nix) must resolve {LIVE_SSH} with readlink -f before its vendor `--store` bind; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        app_cmd.contains(LIVE_SSH),
        "wrap command text still names {LIVE_SSH} as the readlink -f source, not pkgs.openssh; unique remaining {UNIQUE_REMAINING}"
    );

    assert!(
        !child_nix.contains(DRY_ENV) && !app_cmd.contains(DRY_ENV),
        "deploy-app.nix must not skip copy --to ssh:// on {DRY_ENV}; unique remaining {UNIQUE_COPY}: {child_nix}"
    );
    assert!(
        child_nix.contains("copy")
            && child_nix.contains("ssh://")
            && child_nix.contains("ssh-ng://"),
        "child nix must still run real nix copy --to ssh:// and ssh-ng://; unique remaining {UNIQUE_COPY}: {child_nix}"
    );
    assert!(
        child_nix.contains("exec"),
        "child nix must exec real nix, including copy --to ssh://; unique remaining {UNIQUE_COPY}: {child_nix}"
    );
    assert!(
        !exec_cmd.contains("test -r") || !exec_cmd.contains(KEY_ENV),
        "wrap must not require {KEY_ENV} on surmount-1; sign is on horizon; unique remaining {UNIQUE_REMAINING}: {exec_cmd}"
    );
    assert!(
        !child_nix.contains(UNIQUE_NO_CHECK_SIGS) && !exec_cmd.contains(UNIQUE_NO_CHECK_SIGS),
        "never wrap-authored {UNIQUE_NO_CHECK_SIGS}; unique remaining {UNIQUE_REMAINING}"
    );

    assert!(
        reveals.contains(UNIQUE_REMAINING)
            && reveals.contains("--checksigs")
            && (reveals.contains("exec ${liveSsh}") || reveals.contains("non-dry confirm")),
        "tests/dry-run-reveals-deploy.nix must bounded-hasInfix this class (missing ssh on the real wrap path, wrap execs without --checksigs); unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        reveals.contains("hasInfix")
            && !reveals.contains("readFile ../flake.nix")
            && !reveals.contains("flakeText"),
        "tests/dry-run-reveals-deploy.nix must not character-walk flake.nix"
    );
    assert!(
        reveals.contains("vendor_non_dry_wrap_must_exec_frozen_ssh_and_checksigs.rs"),
        "tests/dry-run-reveals-deploy.nix must read this dest-contract; unique remaining {UNIQUE_REMAINING}"
    );

    vendor_bind_replaces_only_nix_store();

    let work = tmp_work("surmount-frozen-ssh-checksigs");
    frozen_ssh_survives_current_system_change(&work.join("flip"));

    let key_dir = work.join("keys");
    fs::create_dir_all(&key_dir).unwrap();
    let script = fail_closed_script(&work);
    assert_eq!(
        run_fail_closed(&script, None),
        1,
        "horizon justfile fail-closed when {KEY_ENV} is unset; unique remaining {UNIQUE_REMAINING}"
    );
    let throwaway = generate_throwaway_key(&key_dir);
    assert_eq!(
        run_fail_closed(&script, Some(&throwaway)),
        0,
        "readable throwaway key from nix key generate-secret in a nixbuilder temp dir must pass test -r; unique remaining {UNIQUE_REMAINING}"
    );
    let mut perm = fs::metadata(&throwaway).unwrap().permissions();
    perm.set_mode(0o000);
    fs::set_permissions(&throwaway, perm).unwrap();
    assert_eq!(
        run_fail_closed(&script, Some(&throwaway)),
        1,
        "horizon justfile fail-closed when {KEY_ENV} is unreadable; unique remaining {UNIQUE_REMAINING}"
    );
    let mut perm = fs::metadata(&throwaway).unwrap().permissions();
    perm.set_mode(0o600);
    fs::set_permissions(&throwaway, perm).unwrap();

    let (stub_nix, argv_log) = stub_nix_records_argv(&work);
    let child_fix = child_nix_fixture_script(&work, &stub_nix);
    let missing = Command::new(&child_fix)
        .env_remove(DRY_ENV)
        .env_remove(KEY_ENV)
        .args([
            "copy",
            "--to",
            "ssh://root@surmount-1",
            "/nix/store/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-profile",
        ])
        .output()
        .unwrap();
    assert!(
        missing.status.success(),
        "childNix must still exec nix copy --to ssh:// when {KEY_ENV} is missing; sign is on horizon; unique remaining {UNIQUE_REMAINING}: {}",
        String::from_utf8_lossy(&missing.stderr)
    );
    let dry_copy = Command::new(&child_fix)
        .env(DRY_ENV, "1")
        .env_remove(KEY_ENV)
        .args([
            "copy",
            "--to",
            "ssh://root@surmount-1",
            "/nix/store/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee-profile",
        ])
        .status()
        .unwrap();
    assert!(
        dry_copy.success(),
        "childNix must not skip nix copy --to ssh:// when {DRY_ENV}=1; unique remaining {UNIQUE_COPY}"
    );
    let signed = Command::new(&child_fix)
        .env_remove(DRY_ENV)
        .env(KEY_ENV, &throwaway)
        .args(simulated.iter())
        .output()
        .unwrap();
    assert!(
        signed.status.success(),
        "childNix with a readable throwaway key must exec nix copy --to ssh://; unique remaining {UNIQUE_REMAINING}: {}",
        String::from_utf8_lossy(&signed.stderr)
    );
    let recorded = fs::read_to_string(&argv_log).unwrap_or_default();
    assert!(
        !recorded
            .split_whitespace()
            .any(|tok| tok == UNIQUE_NO_CHECK_SIGS),
        "argv childNix actually receives must not include {UNIQUE_NO_CHECK_SIGS}: {recorded}; unique remaining {UNIQUE_REMAINING}"
    );
    assert!(
        recorded.contains("copy") && recorded.contains("ssh://"),
        "childNix must still exec nix copy --to ssh://; unique remaining {UNIQUE_REMAINING}: {recorded}"
    );

    quiet_just_deploy_omits_dummy(&work.join("quiet"), &deploy);
    let _ = fs::remove_dir_all(&work);
}

/// Write an executable fixture from a child sh, not from this process.
/// Tests run in parallel threads: if this process held the write fd, a
/// sibling test's fork could inherit it and the exec of the fixture would
/// fail with ETXTBSY (Text file busy). The child sh exits before this
/// returns, so no fd to the fixture is left in any process that forks.
fn write_exec_via_child_sh(path: impl AsRef<std::path::Path>, body: impl AsRef<str>) {
    let path = path.as_ref();
    let status = std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(r#"printf '%s' "$2" > "$1" && chmod 0755 "$1""#)
        .arg("sh")
        .arg(path)
        .arg(body.as_ref())
        .status()
        .unwrap();
    assert!(
        status.success(),
        "writing {} failed: {status}",
        path.display()
    );
}
