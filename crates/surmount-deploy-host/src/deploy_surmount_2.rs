//! `just deploy surmount-2` / `just deploy-dry-run surmount-2`.
//!
//! surmount-2 has no vendor checkout, no nixbuilder user and no vendor
//! store, and surmount-1 (the mail host build machine) may be down. So:
//!
//! 1. local key and `host-local-surmount-2` validation;
//! 2. clean tree on a branch (fail closed on dirty or detached HEAD), then
//!    `git verify-commit HEAD` (fail closed on unsigned or unverified HEAD);
//! 3. `git archive` of HEAD (tracked files only: never `target/`, `.git`);
//! 4. stage a 0700 path: flake on horizon: archive + `host-local-surmount-2`;
//! 5. send the archive and the overlay to surmount-2, stage the same path:
//!    flake there, build the activatable profile into surmount-2's daemon
//!    store with GC root `surmount-2-activatable`, root the toplevel;
//! 6. the closure stays on surmount-2 (no signing for, or copy back to,
//!    horizon, and no horizon GC roots);
//! 7. horizon eval of the staged profile equals the activatable;
//! 8. preflight (read-only dry-activate facts) on surmount-2;
//! 9. deploy-rs from the horizon staged path flake, node `surmount-2`.
//!
//! Deploy and dry run run every step identically; only the deploy-rs
//! `--dry-activate` flag (in `deploy_rs_args_for`) differs.

use std::path::Path;

use crate::bus_relay_key_preflight::{
    activation_secrets_preflight_script, bus_relay_key_preflight_script,
};
use crate::deploy_pipeline::{
    Cmd, DeployMode, DeployTarget, Exec, PipelineConfig, TempDirs, bash_stdin, checked,
    checked_stream_stderr, deploy_rs_args_for, fresh_temp, nix_system, preflight,
    require_clean_branch, sh_quote, validate_local,
};
use crate::error::ToolError;
use crate::nix_mount_preflight::{
    auto_sync_dest_nix, log_deploy_rs_rollback_state, nix_mount_preflight,
};
use crate::runtime_closure_preflight::runtime_closure_preflight;
use crate::surmount_2_rustc_floor::rustc_floor_script;
use crate::surmount_2_system_features::REMOTE_SYSTEM_FEATURES;

/// Overlay directory name inside the repo and inside the staged flake.
/// Where surmount-2 unpacks the HEAD archive.
pub const REMOTE_SRC: &str = "/root/surmount-2-src";
/// Where the overlay lands on surmount-2 before staging.
pub const REMOTE_HOST_LOCAL: &str = "/root/surmount-2-host-local";
/// Staged path: flake on surmount-2.
pub const REMOTE_STAGE: &str = "/root/surmount-2-path-flake";
/// Uploaded HEAD archive on surmount-2.
pub const REMOTE_TAR: &str = "/root/surmount-2-src.tar";
/// GC root of the activatable profile on surmount-2.
pub const REMOTE_ACTIVATABLE_ROOT: &str =
    "/nix/var/nix/gcroots/per-user/root/surmount-2-activatable";
/// GC root of the toplevel on surmount-2.
pub const REMOTE_TOPLEVEL_ROOT: &str = "/nix/var/nix/gcroots/per-user/root/surmount-2-toplevel";

const PROFILE_ATTR: &str = "deploy.nodes.surmount-2.profiles.system.path";
const NIXF: &str = "--extra-experimental-features 'nix-command flakes'";

