//! `nix_mount_preflight` for `just deploy surmount-2` / `just deploy-dry-run
//! surmount-2`.
//!
//! Target `/nix` is `fileSystems."/nix".device` on the rooted toplevel.
//! Bind of `/nix` from `/mnt/hdd/nix` is refused. Sharing a block device
//! or physical parent with `/mnt/hdd` is refused. Closures are checked on
//! that partition, not `/mnt/hdd/nix`. Live `st_dev` / PKNAME of `/nix`,
//! `/mnt/hdd`, and `/` are sampled dynamically. Dry-run and deploy share
//! one call next to `bootloader_preflight`.
//!
//! When live `/nix` SOURCE is not the target dedicated device,
//! [`auto_sync_dest_nix`] realizes `dest-nix-hdd-cutover` on dest and
//! runs `sync-onto --mount /mnt/nix-provision`. It does not sync onto
//! `/mnt/hdd/nix`. Horizon never copies dest closures.

use std::fs;
use std::path::{Path, PathBuf};

use crate::deploy_pipeline::{Exec, Target, checked, sh_quote};
use crate::error::ToolError;

/// Forbidden bind source for dest `fileSystems."/nix"`.
pub const NIX_HDD_BACKING: &str = "/mnt/hdd/nix";

/// Provision mount for dest `dest-nix-hdd-cutover sync-onto`. Not under
/// [`NIX_HDD_BACKING`].
pub const NIX_PROVISION_MOUNT: &str = "/mnt/nix-provision";

const HOST_LOCAL_HARDWARE: &str = "/root/surmount-2-host-local/hardware-configuration.nix";

/// Outcome of [`evaluate_nix_mount_preflight`]. Fail-closed is [`Err`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NixMountPreflightOutcome {
    /// Rooted toplevel has no `fileSystems."/nix"`.
    Skip { message: String },
    /// Dedicated `/nix` partition has the required closures.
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
    live_nix_source: String,
    target_nix_device: Option<String>,
    hdd_device: Option<String>,
    nix_fs_type: Option<String>,
    nix_has_bind_option: bool,
    unit_type: Option<String>,
    unit_options: String,
    live_nix_st_dev: u64,
    live_hdd_st_dev: u64,
    live_root_st_dev: u64,
    live_nix_pkname: String,
    live_hdd_pkname: String,
    live_root_pkname: String,
    target_pkname: String,
    missing_paths: Vec<String>,
}

/// Parse `What=`, fstab `/nix`, and `fileSystems."/nix".device`.
pub fn parse_nix_bind_source(unit: &str, fstab: &str, filesystems_nix: &str) -> Option<String> {
    parse_filesystems_device(filesystems_nix, "/nix")
        .or_else(|| parse_unit_what(unit))
        .or_else(|| parse_fstab_nix(fstab))
}

/// Fail closed unless dedicated `/nix` is safe. Skip when there is no `/nix` fs.
pub fn evaluate_nix_mount_preflight(
    layout: &NixMountPreflightLayout,
) -> Result<NixMountPreflightOutcome, ToolError> {
    let facts = facts_from_layout(layout)?;
    evaluate_nix_mount_facts(&facts)
}

/// True when live `/nix` SOURCE and target `fileSystems."/nix".device`
/// are both non-empty and normalize to different block devices
/// (`UUID=` vs `/dev/disk/by-uuid/` vs live SOURCE). False when they
/// match. False when either side is empty (preflight Skip).
pub fn nix_sync_needed(live_nix_source: &str, target_nix_device: &str) -> bool {
    let live = live_nix_source.trim();
    let target = target_nix_device.trim();
    if live.is_empty() || target.is_empty() {
        return false;
    }
    !same_block_device(live, target)
}

