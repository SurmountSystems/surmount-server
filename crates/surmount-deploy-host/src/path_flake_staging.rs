//! `path:` flakes copy the directory into the Nix store, including
//! gitignored `vendor/`. Extra-disk `vendor/nix-store` must not be
//! ingested into `/nix/store`.
//!
//! A `git+file:` ref would honor `.gitignore` `/vendor/` and would also
//! drop gitignored `host-local/`. Staging keeps host-local and strips
//! vendor. The staging directory is not the extra-disk checkout and not
//! `/root/surmount-server` (that tree still has a leftover vendor store).

use std::path::{Path, PathBuf};

use crate::local_on_target::MAIL_HOST_BUILD_CHECKOUT;
use crate::paths::shell_quote;

/// Vendor-free tree the mail-host `path:` flake reads after the guard.
/// Not extra-disk. Not `/root/surmount-server`. Extra-disk same-host
/// dry-run uses [`extra_disk_path_flake_dest`] instead: `/root` is not
/// writable in that sandbox.
pub const PATH_FLAKE_STAGING_DIR: &str = "/root/surmount-path-flake";

/// Vendor-free extra-disk dest. Inside `.grok-scratch` so rsync must
/// exclude that directory or dest-in-source recurses.
pub const EXTRA_DISK_PATH_FLAKE_DEST: &str = "/mnt/hdd/projects/server/.grok-scratch/path-flake";

const DIR_VAR: &str = "surmount_path_flake_dir";

/// Extra-disk same-host dest. Not [`PATH_FLAKE_STAGING_DIR`].
pub fn extra_disk_path_flake_dest() -> PathBuf {
    PathBuf::from(EXTRA_DISK_PATH_FLAKE_DEST)
}

/// Inner `path:` ref after the extra-disk guard. Not the extra-disk
/// checkout (WIDTH_EVAL) and not `/root/surmount-path-flake`.
pub fn extra_disk_path_flake_ref() -> String {
    format!("path:{EXTRA_DISK_PATH_FLAKE_DEST}#mail-vps")
}

/// Extra-disk same-host rsync must not pass `--chown`. Archive `-a`
/// still needs `--no-owner --no-group` in the guard.
pub fn extra_disk_rsync_chown_args() -> Vec<String> {
    Vec::new()
}

/// Extra-disk same-host rsync excludes. `.grok-scratch` holds dest and
/// leftover mode-0600 files. `vendor/` is extra-disk `vendor/nix-store`.
pub fn extra_disk_rsync_exclude_args() -> Vec<String> {
    vec![
        "--exclude".into(),
        ".git/".into(),
        "--exclude".into(),
        "result".into(),
        "--exclude".into(),
        "result-*".into(),
        "--exclude".into(),
        "crates/target/".into(),
        "--exclude".into(),
        "target/".into(),
        "--exclude".into(),
        "vendor/".into(),
        "--exclude".into(),
        ".grok-scratch".into(),
        "--exclude".into(),
        ".agents/".into(),
        "--exclude".into(),
        ".env".into(),
        "--exclude".into(),
        ".env.*".into(),
        "--exclude".into(),
        "*.pem".into(),
        "--exclude".into(),
        "*.agekey".into(),
        "--exclude".into(),
        "*.p12".into(),
        "--exclude".into(),
        "*.pfx".into(),
        "--exclude".into(),
        "id_ed25519".into(),
        "--exclude".into(),
        "id_rsa".into(),
        "--exclude".into(),
        "id_ecdsa".into(),
        "--exclude".into(),
        "id_dsa".into(),
        "--exclude".into(),
        "keys.txt".into(),
        "--exclude".into(),
        "secrets.yaml".into(),
        "--exclude".into(),
        "secrets.yml".into(),
        "--exclude".into(),
        "secrets/".into(),
        "--exclude".into(),
        "**/secrets.yaml".into(),
        "--exclude".into(),
        "**/secrets.yml".into(),
    ]
}

/// Readable vendor-free tree inner nix fetches after the extra-disk guard.
pub fn extra_disk_source_tree_for_inner_nix() -> PathBuf {
    extra_disk_path_flake_dest()
}

fn is_extra_disk_checkout(dir: &str) -> bool {
    dir.trim().trim_end_matches('/') == MAIL_HOST_BUILD_CHECKOUT
}

fn staging_dir_for(dir: &str) -> &'static str {
    if is_extra_disk_checkout(dir) {
        EXTRA_DISK_PATH_FLAKE_DEST
    } else {
        PATH_FLAKE_STAGING_DIR
    }
}

fn rsync_archive_flags(extra_disk: bool) -> &'static str {
    if extra_disk {
        "-a --no-owner --no-group"
    } else {
        "-a"
    }
}

fn rsync_exclude_cli() -> &'static str {
    "--exclude .git/ --exclude result --exclude result-* --exclude crates/target/ --exclude target/ --exclude vendor/ --exclude .grok-scratch --exclude .agents/ --exclude .env --exclude .env.* --exclude '*.pem' --exclude '*.agekey' --exclude '*.p12' --exclude '*.pfx' --exclude id_ed25519 --exclude id_rsa --exclude id_ecdsa --exclude id_dsa --exclude keys.txt --exclude secrets.yaml --exclude secrets.yml --exclude secrets/ --exclude '**/secrets.yaml' --exclude '**/secrets.yml'"
}

/// `path:/dir#attr` -> (`/dir`, `attr`). Other flake refs are None.
pub fn path_colon_parts(flake_ref: &str) -> Option<(&str, &str)> {
    let rest = flake_ref.strip_prefix("path:")?;
    let (dir, attr) = rest.split_once('#')?;
    if dir.is_empty() || attr.is_empty() {
        None
    } else {
        Some((dir, attr))
    }
}