/// Bash that stages a 0700 path: flake for surmount-2: SRC (a `git archive`
/// tree or any checkout) copied without `target/`, `.git`, `vendor/` and
/// `result*`, then HOST_LOCAL copied to `STAGING/host-local-surmount-2`.
/// Fails closed when the overlay holds no usable SSH public key
/// (`authorized_keys`, `*.pub`, or an inline key in `default.nix`).
pub fn stage_surmount_2_path_flake_script(
    src: &Path,
    staging: &Path,
    host_local: &Path,
    excludes: &Path,
) -> String {
    format!(
        r#"set -eu
set -o pipefail
src={src}
staging={staging}
host_local={hl}
excludes={ex}
if [ ! -d "$src" ]; then
  echo "source tree is not a directory: $src" >&2
  exit 1
fi
if [ ! -r "$excludes" ]; then
  echo "rsync exclude list is not readable: $excludes" >&2
  exit 1
fi
if [ ! -d "$host_local" ]; then
  echo "host-local-surmount-2 dir missing or not a directory: $host_local" >&2
  exit 1
fi
key_re='^(ssh-(ed25519|rsa)|ecdsa-sha2-nistp(256|384|521)|sk-ssh-ed25519@openssh.com|sk-ecdsa-sha2-nistp256@openssh.com) '
inline_re='"(ssh-(ed25519|rsa)|ecdsa-sha2-nistp(256|384|521)|sk-ssh-ed25519@openssh.com|sk-ecdsa-sha2-nistp256@openssh.com) '
keys=0
for f in "$host_local"/authorized_keys "$host_local"/*.pub "$host_local"/authorized_keys.*; do
  if [ -f "$f" ] && grep -E -q "$key_re" "$f"; then keys=1; fi
done
if [ -f "$host_local/default.nix" ] && grep -E -q "$inline_re" "$host_local/default.nix"; then keys=1; fi
if [ "$keys" -ne 1 ]; then
  echo "lockout risk: no usable SSH authorized key under $host_local" >&2
  exit 1
fi
umask 077
if command -v rsync >/dev/null 2>&1; then
  mkdir -p -- "$staging"
  chmod 0700 -- "$staging"
  rsync -a --no-owner --no-group --delete --delete-excluded \
    --exclude-from="$excludes" \
    --exclude /host-local/ \
    --exclude /host-local-surmount-2/ \
    "$src"/ "$staging"/
else
  rm -rf -- "$staging"
  mkdir -p -- "$staging"
  chmod 0700 -- "$staging"
  filtered=$(mktemp)
  trap 'rm -f -- "$filtered"' EXIT
  {{ grep -E -v '^[[:space:]]*(#|$)' "$excludes" || true; }} | while IFS= read -r line || [ -n "$line" ]; do
    case "$line" in
      */) line=${{line%/}} ;;
    esac
    printf '%s\n' "$line"
  done > "$filtered"
  tar -C "$src" --exclude-from="$filtered" --exclude=host-local --exclude=host-local-surmount-2 --wildcards -cf - . \
    | tar -C "$staging" --no-same-owner -xf -
fi
chmod 0700 -- "$staging"
rm -rf -- "$staging/host-local-surmount-2"
cp -a --no-preserve=ownership "$host_local" "$staging/host-local-surmount-2"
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
        src = sh_quote(&src.to_string_lossy()),
        staging = sh_quote(&staging.to_string_lossy()),
        hl = sh_quote(&host_local.to_string_lossy()),
        ex = sh_quote(&excludes.to_string_lossy()),
    )
}

fn tar_dir(dir: &Path, out: &Path) -> Cmd {
    Cmd::new(
        "tar",
        &[
            "-C",
            &dir.to_string_lossy(),
            "-cf",
            &out.to_string_lossy(),
            ".",
        ],
    )
}

fn scp_to(cfg: &PipelineConfig, from: &Path, to: &str) -> Cmd {
    let t = &cfg.target;
    let mut args = t.ssh_opts();
    args.extend([
        from.to_string_lossy().into_owned(),
        format!("{}:{to}", t.root()),
    ]);
    Cmd {
        program: "scp".into(),
        args,
        ..Cmd::default()
    }
}

fn last_store_path(out: &str, what: &str) -> Result<String, ToolError> {
    let path = out
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .to_string();
    if !path.starts_with("/nix/store/") {
        return Err(ToolError::fail(format!(
            "deploy: {what} printed no /nix/store path"
        )));
    }
    Ok(path)
}

/// Builds and gates run only on signature-verified commits: `git
/// verify-commit HEAD` must succeed before staging or touching surmount-2.
fn require_verified_head(exec: &mut dyn Exec, repo: &Path) -> Result<(), ToolError> {
    let mut cmd = Cmd::new("git", &["verify-commit", "HEAD"]);
    cmd.dir = Some(repo.to_path_buf());
    let out = exec.run(&cmd)?;
    if out.code != 0 {
        let mut reason = out.stderr.trim_end().to_string();
        if reason.is_empty() {
            reason = out.stdout.trim_end().to_string();
        }
        return Err(ToolError::fail(format!(
            "deploy: git verify-commit HEAD failed (exit {}); HEAD is unsigned or its signature is not verified, nothing is staged or deployed\n{reason}",
            out.code
        )));
    }
    Ok(())
}

