//! `nix_mount_preflight` for `just deploy surmount-2` / `just deploy-dry-run
//! surmount-2`.
//!
//! Inspects the rooted toplevel `nix.mount` / fstab bind of `/nix` from
//! `/mnt/hdd/nix`. Decision is in Rust (unit `What=`, fstab, and
//! `fileSystems."/nix".device`). Dry-run and deploy share one call site
//! next to `bootloader_preflight`. When live `/nix` SOURCE is already that
//! backing, skip fail-closed (live dest 2026-12-23). Otherwise fail closed
//! unless the activatable, toplevel, current-system, nix db, and rollback
//! nix / nix-env / previous profile exist under the backing store.

use std::fs;
use std::path::{Path, PathBuf};

use crate::deploy_pipeline::{Exec, Target, checked, sh_quote};
use crate::error::ToolError;

/// HDD Nix backing that dest `fileSystems."/nix"` binds.
pub const NIX_HDD_BACKING: &str = "/mnt/hdd/nix";

const HOST_LOCAL_HARDWARE: &str = "/root/surmount-2-host-local/hardware-configuration.nix";

/// Outcome of [`evaluate_nix_mount_preflight`]. Fail-closed is [`Err`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NixMountPreflightOutcome {
    /// Live `/nix` is already the backing, or the candidate has no HDD bind.
    Skip { message: String },
    /// Bind is planned, live `/nix` is not yet that backing, closures exist.
    Pass { message: String },
}

/// Local fixture (tests) or gathered dest facts mapped onto a tree.
pub struct NixMountPreflightLayout {
    pub toplevel: PathBuf,
    pub live_nix_source: String,
    pub backing: PathBuf,
    pub activatable: String,
    pub toplevel_store: String,
    pub current_system: String,
    pub rollback_nix: String,
    pub rollback_nix_env: String,
    pub previous_profile_store: String,
    pub filesystems_nix: String,
}

struct NixMountFacts {
    bind_source: Option<String>,
    live_nix_source: String,
    missing_paths: Vec<String>,
}

/// Parse `What=`, fstab `/nix`, and `fileSystems."/nix".device`.
pub fn parse_nix_bind_source(unit: &str, fstab: &str, filesystems_nix: &str) -> Option<String> {
    parse_unit_what(unit)
        .or_else(|| parse_fstab_nix(fstab))
        .or_else(|| parse_filesystems_nix_device(filesystems_nix))
}

/// Fail closed unless the HDD bind is safe, or skip when live `/nix` is it.
pub fn evaluate_nix_mount_preflight(
    layout: &NixMountPreflightLayout,
) -> Result<NixMountPreflightOutcome, ToolError> {
    let facts = facts_from_layout(layout)?;
    evaluate_nix_mount_facts(&facts)
}

/// Same preflight for dry-run and deploy. No `DeployMode` branch.
pub fn nix_mount_preflight(
    exec: &mut dyn Exec,
    target: &Target,
    toplevel_root: &str,
    activatable: &str,
) -> Result<(), ToolError> {
    let out = checked(
        exec,
        &target.bash(&nix_mount_facts_script(
            toplevel_root,
            activatable,
            NIX_HDD_BACKING,
        )),
        "nix mount preflight",
    )?;
    let facts = parse_facts_text(&out);
    match evaluate_nix_mount_facts(&facts)? {
        NixMountPreflightOutcome::Skip { message } | NixMountPreflightOutcome::Pass { message } => {
            if message.ends_with('\n') {
                print!("{message}");
            } else {
                println!("{message}");
            }
            Ok(())
        }
    }
}

