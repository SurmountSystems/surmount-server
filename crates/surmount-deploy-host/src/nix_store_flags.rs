//! Extra-disk `--store` flags for inner nix.
//!
//! A chroot extra-disk store has no nix.conf that skips setgroups. Inner
//! `nix config` and sibling `nix --store` rewrites must enable nix-command
//! and flakes on the argv, and must pass
//! `--option require-drop-supplementary-groups false`. Host `/etc/nix/nix.conf`
//! does not apply inside that store.

use crate::paths::shell_quote;

/// Feature set extra-disk `--store` must enable when the store has no nix.conf.
pub const NIX_COMMAND_FLAKES: &str = "nix-command flakes";

/// Extra-disk CA bundle. Host `/etc/ssl/certs/ca-certificates.crt` is a
/// symlink into NVMe nss-cacert. Extra-disk `--store` overlays `/nix/store`,
/// so that host path dangles. This path is on extra-disk checkout, not NVMe.
pub const EXTRA_DISK_SSL_CERT_FILE: &str = "/mnt/hdd/projects/server/.grok-scratch/ca-bundle.crt";

/// Argv inserted before the nix subcommand for extra-disk `--store`.
pub fn extra_disk_store_nix_argv(store_uri: &str) -> Vec<String> {
    vec![
        "--store".to_string(),
        store_uri.to_string(),
        "--option".to_string(),
        "build-users-group".to_string(),
        String::new(),
        "--extra-experimental-features".to_string(),
        NIX_COMMAND_FLAKES.to_string(),
        "--option".to_string(),
        "require-drop-supplementary-groups".to_string(),
        "false".to_string(),
        "--option".to_string(),
        "ssl-cert-file".to_string(),
        EXTRA_DISK_SSL_CERT_FILE.to_string(),
    ]
}

/// Shell options after `nix` and before the subcommand. No trailing space.
/// Empty `build-users-group` is quoted `''` so the shell keeps the token.
pub fn extra_disk_store_nix_options(store_uri: &str) -> String {
    format!(
        "--store {} --option build-users-group '' --extra-experimental-features '{}' --option require-drop-supplementary-groups false --option ssl-cert-file {}",
        shell_quote(store_uri),
        NIX_COMMAND_FLAKES,
        shell_quote(EXTRA_DISK_SSL_CERT_FILE)
    )
}

/// Prefix `$(nix config show` in the dry-run remote script. Echo text
/// that mentions the same words is left alone. None keeps the script.
/// The store client also gets an empty `build-users-group` so a root
/// process does not chown the store directory. `nix config show` still
/// runs.
pub fn nix_store_on_config_show(script: &str, store_uri: Option<&str>) -> String {
    let Some(uri) = store_uri.filter(|uri| !uri.is_empty()) else {
        return script.to_string();
    };
    let flagged = format!("$(nix {} config show", extra_disk_store_nix_options(uri));
    script.replace("$(nix config show", &flagged)
}

/// `just vendor` chroot store client. Physical store path, not `local://`.
pub fn vendor_chroot_store_nix_args(store: &str) -> Vec<String> {
    vec![
        "--store".to_string(),
        store.to_string(),
        "--extra-experimental-features".to_string(),
        NIX_COMMAND_FLAKES.to_string(),
        "--option".to_string(),
        "require-drop-supplementary-groups".to_string(),
        "false".to_string(),
        "--option".to_string(),
        "ssl-cert-file".to_string(),
        EXTRA_DISK_SSL_CERT_FILE.to_string(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nixos_rebuild_bin::build_line_in_store;

    const EXTRA_DISK_STORE: &str = "local:///mnt/hdd/projects/server/vendor/nix-store";

    fn argv_enables_nix_command(args: &[String]) -> bool {
        args.windows(2).any(|w| {
            w[0] == "--extra-experimental-features"
                && (w[1] == NIX_COMMAND_FLAKES || w[1] == "nix-command")
        })
    }

    fn shell_enables_nix_command(cmd: &str) -> bool {
        cmd.contains("--extra-experimental-features 'nix-command flakes'")
            || cmd.contains("--extra-experimental-features nix-command")
    }

    #[test]
    fn extra_disk_store_config_show_rewrite_enables_nix_command() {
        let script = concat!(
            r#"deploy_host_show_jobs=$(nix config show max-jobs 2>/dev/null || true)"#,
            "\n",
            r#"deploy_host_show_cores=$(nix config show cores 2>/dev/null || true)"#,
            "\n",
            r#"deploy_host_daemon_features=$(nix config show system-features 2>/dev/null || true)"#,
        );
        let got = nix_store_on_config_show(script, Some(EXTRA_DISK_STORE));
        assert!(
            !got.contains("$(nix config show"),
            "bare $(nix config show must be rewritten: {got}"
        );
        let mut store_lines = 0usize;
        for line in got.lines() {
            if line.contains("$(nix ") && line.contains("--store") {
                store_lines += 1;
                assert!(
                    shell_enables_nix_command(line),
                    "extra-disk --store nix config show must enable nix-command under a store with no nix.conf: {line}"
                );
            }
        }
        assert_eq!(store_lines, 3, "{got}");
        assert!(
            got.contains(&format!("--store {EXTRA_DISK_STORE}")),
            "{got}"
        );
        assert!(got.contains("--option build-users-group ''"), "{got}");
        let unchanged = nix_store_on_config_show(script, None);
        assert_eq!(unchanged, script);
    }

    #[test]
    fn extra_disk_store_nix_argv_enables_nix_command() {
        let args = extra_disk_store_nix_argv(EXTRA_DISK_STORE);
        assert!(
            args.windows(2)
                .any(|w| w[0] == "--store" && w[1] == EXTRA_DISK_STORE),
            "{args:?}"
        );
        assert!(
            args.windows(2)
                .any(|w| w[0] == "--option" && w[1] == "build-users-group"),
            "{args:?}"
        );
        assert!(
            argv_enables_nix_command(&args),
            "extra-disk --store argv must enable nix-command under a store with no nix.conf: {args:?}"
        );
    }

    #[test]
    fn extra_disk_store_build_line_enables_nix_command() {
        let with_store = build_line_in_store("path:/tmp/repo#mail-vps", Some(EXTRA_DISK_STORE));
        assert!(
            with_store.contains(&format!("--store {EXTRA_DISK_STORE}")),
            "{with_store}"
        );
        assert!(
            shell_enables_nix_command(&with_store),
            "extra-disk --store nix build must enable nix-command: {with_store}"
        );
        assert!(
            with_store.contains("--option build-users-group ''"),
            "{with_store}"
        );
        assert!(
            !with_store.contains("switch-to-configuration"),
            "{with_store}"
        );
    }
}