/// Bootloader preflight on surmount-2 (live deploy 2026-12-20 failed with
/// "Failed to read systemd-boot version from <systemd>/lib/systemd/boot/efi/
/// systemd-bootx64.efi: No such file or directory", which dry-activate never
/// reaches). Reads the candidate toplevel's `bin/switch-to-configuration`
/// wrapper for `INSTALL_BOOTLOADER`, reads that installer, and for every
/// `--systemd <dir>` it passes (Lanzaboote `lzbt`) requires
/// `<dir>/lib/systemd/boot/efi/systemd-bootx64.efi` to exist and be non-empty.
/// An installer that passes no `--systemd` (for example GRUB) has nothing to
/// check. Fails closed when the wrapper or installer cannot be read.
pub fn bootloader_preflight_script(toplevel: &str) -> String {
    format!(
        r#"toplevel={tl}
fail() {{ echo "bootloader-preflight: $*" >&2; exit 1; }}
toplevel=$(readlink -f "$toplevel") || fail "cannot resolve toplevel"
wrapper="$toplevel/bin/switch-to-configuration"
[ -r "$wrapper" ] || fail "candidate has no readable bin/switch-to-configuration"
installer=$(sed -n "s/^export INSTALL_BOOTLOADER='\\([^']*\\)'.*/\\1/p" "$wrapper" | head -n 1)
[ -n "$installer" ] || fail "bin/switch-to-configuration names no INSTALL_BOOTLOADER"
[ -r "$installer" ] || fail "bootloader installer is not readable: $installer"
systemds=$(grep -aoE -- '--systemd[= ]+/[^[:space:]]+' "$installer" | tr -d '\047"' | sed -E 's/^--systemd[= ]+//' | sort -u || true)
sb_keys=$(grep -aoE -- "--(public|private)-key[= ]+[\"']?/[^[:space:]\"']+" "$installer" | tr -d '\047"' | sed -E 's/^--(public|private)-key[= ]+//' | sort -u || true)
for sk in $sb_keys; do
  [ -f "$sk" ] || fail "bootloader installer $installer reads Secure Boot key $sk, which is missing (autoGenerateKeys is disabled; check /var/lib/sbctl or run sbctl create-keys)"
  [ -s "$sk" ] || fail "bootloader installer $installer reads Secure Boot key $sk, which is empty (check /var/lib/sbctl)"
done
if [ -z "$systemds" ]; then
  echo "bootloader-preflight: installer $installer reads no --systemd directory; nothing to check"
  exit 0
fi
for sd in $systemds; do
  efi="$sd/lib/systemd/boot/efi/systemd-bootx64.efi"
  [ -f "$efi" ] || fail "bootloader installer $installer reads $efi, which is missing (the systemd package was built without its bootloader files)"
  [ -s "$efi" ] || fail "bootloader installer $installer reads $efi, which is empty"
done
echo "bootloader-preflight: systemd-bootx64.efi present for: $(echo $systemds)"
"#,
        tl = sh_quote(toplevel),
    )
}