/// After deploy-rs non-zero: log rollback command, exit, and backing
/// existence. Fail closed if `/nix` is not bootable. Always returns Err.
pub fn log_deploy_rs_rollback_state(
    exec: &mut dyn Exec,
    target: &Target,
    deploy_rs_code: i32,
) -> Result<(), ToolError> {
    let out = match exec.run(&target.bash(&nix_mount_rollback_script(NIX_HDD_BACKING))) {
        Ok(o) => o,
        Err(e) => {
            return Err(ToolError::fail(format!(
                "deploy: deploy-rs exited {deploy_rs_code}; rollback inspect failed: {e}\nrollback did not restore a bootable /nix"
            )));
        }
    };
    let facts = parse_rollback_text(&out.stdout);
    let log = format_rollback_log(&facts);
    if !facts.bootable {
        return Err(ToolError::fail(format!(
            "deploy: deploy-rs exited {deploy_rs_code}; rollback did not restore a bootable /nix\n{log}"
        )));
    }
    Err(ToolError::fail(format!(
        "deploy: deploy-rs exited {deploy_rs_code}\n{log}"
    )))
}

fn evaluate_nix_mount_facts(facts: &NixMountFacts) -> Result<NixMountPreflightOutcome, ToolError> {
    if !bind_is_hdd_backing(&facts.bind_source) {
        return Ok(NixMountPreflightOutcome::Skip {
            message: "nix-mount-preflight: no /nix bind from /mnt/hdd/nix; skip".into(),
        });
    }
    if live_nix_already_on_backing(&facts.live_nix_source, NIX_HDD_BACKING) {
        return Ok(NixMountPreflightOutcome::Skip {
            message:
                "nix-mount-preflight: live /nix SOURCE is already /mnt/hdd/nix; skip fail-closed"
                    .into(),
        });
    }
    if !facts.missing_paths.is_empty() {
        let mut msg = String::from("nix-mount-preflight: missing under backing:\n");
        for p in &facts.missing_paths {
            msg.push_str("  ");
            msg.push_str(p);
            msg.push('\n');
        }
        msg.push_str(
            "copy those store paths into /mnt/hdd/nix/store and keep /mnt/hdd/nix/var/nix/db/db.sqlite non-empty before starting nix.mount; or wait until live /nix SOURCE is already /mnt/hdd/nix",
        );
        return Err(ToolError::fail(msg));
    }
    Ok(NixMountPreflightOutcome::Pass {
        message:
            "nix-mount-preflight: activatable, toplevel, current-system, nix db, and rollback nix/nix-env/profile exist under /mnt/hdd/nix"
                .into(),
    })
}

fn facts_from_layout(layout: &NixMountPreflightLayout) -> Result<NixMountFacts, ToolError> {
    let unit = read_if_exists(&layout.toplevel.join("etc/systemd/system/nix.mount"));
    let fstab = read_if_exists(&layout.toplevel.join("etc/fstab"));
    let hw = read_if_exists(&layout.toplevel.join("hardware-configuration.nix"));
    let mut filesystems = hw;
    filesystems.push_str(&layout.filesystems_nix);
    let bind_source = parse_nix_bind_source(&unit, &fstab, &filesystems);
    let mut missing_paths = Vec::new();
    push_if_missing(
        &mut missing_paths,
        &backing_path(&layout.backing, &layout.activatable),
    );
    push_if_missing(
        &mut missing_paths,
        &backing_path(&layout.backing, &layout.toplevel_store),
    );
    push_if_missing(
        &mut missing_paths,
        &backing_path(&layout.backing, &layout.current_system),
    );
    let db = layout.backing.join("var/nix/db/db.sqlite");
    match fs::metadata(&db) {
        Ok(m) if m.len() > 0 => {}
        _ => missing_paths.push(db.display().to_string()),
    }
    push_if_missing(
        &mut missing_paths,
        &backing_path(&layout.backing, &layout.rollback_nix),
    );
    push_if_missing(
        &mut missing_paths,
        &backing_path(&layout.backing, &layout.rollback_nix_env),
    );
    let prev = backing_path(&layout.backing, &layout.previous_profile_store);
    let switch = prev.join("bin/switch-to-configuration");
    let activate = prev.join("bin/deploy-rs-activate");
    if !switch.exists() && !activate.exists() {
        missing_paths.push(switch.display().to_string());
        missing_paths.push(activate.display().to_string());
    }
    Ok(NixMountFacts {
        bind_source,
        live_nix_source: layout.live_nix_source.clone(),
        missing_paths,
    })
}