/// `dest-nix-hdd-cutover sync-onto --mount MOUNT` plus `--require-path`
/// for each store path. Mount must not be [`NIX_HDD_BACKING`] or under it.
pub fn nix_sync_onto_argv(mount: &str, require_paths: &[&str]) -> Result<Vec<String>, ToolError> {
    if is_hdd_bind_path(mount) {
        return Err(ToolError::fail(format!(
            "nix-sync-onto: refuse --mount {mount} (bind alias of {NIX_HDD_BACKING})"
        )));
    }
    let mut argv = vec![
        "dest-nix-hdd-cutover".to_string(),
        "sync-onto".to_string(),
        "--mount".to_string(),
        mount.to_string(),
    ];
    for p in require_paths {
        argv.push("--require-path".to_string());
        argv.push((*p).to_string());
    }
    Ok(argv)
}

/// Sample live `/nix` SOURCE and target device with the existing facts
/// script. Bind alias of [`NIX_HDD_BACKING`] fails closed and does not
/// emit `sync-onto`. When [`nix_sync_needed`], realize dest
/// `packages.x86_64-linux.surmount-nix-hdd-cutover` from the staged path
/// flake and run `sync-onto --mount /mnt/nix-provision`. Same call for
/// dry-run and deploy. No `DeployMode` branch.
pub fn auto_sync_dest_nix(
    exec: &mut dyn Exec,
    target: &Target,
    toplevel_root: &str,
    activatable: &str,
    toplevel_store: &str,
    staged_flake: &str,
    system_features: &str,
) -> Result<(), ToolError> {
    let out = checked(
        exec,
        &target.bash(&nix_mount_facts_script(toplevel_root, activatable)),
        "nix mount facts for dest /nix auto-sync",
    )?;
    let facts = parse_facts_text(&out);
    let target_dev = facts.target_nix_device.as_deref().unwrap_or("");
    if is_bind_alias_mnt_hdd(&facts, target_dev) {
        return Err(ToolError::fail(format!(
            "nix-mount-preflight: refuse bind alias of /nix from {NIX_HDD_BACKING} (fileSystems.\"/nix\".device={target_dev}); dedicated /nix partition required"
        )));
    }
    if shares_mnt_hdd_block_device(&facts, target_dev) {
        let hdd = facts.hdd_device.as_deref().unwrap_or("/mnt/hdd");
        return Err(ToolError::fail(format!(
            "nix-mount-preflight: /nix shares block device with /mnt/hdd (fileSystems.\"/nix\".device={target_dev}, /mnt/hdd={hdd}); dedicated /nix partition required"
        )));
    }
    if !nix_sync_needed(&facts.live_nix_source, target_dev) {
        return Ok(());
    }
    let argv = nix_sync_onto_argv(NIX_PROVISION_MOUNT, &[activatable, toplevel_store])?;
    let script = dest_nix_sync_script(target_dev, staged_flake, system_features, &argv);
    let out = checked(exec, &target.bash(&script), "dest /nix auto-sync")?;
    if !out.is_empty() {
        print!("{out}");
    }
    Ok(())
}

fn dest_nix_sync_script(
    target_device: &str,
    staged_flake: &str,
    system_features: &str,
    argv: &[String],
) -> String {
    let attr = format!("path:{staged_flake}#packages.x86_64-linux.surmount-nix-hdd-cutover");
    let rest = argv
        .iter()
        .skip(1)
        .map(|a| sh_quote(a))
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        r#"what={what}
mount={mount}
mkdir -p -- "$mount"
if ! findmnt -n "$mount" >/dev/null 2>&1; then
  case "$what" in
    UUID=*) mount -U "${{what#UUID=}}" "$mount" ;;
    *) mount "$what" "$mount" ;;
  esac
fi
wrap=$(nix --extra-experimental-features 'nix-command flakes' build --option system-features {features} --print-out-paths --no-link {attr} | tail -n 1)
[ -n "$wrap" ] || {{ echo "dest /nix auto-sync: dest wrap realize printed no store path" >&2; exit 1; }}
[ -x "$wrap/bin/dest-nix-hdd-cutover" ] || {{ echo "dest /nix auto-sync: missing $wrap/bin/dest-nix-hdd-cutover" >&2; exit 1; }}
"$wrap/bin/dest-nix-hdd-cutover" {rest}
"#,
        what = sh_quote(target_device),
        mount = sh_quote(NIX_PROVISION_MOUNT),
        features = sh_quote(system_features),
        attr = sh_quote(&attr),
        rest = rest,
    )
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
        &target.bash(&nix_mount_facts_script(toplevel_root, activatable)),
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