/// Run the bootloader preflight for the rooted toplevel on TARGET.
fn bootloader_preflight(
    exec: &mut dyn Exec,
    target: &crate::deploy_pipeline::Target,
    toplevel_root: &str,
) -> Result<(), ToolError> {
    let out = checked(
        exec,
        &target.bash(&bootloader_preflight_script(toplevel_root)),
        "bootloader preflight",
    )?;
    print!("{out}");
    Ok(())
}
/// Systemd unit preflight on surmount-2 (live deploy 2026-12-20 failed with
/// "systemd-boot-random-seed.service: Service has no ExecStart=, ExecStop=,
/// or SuccessAction=. Refusing.", which dry-activate never reaches).
/// Scans every `.service` in `<toplevel>/etc/systemd/system`, skipping masked
/// units (symlink to /dev/null) and templates (`name@.service`). Fails on a
/// broken symlink, and fails when the unit plus its `<unit>.d/*.conf` and
/// `service.d/*.conf` drop-ins define none of `ExecStart=`, `ExecStop=` or
/// `SuccessAction=`. Fails closed when the unit directory is missing.
pub fn unit_preflight_script(toplevel: &str) -> String {
    format!(
        r#"toplevel={tl}
fail() {{ echo "unit-preflight: $*" >&2; exit 1; }}
toplevel=$(readlink -f "$toplevel") || fail "cannot resolve toplevel"
if [ -L "$toplevel/system" ]; then
  sys_target=$(readlink -f "$toplevel/system") || fail "cannot resolve toplevel/system"
  toplevel=$(dirname "$sys_target")
fi
units="$toplevel/etc/systemd/system"
[ -d "$units" ] || fail "candidate has no etc/systemd/system"
bad=0
checked_units=0
for link in "$units"/* "$units"/*.wants/* "$units"/*.requires/*; do
  if [ -L "$link" ] && [ ! -e "$link" ] && [ "$(readlink "$link")" != /dev/null ]; then
    echo "unit-preflight: broken unit symlink $link -> $(readlink "$link")" >&2
    bad=1
  fi
done
for u in "$units"/*.service; do
  [ -e "$u" ] || continue
  name=${{u##*/}}
  case "$name" in *@.*) continue ;; esac
  if [ -L "$u" ] && [ "$(readlink -f "$u")" = /dev/null ]; then continue; fi
  checked_units=$((checked_units + 1))
  found=0
  for f in "$u" "$units/$name.d"/*.conf "$units/service.d"/*.conf; do
    [ -f "$f" ] || continue
    if grep -qE '^[[:space:]]*(ExecStart|ExecStop|SuccessAction)=' "$f"; then found=1; break; fi
  done
  if [ "$found" -eq 0 ]; then
    echo "unit-preflight: $name has no ExecStart=, ExecStop=, or SuccessAction= (systemd refuses to start it)" >&2
    bad=1
  fi
done
[ "$bad" -eq 0 ] || exit 1
[ "$checked_units" -gt 0 ] || fail "no .service units found under $units"
echo "unit-preflight: $checked_units service units checked, all have ExecStart=, ExecStop=, or SuccessAction="
"#,
        tl = sh_quote(toplevel),
    )
}

/// Run the unit preflight for the rooted toplevel (or activatable profile)
/// on TARGET and print its success line.
pub(crate) fn unit_preflight(
    exec: &mut dyn Exec,
    target: &crate::deploy_pipeline::Target,
    toplevel_root: &str,
) -> Result<(), ToolError> {
    let out = checked(
        exec,
        &target.bash(&unit_preflight_script(toplevel_root)),
        "unit preflight",
    )?;
    print!("{out}");
    Ok(())
}

/// Run the bus-relay HMAC and Ed25519 key preflight for the rooted toplevel
/// (or activatable profile) on TARGET.
pub(crate) fn bus_relay_key_preflight(
    exec: &mut dyn Exec,
    target: &crate::deploy_pipeline::Target,
    toplevel_root: &str,
) -> Result<(), ToolError> {
    let out = checked(
        exec,
        &target.bash(&bus_relay_key_preflight_script(toplevel_root)),
        "bus-relay key preflight",
    )?;
    print!("{out}");
    Ok(())
}

/// Run the activation-time secret, key, and unit credential/env preflight for
/// the rooted toplevel (or activatable profile) on TARGET.
pub(crate) fn activation_secrets_preflight(
    exec: &mut dyn Exec,
    target: &crate::deploy_pipeline::Target,
    toplevel_root: &str,
) -> Result<(), ToolError> {
    let out = checked(
        exec,
        &target.bash(&activation_secrets_preflight_script(toplevel_root)),
        "activation secrets preflight",
    )?;
    print!("{out}");
    Ok(())
}

/// Local bash after the toplevel GC root. The script SSHes to surmount-2;
/// wrapping it in Target::bash would nest SSH.
fn rustc_floor(exec: &mut dyn Exec, toplevel_root: &str) -> Result<(), ToolError> {
    let out = checked(
        exec,
        &bash_stdin(&rustc_floor_script(toplevel_root)),
        "rustc floor",
    )?;
    print!("{out}");
    Ok(())
}

/// The surmount-2 deploy. See the module docs for the steps.
pub fn run_surmount_2_pipeline(
    exec: &mut dyn Exec,
    cfg: &PipelineConfig,
    mode: DeployMode,
) -> Result<(), ToolError> {
    let t = &cfg.target;
    validate_local(cfg)?;
    let head = require_clean_branch(exec, &cfg.repo)?;
    require_verified_head(exec, &cfg.repo)?;

    let mut temps = TempDirs(Vec::new());
    let work = fresh_temp("surmount-2-deploy")?;
    temps.0.push(work.clone());
    let src = work.join("src");
    let stage = work.join("stage");
    let src_tar = work.join("src.tar");
    let hl_tar = work.join("host-local-surmount-2.tar");
    std::fs::create_dir(&src)
        .map_err(|e| ToolError::fail(format!("deploy: create {}: {e}", src.display())))?;

    // HEAD archive: tracked files of the commit only.
    let repo = cfg.repo.display().to_string();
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
                &src_tar.to_string_lossy(),
                &head,
            ],
        ),
        "git archive",
    )?;
    checked(
        exec,
        &Cmd::new(
            "tar",
            &[
                "-xf",
                &src_tar.to_string_lossy(),
                "-C",
                &src.to_string_lossy(),
            ],
        ),
        "tar -x",
    )?;

    // Stage on horizon.
    let excludes = src.join("nix/path-flake-rsync-excludes.txt");
    let stage_script =
        stage_surmount_2_path_flake_script(&src, &stage, &cfg.host_local_src, &excludes);
    checked(
        exec,
        &bash_stdin(&stage_script),
        "stage surmount-2 path flake on horizon",
    )?;

    // Send archive and overlay to surmount-2 and stage there.
    checked(
        exec,
        &tar_dir(&cfg.host_local_src, &hl_tar),
        "tar host-local-surmount-2",
    )?;
    checked(exec, &scp_to(cfg, &src_tar, REMOTE_TAR), "scp HEAD archive")?;
    checked(
        exec,
        &scp_to(cfg, &hl_tar, "/root/surmount-2-host-local.tar"),
        "scp host-local-surmount-2",
    )?;
    let remote_stage = stage_surmount_2_path_flake_script(
        Path::new(REMOTE_SRC),
        Path::new(REMOTE_STAGE),
        Path::new(REMOTE_HOST_LOCAL),
        Path::new(&format!("{REMOTE_SRC}/nix/path-flake-rsync-excludes.txt")),
    );
    let mut script = format!(
        "rm -rf -- {src} {hl}\nmkdir -p -- {src} {hl}\nchmod 0700 -- {src} {hl}\ntar -xf {tar} -C {src}\ntar -xf /root/surmount-2-host-local.tar -C {hl}\nrm -f -- {tar} /root/surmount-2-host-local.tar\n",
        src = sh_quote(REMOTE_SRC),
        hl = sh_quote(REMOTE_HOST_LOCAL),
        tar = sh_quote(REMOTE_TAR),
    );
    script.push_str(&remote_stage);
    let system = nix_system()?;
    script.push_str(&format!(
        "nix {NIXF} --option builders '' build --no-link {graph}\n",
        graph = sh_quote(&format!(
            "path:{REMOTE_STAGE}#checks.{system}.rustc-floor-surmount-2-build-graph"
        )),
    ));
    // dest dest-eval dest dest-eval-contracts is instantiate-only. Dest
    // client 0 stays on this attr, not on dest dest-eval dest graph.
    // --no-link with no --print-out-paths; the profile path stays last.
    script.push_str(&format!(
        "nix {NIXF} --option builders '' --option max-jobs 0 --option cores 0 build --no-link {contracts}\n",
        contracts = sh_quote(&format!(
            "path:{REMOTE_STAGE}#checks.{system}.dest-eval-contracts"
        )),
    ));
    script.push_str(&format!(
        "nix {NIXF} build --option system-features {features} --print-out-paths --out-link {root} {attr}\n",
        features = sh_quote(REMOTE_SYSTEM_FEATURES),
        root = sh_quote(REMOTE_ACTIVATABLE_ROOT),
        attr = sh_quote(&format!("path:{REMOTE_STAGE}#{PROFILE_ATTR}")),
    ));
    let out = checked_stream_stderr(exec, &t.bash(&script), "surmount-2 build")?;
    let activatable = last_store_path(&out, "surmount-2 build")?;

    // The activatable profile links `system` to <toplevel>/system.
    let tl_script = format!(
        "toplevel=$(dirname \"$(readlink -f {root}/system)\")\ncase \"$toplevel\" in /nix/store/*-nixos-system-surmount-2-*) ;; *) echo \"deploy: toplevel not found under the activatable profile: $toplevel\" >&2; exit 1 ;; esac\nln -sfn -- \"$toplevel\" {tl}\nprintf '%s\\n' \"$toplevel\"\n",
        root = sh_quote(REMOTE_ACTIVATABLE_ROOT),
        tl = sh_quote(REMOTE_TOPLEVEL_ROOT),
    );
    let out = checked(exec, &t.bash(&tl_script), "surmount-2 toplevel root")?;
    let toplevel = last_store_path(&out, "surmount-2 toplevel")?;
    println!("{activatable}");

    // Bootloader installer inputs exist on surmount-2 (dry run and deploy).
    bootloader_preflight(exec, t, REMOTE_TOPLEVEL_ROOT)?;
    // Same call for dry-run and deploy. No DeployMode branch.
    auto_sync_dest_nix(
        exec,
        t,
        REMOTE_TOPLEVEL_ROOT,
        &activatable,
        &toplevel,
        REMOTE_STAGE,
        REMOTE_SYSTEM_FEATURES,
    )?;
    nix_mount_preflight(exec, t, REMOTE_TOPLEVEL_ROOT, &activatable)?;
    runtime_closure_preflight(exec, t, REMOTE_TOPLEVEL_ROOT)?;
    unit_preflight(exec, t, REMOTE_TOPLEVEL_ROOT)?;
    bus_relay_key_preflight(exec, t, REMOTE_TOPLEVEL_ROOT)?;
    activation_secrets_preflight(exec, t, REMOTE_TOPLEVEL_ROOT)?;
    rustc_floor(exec, REMOTE_TOPLEVEL_ROOT)?;

    // The closure stays on surmount-2, rooted there: nothing is signed for
    // or copied back to horizon, and horizon pins no surmount-2 GC roots.

    // Horizon eval of the staged profile equals the activatable.
    let stage_s = stage.to_string_lossy().into_owned();
    let evaluated = checked(
        exec,
        &Cmd::new(
            "nix",
            &[
                "--extra-experimental-features",
                "nix-command flakes",
                "eval",
                "--builders",
                "",
                "--raw",
                &format!("path:{stage_s}#{PROFILE_ATTR}"),
            ],
        ),
        "horizon eval",
    )?;
    if evaluated.trim() != activatable {
        return Err(ToolError::fail(format!(
            "deploy: horizon-staged evaluated profile path {} does not equal activatable {activatable}",
            evaluated.trim()
        )));
    }

    preflight(exec, t, &activatable)?;

    let nix_system = nix_system()?;
    let deploy_bin = checked(
        exec,
        &Cmd::new(
            "nix",
            &[
                "--extra-experimental-features",
                "nix-command flakes",
                "build",
                "--builders",
                "",
                "--no-link",
                "--print-out-paths",
                &format!("path:{stage_s}#packages.{nix_system}.deploy-rs"),
            ],
        ),
        "build deploy-rs",
    )?
    .trim()
    .to_string();
    let run = Cmd {
        program: format!("{deploy_bin}/bin/deploy"),
        args: deploy_rs_args_for(DeployTarget::Surmount2, mode, t, &stage, &cfg.extra),
        env: vec![("NIX_CONFIG".into(), "builders =".into())],
        ..Cmd::default()
    };
    checked(
        exec,
        &t.bash("mkdir -p -- /run/deploy-rs"),
        "mkdir /run/deploy-rs",
    )?;
    let code = exec.stream(&run)?;
    drop(temps);
    if code != 0 {
        return log_deploy_rs_rollback_state(exec, t, code);
    }
    Ok(())
}