/// True when `dir/vendor/nix-store` exists on this machine.
pub fn has_vendor_nix_store(dir: &str) -> bool {
    Path::new(dir.trim().trim_end_matches('/'))
        .join("vendor")
        .join("nix-store")
        .is_dir()
}

/// Flake ref whose directory is the guard's shell variable.
/// Not passed through `shell_quote`: `$` must expand.
pub fn nix_flake_ref_using_dir_var(attr: &str) -> String {
    format!("path:${DIR_VAR}#{attr}")
}

/// Bash that copies `dir` to the path-flake dest without `vendor/` when
/// that directory contains `vendor/nix-store`. Extra-disk checkout dest
/// is [`EXTRA_DISK_PATH_FLAKE_DEST`]. Host-local stays.
pub fn vendor_guard_bash(dir: &str) -> String {
    let dir_q = shell_quote(dir);
    let extra_disk = is_extra_disk_checkout(dir);
    let staging_q = shell_quote(staging_dir_for(dir));
    let archive = rsync_archive_flags(extra_disk);
    let excludes = rsync_exclude_cli();
    format!(
        r#"{DIR_VAR}={dir_q}
if [ -d "${DIR_VAR}/vendor/nix-store" ]; then
  mkdir -p {staging_q}
  rsync {archive} --delete {excludes} "${DIR_VAR}"/ {staging_q}/
  if [ -d {staging_q}/vendor ]; then
    rm -rf -- {staging_q}/vendor
  fi
  {DIR_VAR}={staging_q}
fi
"#
    )
}

/// Guard script plus the flake ref `nix build` should receive.
/// Non-`path:` refs keep the original quoted string and no guard.
pub fn guard_and_flake_ref(flake_ref: &str) -> (String, String) {
    match path_colon_parts(flake_ref) {
        Some((dir, attr)) => (vendor_guard_bash(dir), nix_flake_ref_using_dir_var(attr)),
        None => (String::new(), shell_quote(flake_ref)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn path_colon_splits_dir_and_attr() {
        assert_eq!(
            path_colon_parts("path:/mnt/hdd/projects/server#mail-vps"),
            Some(("/mnt/hdd/projects/server", "mail-vps"))
        );
        assert_eq!(path_colon_parts(".#mail-vps"), None);
        assert_eq!(path_colon_parts("path:/tmp/repo"), None);
    }

    #[test]
    fn vendor_store_probe_uses_nix_store_dir() {
        let root =
            std::env::temp_dir().join(format!("surmount-path-flake-vendor-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("vendor").join("nix-store")).unwrap();
        assert!(has_vendor_nix_store(&root.to_string_lossy()));
        fs::create_dir_all(root.join("vendor-only")).unwrap();
        assert!(!has_vendor_nix_store(
            &root.join("vendor-only").to_string_lossy()
        ));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn guard_rsyncs_to_staging_and_does_not_rm_extra_disk_vendor() {
        let bash = vendor_guard_bash("/mnt/hdd/projects/server");
        assert!(
            bash.contains("surmount_path_flake_dir=/mnt/hdd/projects/server"),
            "{bash}"
        );
        assert!(
            bash.contains("vendor/nix-store"),
            "guard must key off the vendor store: {bash}"
        );
        assert!(
            bash.contains("--exclude vendor/"),
            "staging rsync must exclude vendor/: {bash}"
        );
        assert!(
            !bash.contains("--exclude host-local"),
            "path flake must keep host-local: {bash}"
        );
        assert!(
            bash.contains("rm -rf -- /mnt/hdd/projects/server/.grok-scratch/path-flake/vendor"),
            "strip leftover vendor only under extra-disk staging: {bash}"
        );
        assert!(
            !bash.contains("/root/surmount-path-flake"),
            "extra-disk same-host must not rsync into /root/surmount-path-flake: {bash}"
        );
        assert!(
            bash.contains("--exclude .grok-scratch"),
            "staging rsync must exclude .grok-scratch: {bash}"
        );
        assert!(
            bash.contains("--no-owner") && bash.contains("--no-group"),
            "extra-disk rsync must not preserve owner/group: {bash}"
        );
        assert!(
            !bash.contains("--chown"),
            "extra-disk rsync must not pass --chown: {bash}"
        );
        assert!(
            !bash.contains("rm -rf -- /mnt/hdd/projects/server/vendor"),
            "must not delete extra-disk vendor: {bash}"
        );
        assert!(
            !bash.contains("rm -rf -- /root/surmount-server/vendor"),
            "must not delete leftover checkout vendor: {bash}"
        );
        assert_eq!(PATH_FLAKE_STAGING_DIR, "/root/surmount-path-flake");
        assert_eq!(
            extra_disk_path_flake_dest().as_os_str(),
            EXTRA_DISK_PATH_FLAKE_DEST
        );
        assert!(extra_disk_rsync_chown_args().is_empty());
    }

    #[test]
    fn nix_ref_uses_the_guard_variable() {
        assert_eq!(
            nix_flake_ref_using_dir_var("mail-vps"),
            "path:$surmount_path_flake_dir#mail-vps"
        );
        let (guard, nix_ref) = guard_and_flake_ref("path:/tmp/repo#mail-vps");
        assert!(guard.contains("surmount_path_flake_dir=/tmp/repo"));
        assert_eq!(nix_ref, "path:$surmount_path_flake_dir#mail-vps");
    }
}