/// After deploy-rs non-zero: log rollback command, exit, and live `/nix`
/// existence. Fail closed if `/nix` is not bootable. Always returns Err.
pub fn log_deploy_rs_rollback_state(
    exec: &mut dyn Exec,
    target: &Target,
    deploy_rs_code: i32,
) -> Result<(), ToolError> {
    let out = match exec.run(&target.bash(&nix_mount_rollback_script())) {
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
    let Some(target) = facts.target_nix_device.as_deref().filter(|s| !s.is_empty()) else {
        return Ok(NixMountPreflightOutcome::Skip {
            message: "nix-mount-preflight: no fileSystems.\"/nix\"; skip".into(),
        });
    };
    if is_bind_alias_mnt_hdd(facts, target) {
        return Err(ToolError::fail(format!(
            "nix-mount-preflight: refuse bind alias of /nix from {NIX_HDD_BACKING} (fileSystems.\"/nix\".device={target}); dedicated /nix partition required"
        )));
    }
    if shares_mnt_hdd_block_device(facts, target) {
        let hdd = facts.hdd_device.as_deref().unwrap_or("/mnt/hdd");
        return Err(ToolError::fail(format!(
            "nix-mount-preflight: /nix shares block device with /mnt/hdd (fileSystems.\"/nix\".device={target}, /mnt/hdd={hdd}); dedicated /nix partition required"
        )));
    }
    if !facts.missing_paths.is_empty() {
        let mut msg =
            format!("nix-mount-preflight: missing on target /nix partition ({target}):\n");
        for p in &facts.missing_paths {
            msg.push_str("  ");
            msg.push_str(p);
            msg.push('\n');
        }
        msg.push_str(
            "copy those store paths onto the dedicated /nix partition and keep var/nix/db/db.sqlite non-empty before switch-to-configuration starts nix.mount",
        );
        return Err(ToolError::fail(msg));
    }
    Ok(NixMountPreflightOutcome::Pass {
        message: format!(
            "nix-mount-preflight: dedicated /nix on {target} has activatable, toplevel, current-system, db.sqlite, and rollback nix/nix-env/previous profile"
        ),
    })
}

fn is_hdd_bind_path(d: &str) -> bool {
    let d = unquote(d.trim());
    let d = d.trim().trim_end_matches('/');
    d == NIX_HDD_BACKING || d.starts_with("/mnt/hdd/") || d.contains(NIX_HDD_BACKING)
}

fn is_bind_alias_mnt_hdd(facts: &NixMountFacts, target: &str) -> bool {
    if is_hdd_bind_path(target) {
        return true;
    }
    let bindish = facts.nix_has_bind_option
        || facts.nix_fs_type.as_deref() == Some("none")
        || facts.unit_type.as_deref() == Some("none")
        || facts.unit_options.split(',').any(|o| o.trim() == "bind");
    bindish && is_hdd_bind_path(&facts.live_nix_source)
}

fn shares_mnt_hdd_block_device(facts: &NixMountFacts, target: &str) -> bool {
    if let Some(hdd) = facts.hdd_device.as_deref() {
        if same_block_device(target, hdd) {
            return true;
        }
        let tp = linux_disk_parent(target);
        let hp = linux_disk_parent(hdd);
        if !tp.is_empty() && tp == hp {
            return true;
        }
    }
    if !facts.target_pkname.is_empty() && facts.target_pkname == facts.live_hdd_pkname {
        return true;
    }
    if !facts.target_pkname.is_empty()
        && facts.target_pkname == facts.live_root_pkname
        && (facts.live_root_st_dev == 0
            || facts.live_nix_st_dev == 0
            || facts.live_nix_st_dev == facts.live_root_st_dev)
    {
        return true;
    }
    if !facts.live_nix_pkname.is_empty()
        && facts.live_nix_pkname == facts.live_hdd_pkname
        && same_block_device(target, &facts.live_nix_source)
    {
        return true;
    }
    false
}

fn same_block_device(a: &str, b: &str) -> bool {
    let a = normalize_block_device(a);
    let b = normalize_block_device(b);
    !a.is_empty() && a == b
}

fn normalize_block_device(d: &str) -> String {
    let d = d.trim().trim_end_matches('/');
    if let Some(u) = d.strip_prefix("UUID=") {
        return format!("/dev/disk/by-uuid/{u}");
    }
    d.to_string()
}

fn linux_disk_parent(dev: &str) -> String {
    let d = normalize_block_device(dev);
    let Some(name) = d.strip_prefix("/dev/") else {
        return String::new();
    };
    if name.contains('/') {
        return String::new();
    }
    if name.starts_with("nvme") {
        if let Some(p) = name.rfind('p')
            && p > 0
            && name[p + 1..].chars().all(|c| c.is_ascii_digit())
        {
            return name[..p].to_string();
        }
        return name.to_string();
    }
    if name.starts_with("mmcblk") {
        if let Some(p) = name.rfind('p')
            && name[p + 1..].chars().all(|c| c.is_ascii_digit())
        {
            return name[..p].to_string();
        }
        return name.to_string();
    }
    let stripped = name.trim_end_matches(|c: char| c.is_ascii_digit());
    if stripped.is_empty() || stripped == name {
        name.to_string()
    } else {
        stripped.to_string()
    }
}

fn facts_from_layout(layout: &NixMountPreflightLayout) -> Result<NixMountFacts, ToolError> {
    let unit = read_if_exists(&layout.toplevel.join("etc/systemd/system/nix.mount"));
    let fstab = read_if_exists(&layout.toplevel.join("etc/fstab"));
    let hw = read_if_exists(&layout.toplevel.join("hardware-configuration.nix"));
    let mut filesystems = hw;
    filesystems.push_str(&layout.filesystems_nix);
    let mut facts = facts_from_parsed(&layout.live_nix_source, &unit, &fstab, &filesystems);
    facts.missing_paths = missing_under_backing(layout);
    Ok(facts)
}

fn missing_under_backing(layout: &NixMountPreflightLayout) -> Vec<String> {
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
    missing_paths
}

fn facts_from_parsed(
    live_nix_source: &str,
    unit: &str,
    fstab: &str,
    filesystems: &str,
) -> NixMountFacts {
    let fs_device = parse_filesystems_device(filesystems, "/nix");
    let target_nix_device = fs_device
        .or_else(|| parse_unit_what(unit))
        .or_else(|| parse_fstab_nix(fstab));
    NixMountFacts {
        live_nix_source: live_nix_source.to_string(),
        hdd_device: parse_filesystems_device(filesystems, "/mnt/hdd"),
        nix_fs_type: parse_filesystems_fstype(filesystems, "/nix"),
        nix_has_bind_option: parse_filesystems_has_bind(filesystems, "/nix"),
        unit_type: parse_unit_kv(unit, "Type="),
        unit_options: parse_unit_kv(unit, "Options=").unwrap_or_default(),
        live_nix_st_dev: 0,
        live_hdd_st_dev: 0,
        live_root_st_dev: 0,
        live_nix_pkname: String::new(),
        live_hdd_pkname: String::new(),
        live_root_pkname: String::new(),
        target_pkname: String::new(),
        target_nix_device,
        missing_paths: Vec::new(),
    }
}

fn parse_facts_text(s: &str) -> NixMountFacts {
    let mut live = String::new();
    let mut unit = String::new();
    let mut fstab = String::new();
    let mut filesystems = String::new();
    let mut missing_paths = Vec::new();
    let mut target_echo = String::new();
    let mut live_nix_st_dev = 0;
    let mut live_hdd_st_dev = 0;
    let mut live_root_st_dev = 0;
    let mut live_nix_pkname = String::new();
    let mut live_hdd_pkname = String::new();
    let mut live_root_pkname = String::new();
    let mut target_pkname = String::new();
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
                } else if let Some(v) = line.strip_prefix("LIVE_NIX_ST_DEV=") {
                    live_nix_st_dev = parse_u64(v);
                } else if let Some(v) = line.strip_prefix("LIVE_HDD_ST_DEV=") {
                    live_hdd_st_dev = parse_u64(v);
                } else if let Some(v) = line.strip_prefix("LIVE_ROOT_ST_DEV=") {
                    live_root_st_dev = parse_u64(v);
                } else if let Some(v) = line.strip_prefix("LIVE_NIX_PKNAME=") {
                    live_nix_pkname = v.trim().to_string();
                } else if let Some(v) = line.strip_prefix("LIVE_HDD_PKNAME=") {
                    live_hdd_pkname = v.trim().to_string();
                } else if let Some(v) = line.strip_prefix("LIVE_ROOT_PKNAME=") {
                    live_root_pkname = v.trim().to_string();
                } else if let Some(v) = line.strip_prefix("TARGET_NIX_DEVICE=") {
                    target_echo = v.trim().to_string();
                } else if let Some(v) = line.strip_prefix("TARGET_NIX_PKNAME=") {
                    target_pkname = v.trim().to_string();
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
    let mut facts = facts_from_parsed(&live, &unit, &fstab, &filesystems);
    if facts.target_nix_device.is_none() && !target_echo.is_empty() {
        facts.target_nix_device = Some(target_echo);
    }
    facts.live_nix_st_dev = live_nix_st_dev;
    facts.live_hdd_st_dev = live_hdd_st_dev;
    facts.live_root_st_dev = live_root_st_dev;
    facts.live_nix_pkname = live_nix_pkname;
    facts.live_hdd_pkname = live_hdd_pkname;
    facts.live_root_pkname = live_root_pkname;
    facts.target_pkname = target_pkname;
    facts.missing_paths = missing_paths;
    facts
}

fn parse_u64(s: &str) -> u64 {
    s.trim().parse().unwrap_or(0)
}

fn nix_mount_facts_script(toplevel_root: &str, activatable: &str) -> String {
    format!(
        r#"echo nix-mount-preflight
TOPLEVEL_ROOT={tl}
ACTIVATABLE={act}
echo "LIVE_NIX_SOURCE=$(findmnt -n -o SOURCE /nix 2>/dev/null || true)"
echo "LIVE_NIX_ST_DEV=$(stat -c %d /nix 2>/dev/null || echo 0)"
echo "LIVE_HDD_ST_DEV=$(stat -c %d /mnt/hdd 2>/dev/null || echo 0)"
echo "LIVE_ROOT_ST_DEV=$(stat -c %d / 2>/dev/null || echo 0)"
pkname() {{
  d=$1
  [ -z "$d" ] && return 0
  case "$d" in
    UUID=*) d=/dev/disk/by-uuid/${{d#UUID=}} ;;
  esac
  lsblk -no PKNAME "$d" 2>/dev/null | head -1 || true
}}
pkname_of_mount() {{
  src=$(findmnt -n -o SOURCE "$1" 2>/dev/null || true)
  case "$src" in
    /dev/*) pkname "$src" ;;
    *)
      s=$(findmnt -n -o SOURCE -T "$1" 2>/dev/null || true)
      pkname "$s"
      ;;
  esac
}}
echo "LIVE_NIX_PKNAME=$(pkname_of_mount /nix)"
echo "LIVE_HDD_PKNAME=$(pkname_of_mount /mnt/hdd)"
echo "LIVE_ROOT_PKNAME=$(pkname_of_mount /)"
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
what=
if [ -n "$toplevel" ] && [ -f "$toplevel/etc/systemd/system/nix.mount" ]; then
  what=$(awk -F= '/^What=/ {{print $2; exit}}' "$toplevel/etc/systemd/system/nix.mount" | tr -d '\r' || true)
fi
fsdev=
extract_nix_device() {{
  awk '
    /fileSystems\."\/nix"/ {{ inx=1 }}
    inx && /fileSystems\."/ && $0 !~ /fileSystems\."\/nix"/ {{ inx=0 }}
    inx && /device/ {{
      if (match($0, /"[^"]+"/)) {{
        print substr($0, RSTART+1, RLENGTH-2)
        exit
      }}
    }}
  ' "$1" 2>/dev/null || true
}}
if [ -n "$toplevel" ] && [ -f "$toplevel/hardware-configuration.nix" ]; then
  fsdev=$(extract_nix_device "$toplevel/hardware-configuration.nix")
fi
if [ -z "$fsdev" ] && [ -f {hw} ]; then
  fsdev=$(extract_nix_device {hw})
fi
if [ -n "$fsdev" ]; then
  what=$fsdev
fi
echo "TARGET_NIX_DEVICE=$what"
echo "TARGET_NIX_PKNAME=$(pkname "$what")"
mp=
if [ -n "$what" ] && [ "$what" != "{hdd_bind}" ]; then
  mp=$(findmnt -n -o TARGET -S "$what" 2>/dev/null | head -1 || true)
  if [ -z "$mp" ]; then
    case "$what" in
      /dev/disk/by-uuid/*)
        mp=$(findmnt -n -o TARGET -S "UUID=${{what##*/}}" 2>/dev/null | head -1 || true)
        ;;
      UUID=*)
        mp=$(findmnt -n -o TARGET -S "$what" 2>/dev/null | head -1 || true)
        ;;
    esac
  fi
  if [ -z "$mp" ]; then
    live=$(findmnt -n -o SOURCE /nix 2>/dev/null || true)
    if [ -n "$live" ] && [ "$live" = "$what" ]; then
      mp=/nix
    fi
  fi
fi
echo "TARGET_NIX_MOUNT=$mp"
under() {{
  case "$1" in
    /nix/store/*) echo "$mp/store/${{1#/nix/store/}}" ;;
    *) echo "$1" ;;
  esac
}}
check() {{
  if [ ! -e "$1" ]; then
    echo "$1"
  fi
}}
echo '---MISSING---'
if [ -z "$mp" ]; then
  if [ "$what" = "{hdd_bind}" ]; then
    :
  elif [ -n "$what" ]; then
    echo "target /nix device not mounted: $what"
  fi
else
  check "$(under "$ACTIVATABLE")"
  if [ -n "$toplevel" ]; then
    check "$(under "$toplevel")"
  fi
  cur=$(readlink -f /run/current-system 2>/dev/null || true)
  if [ -n "$cur" ]; then
    check "$(under "$cur")"
  fi
  db="$mp/var/nix/db/db.sqlite"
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
fi
echo '---END---'
"#,
        tl = sh_quote(toplevel_root),
        act = sh_quote(activatable),
        hw = sh_quote(HOST_LOCAL_HARDWARE),
        hdd_bind = NIX_HDD_BACKING,
    )
}

fn nix_mount_rollback_script() -> String {
    r#"echo nix-mount-rollback
live=$(findmnt -n -o SOURCE /nix 2>/dev/null || true)
echo "LIVE_NIX_SOURCE=$live"
prev=$(readlink -f /nix/var/nix/profiles/system 2>/dev/null || true)
cmd="$prev/bin/switch-to-configuration switch"
if [ -n "$prev" ] && [ -x "$prev/bin/deploy-rs-activate" ] && [ ! -x "$prev/bin/switch-to-configuration" ]; then
  cmd="$prev/bin/deploy-rs-activate"
fi
echo "ROLLBACK_COMMAND=$cmd"
nixp=$(readlink -f /run/current-system/sw/bin/nix 2>/dev/null || true)
if [ -n "$nixp" ] && [ -e "$nixp" ]; then
  echo "BACKING_NIX_EXISTS=1 $nixp"
else
  echo "BACKING_NIX_EXISTS=0 ${nixp:-}"
fi
if [ -n "$prev" ] && [ -e "$prev" ]; then
  echo "BACKING_PROFILE_EXISTS=1 $prev"
else
  echo "BACKING_PROFILE_EXISTS=0 ${prev:-}"
fi
act="$prev/bin/deploy-rs-activate"
if [ -n "$prev" ] && [ -e "$act" ]; then
  echo "BACKING_ACTIVATE_EXISTS=1 $act"
else
  echo "BACKING_ACTIVATE_EXISTS=0 $act"
fi
bootable=1
if [ ! -d /nix/store ]; then
  bootable=0
fi
if [ -z "$nixp" ] || [ ! -e "$nixp" ]; then
  bootable=0
fi
if [ -z "$prev" ] || { [ ! -e "$prev/bin/switch-to-configuration" ] && [ ! -e "$prev/bin/deploy-rs-activate" ]; }; then
  bootable=0
fi
echo "BOOTABLE_NIX=$bootable"
if [ "$bootable" = 1 ]; then
  echo "ROLLBACK_EXIT=0"
else
  echo "ROLLBACK_EXIT=1"
fi
"#
    .to_string()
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
        "rollback command: {}\nrollback exit: {}\nrollback nix under /nix: {} ({})\nprevious profile under /nix: {} ({})\nactivate-rs under /nix: {} ({})\nlive /nix SOURCE: {}",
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

fn parse_unit_what(unit: &str) -> Option<String> {
    parse_unit_kv(unit, "What=")
}

fn parse_unit_kv(unit: &str, key: &str) -> Option<String> {
    for line in unit.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix(key) else {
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

fn filesystems_attr_slice<'a>(text: &'a str, mount: &str) -> Option<&'a str> {
    let key = format!("fileSystems.\"{mount}\"");
    let mut from = 0;
    while from < text.len() {
        let rest = &text[from..];
        let i = rest.find(&key)?;
        let abs = from + i;
        let after = abs + key.len();
        let next = text.as_bytes().get(after).copied().unwrap_or(b' ');
        if !matches!(next, b'.' | b' ' | b'\t' | b'\n' | b'=' | b'{') {
            from = after;
            continue;
        }
        let tail = &text[after..];
        let rel_next = tail.find("fileSystems.").unwrap_or(tail.len());
        return Some(&text[abs..after + rel_next]);
    }
    None
}

fn parse_filesystems_device(text: &str, mount: &str) -> Option<String> {
    let slice = filesystems_attr_slice(text, mount)?;
    if let Some(i) = slice.find(".device") {
        return extract_eq_string(&slice[i..]);
    }
    if let Some(i) = slice.find("device") {
        return extract_eq_string(&slice[i..]);
    }
    None
}

fn parse_filesystems_fstype(text: &str, mount: &str) -> Option<String> {
    let slice = filesystems_attr_slice(text, mount)?;
    let i = slice.find("fsType")?;
    extract_eq_string(&slice[i..])
}

fn parse_filesystems_has_bind(text: &str, mount: &str) -> bool {
    let Some(slice) = filesystems_attr_slice(text, mount) else {
        return false;
    };
    slice.contains("\"bind\"") || slice.contains("'bind'")
}

fn extract_eq_string(s: &str) -> Option<String> {
    let after = s.split_once('=')?.1.trim();
    if after.starts_with('"') {
        let rest = after.get(1..)?;
        let end = rest.find('"')?;
        let v = rest[..end].to_string();
        return if v.is_empty() { None } else { Some(v) };
    }
    if after.starts_with('\'') {
        let rest = after.get(1..)?;
        let end = rest.find('\'')?;
        let v = rest[..end].to_string();
        return if v.is_empty() { None } else { Some(v) };
    }
    let v = after
        .split(|c: char| c == ';' || c.is_whitespace())
        .next()
        .unwrap_or("")
        .trim();
    if v.is_empty() {
        None
    } else {
        Some(v.to_string())
    }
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