fn parse_facts_text(s: &str) -> NixMountFacts {
    let mut live = String::new();
    let mut unit = String::new();
    let mut fstab = String::new();
    let mut filesystems = String::new();
    let mut missing_paths = Vec::new();
    let mut section = "head";
    for line in s.lines() {
        match line {
            "---NIX_MOUNT_UNIT---" => {
                section = "unit";
                continue;
            }
            "---FSTAB---" => {
                section = "fstab";
                continue;
            }
            "---FILESYSTEMS_NIX---" => {
                section = "fs";
                continue;
            }
            "---MISSING---" => {
                section = "missing";
                continue;
            }
            "---END---" => {
                section = "end";
                continue;
            }
            _ => {}
        }
        match section {
            "head" => {
                if let Some(v) = line.strip_prefix("LIVE_NIX_SOURCE=") {
                    live = v.to_string();
                }
            }
            "unit" => {
                unit.push_str(line);
                unit.push('\n');
            }
            "fstab" => {
                fstab.push_str(line);
                fstab.push('\n');
            }
            "fs" => {
                filesystems.push_str(line);
                filesystems.push('\n');
            }
            "missing" => {
                let p = line.trim();
                if !p.is_empty() {
                    missing_paths.push(p.to_string());
                }
            }
            _ => {}
        }
    }
    NixMountFacts {
        bind_source: parse_nix_bind_source(&unit, &fstab, &filesystems),
        live_nix_source: live,
        missing_paths,
    }
}

fn nix_mount_facts_script(toplevel_root: &str, activatable: &str, backing: &str) -> String {
    format!(
        r#"echo nix-mount-preflight
BACKING={backing}
TOPLEVEL_ROOT={tl}
ACTIVATABLE={act}
echo "LIVE_NIX_SOURCE=$(findmnt -n -o SOURCE /nix 2>/dev/null || true)"
echo "BACKING=$BACKING"
toplevel=$(readlink -f "$TOPLEVEL_ROOT" 2>/dev/null || true)
echo '---NIX_MOUNT_UNIT---'
if [ -n "$toplevel" ] && [ -f "$toplevel/etc/systemd/system/nix.mount" ]; then
  cat "$toplevel/etc/systemd/system/nix.mount"
fi
echo '---FSTAB---'
if [ -n "$toplevel" ] && [ -f "$toplevel/etc/fstab" ]; then
  cat "$toplevel/etc/fstab"
fi
echo '---FILESYSTEMS_NIX---'
if [ -f {hw} ]; then
  cat {hw}
fi
if [ -n "$toplevel" ] && [ -f "$toplevel/hardware-configuration.nix" ]; then
  cat "$toplevel/hardware-configuration.nix"
fi
under() {{
  case "$1" in
    /nix/store/*) echo "$BACKING/store/${{1#/nix/store/}}" ;;
    *) echo "$1" ;;
  esac
}}
check() {{
  if [ ! -e "$1" ]; then
    echo "$1"
  fi
}}
echo '---MISSING---'
check "$(under "$ACTIVATABLE")"
if [ -n "$toplevel" ]; then
  check "$(under "$toplevel")"
fi
cur=$(readlink -f /run/current-system 2>/dev/null || true)
if [ -n "$cur" ]; then
  check "$(under "$cur")"
fi
db="$BACKING/var/nix/db/db.sqlite"
if [ ! -s "$db" ]; then
  echo "$db"
fi
nixp=$(readlink -f /run/current-system/sw/bin/nix 2>/dev/null || true)
if [ -n "$nixp" ]; then
  check "$(under "$nixp")"
fi
nixenv=$(readlink -f /run/current-system/sw/bin/nix-env 2>/dev/null || true)
if [ -n "$nixenv" ]; then
  check "$(under "$nixenv")"
fi
prev=$(readlink -f /nix/var/nix/profiles/system 2>/dev/null || true)
if [ -n "$prev" ]; then
  pb=$(under "$prev")
  if [ ! -e "$pb/bin/switch-to-configuration" ] && [ ! -e "$pb/bin/deploy-rs-activate" ]; then
    echo "$pb/bin/switch-to-configuration"
    echo "$pb/bin/deploy-rs-activate"
  fi
fi
echo '---END---'
"#,
        backing = sh_quote(backing),
        tl = sh_quote(toplevel_root),
        act = sh_quote(activatable),
        hw = sh_quote(HOST_LOCAL_HARDWARE),
    )
}

fn nix_mount_rollback_script(backing: &str) -> String {
    format!(
        r#"echo nix-mount-rollback
BACKING={backing}
live=$(findmnt -n -o SOURCE /nix 2>/dev/null || true)
echo "LIVE_NIX_SOURCE=$live"
prev=$(readlink -f /nix/var/nix/profiles/system 2>/dev/null || true)
cmd="$prev/bin/switch-to-configuration switch"
if [ -n "$prev" ] && [ -x "$prev/bin/deploy-rs-activate" ] && [ ! -x "$prev/bin/switch-to-configuration" ]; then
  cmd="$prev/bin/deploy-rs-activate"
fi
echo "ROLLBACK_COMMAND=$cmd"
under() {{
  case "$1" in
    /nix/store/*) echo "$BACKING/store/${{1#/nix/store/}}" ;;
    *) echo "$1" ;;
  esac
}}
nixp=$(readlink -f /run/current-system/sw/bin/nix 2>/dev/null || true)
nixb=
if [ -n "$nixp" ]; then
  nixb=$(under "$nixp")
fi
if [ -n "$nixb" ] && [ -e "$nixb" ]; then
  echo "BACKING_NIX_EXISTS=1 $nixb"
else
  echo "BACKING_NIX_EXISTS=0 ${{nixb:-}}"
fi
pb=
if [ -n "$prev" ]; then
  pb=$(under "$prev")
fi
if [ -n "$pb" ] && [ -e "$pb" ]; then
  echo "BACKING_PROFILE_EXISTS=1 $pb"
else
  echo "BACKING_PROFILE_EXISTS=0 ${{pb:-}}"
fi
act="$pb/bin/deploy-rs-activate"
if [ -n "$pb" ] && [ -e "$act" ]; then
  echo "BACKING_ACTIVATE_EXISTS=1 $act"
else
  echo "BACKING_ACTIVATE_EXISTS=0 $act"
fi
bootable=1
if [ ! -d /nix/store ]; then
  bootable=0
fi
if [ -z "$nixb" ] || [ ! -e "$nixb" ]; then
  bootable=0
fi
if [ -z "$pb" ] || {{ [ ! -e "$pb/bin/switch-to-configuration" ] && [ ! -e "$pb/bin/deploy-rs-activate" ]; }}; then
  bootable=0
fi
echo "BOOTABLE_NIX=$bootable"
if [ "$bootable" = 1 ]; then
  echo "ROLLBACK_EXIT=0"
else
  echo "ROLLBACK_EXIT=1"
fi
"#,
        backing = sh_quote(backing),
    )
}

struct RollbackFacts {
    command: String,
    exit: String,
    nix_exists: bool,
    nix_path: String,
    profile_exists: bool,
    profile_path: String,
    activate_exists: bool,
    activate_path: String,
    live: String,
    bootable: bool,
}

fn parse_rollback_text(s: &str) -> RollbackFacts {
    let mut f = RollbackFacts {
        command: "(rollback inspect produced no facts)".into(),
        exit: "1".into(),
        nix_exists: false,
        nix_path: String::new(),
        profile_exists: false,
        profile_path: String::new(),
        activate_exists: false,
        activate_path: String::new(),
        live: String::new(),
        bootable: false,
    };
    if s.trim().is_empty() {
        return f;
    }
    for line in s.lines() {
        if let Some(v) = line.strip_prefix("ROLLBACK_COMMAND=") {
            f.command = v.to_string();
        } else if let Some(v) = line.strip_prefix("ROLLBACK_EXIT=") {
            f.exit = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("BACKING_NIX_EXISTS=") {
            let (exists, path) = parse_exists_line(v);
            f.nix_exists = exists;
            f.nix_path = path;
        } else if let Some(v) = line.strip_prefix("BACKING_PROFILE_EXISTS=") {
            let (exists, path) = parse_exists_line(v);
            f.profile_exists = exists;
            f.profile_path = path;
        } else if let Some(v) = line.strip_prefix("BACKING_ACTIVATE_EXISTS=") {
            let (exists, path) = parse_exists_line(v);
            f.activate_exists = exists;
            f.activate_path = path;
        } else if let Some(v) = line.strip_prefix("LIVE_NIX_SOURCE=") {
            f.live = v.to_string();
        } else if let Some(v) = line.strip_prefix("BOOTABLE_NIX=") {
            f.bootable = v.trim() == "1";
        }
    }
    f
}

fn parse_exists_line(v: &str) -> (bool, String) {
    let v = v.trim();
    match v.split_once(' ') {
        Some((flag, rest)) => (flag == "1", rest.to_string()),
        None => (v == "1", String::new()),
    }
}

fn format_rollback_log(facts: &RollbackFacts) -> String {
    format!(
        "rollback command: {}\nrollback exit: {}\nrollback nix under /mnt/hdd/nix: {} ({})\nprevious profile under /mnt/hdd/nix: {} ({})\nactivate-rs under /mnt/hdd/nix: {} ({})\nlive /nix SOURCE: {}",
        facts.command,
        facts.exit,
        present_or_missing(facts.nix_exists),
        facts.nix_path,
        present_or_missing(facts.profile_exists),
        facts.profile_path,
        present_or_missing(facts.activate_exists),
        facts.activate_path,
        facts.live,
    )
}

fn present_or_missing(exists: bool) -> &'static str {
    if exists { "present" } else { "missing" }
}

fn bind_is_hdd_backing(bind: &Option<String>) -> bool {
    match bind {
        Some(s) => s.trim().trim_end_matches('/') == NIX_HDD_BACKING,
        None => false,
    }
}

fn live_nix_already_on_backing(live: &str, backing: &str) -> bool {
    let live = live.trim();
    if live.is_empty() {
        return false;
    }
    let backing = backing.trim().trim_end_matches('/');
    live == backing || live == format!("{backing}/") || live.ends_with(&format!("[{backing}]"))
}

fn parse_unit_what(unit: &str) -> Option<String> {
    for line in unit.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("What=") else {
            continue;
        };
        let v = unquote(rest);
        if !v.is_empty() {
            return Some(v);
        }
    }
    None
}

fn parse_fstab_nix(fstab: &str) -> Option<String> {
    for line in fstab.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let device = parts.next()?;
        let mount = parts.next()?;
        if mount == "/nix" {
            return Some(unquote(device));
        }
    }
    None
}

fn parse_filesystems_nix_device(text: &str) -> Option<String> {
    if let Some(i) = text.find("fileSystems.\"/nix\".device") {
        return extract_eq_string(&text[i..]);
    }
    if let Some(i) = text.find("fileSystems.\"/nix\"") {
        let rest = &text[i..];
        if let Some(d) = rest.find("device") {
            return extract_eq_string(&rest[d..]);
        }
    }
    None
}

fn extract_eq_string(s: &str) -> Option<String> {
    let after = s.split_once('=')?.1.trim();
    let after = after.trim_end_matches(';').trim();
    let v = unquote(after);
    if v.is_empty() { None } else { Some(v) }
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        s[1..s.len() - 1].to_string()
    } else {
        s.to_string()
    }
}

fn backing_path(backing: &Path, nix_path: &str) -> PathBuf {
    if let Some(rest) = nix_path.strip_prefix("/nix/store/") {
        backing.join("store").join(rest)
    } else if let Some(rest) = nix_path.strip_prefix("/nix/") {
        backing.join(rest)
    } else {
        backing.join(nix_path.trim_start_matches('/'))
    }
}

fn push_if_missing(missing: &mut Vec<String>, path: &Path) {
    if !path.exists() {
        missing.push(path.display().to_string());
    }
}

fn read_if_exists(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}
