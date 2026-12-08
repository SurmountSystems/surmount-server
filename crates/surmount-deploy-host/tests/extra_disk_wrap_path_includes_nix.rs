//! Extra-disk `--store` wrap PATH must include a nix 2.36.0 executable
//! so `just vendor` does not print `nix is not on PATH`, and must be
//! able to exec `deploy-host` so `update-flakes` and `audit-remote` do
//! not get `No such file or directory (os error 2)`. Extra-disk
//! `--store` remounts `/nix/store`, so the NVMe pin string is not
//! enough. Inner nix is `deploy-host-nix` (2.36.0 pin), not Determinate.
//! Do not wrap openssh. Same wrap as deploy-dry-run (just-recipe-apps).
//!
//! Wrap sandbox has no extra-disk vendor store at
//! `/mnt/hdd/projects/server/vendor/nix-store`, so this test does not
//! require a live pin file there. Dest-contract binds that vendor store
//! over `/nix/store` and must still quote extra-disk nix-2.36.0.

use std::path::Path;

use surmount_deploy_host::{pinned_nix_executable, resolve_tool};

const EXTRA_DISK_VENDOR_NIX_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";

fn deploy_host_wrap_make_bin_path(wrap: &str) -> &str {
    let marker = "wrapProgram $out/bin/surmount-deploy-host \\";
    let start = wrap.find(marker).expect("surmount-deploy-host wrapProgram");
    let after = &wrap[start..];
    let smoke = after.find("wrapProgram $out/bin/surmount-deploy-host-post-switch-smoke");
    let deploy_wrap = match smoke {
        Some(i) => &after[..i],
        None => after,
    };
    let list_start = deploy_wrap
        .find("lib.makeBinPath [")
        .expect("deploy-host makeBinPath");
    let rest = &deploy_wrap[list_start..];
    let list_end = rest.find(']').expect("deploy-host makeBinPath close");
    &rest[..=list_end]
}

#[test]
fn extra_disk_store_wrap_path_includes_nix_so_vendor_and_deploy_host_run() {
    let wrap = include_str!("../../../nix/packages/surmount-deploy-host.nix");
    let path = deploy_host_wrap_make_bin_path(wrap);
    assert!(
        path.contains("deployHostNix"),
        "extra-disk --store wrap PATH must include deployHostNix (nix 2.36.0 pin) so vendor can exec nix: {path}"
    );
    assert!(
        wrap.contains("deploy-host-nix.nix"),
        "inner wrap PATH nix must be nix/packages/deploy-host-nix.nix (2.36.0 pin), not Determinate"
    );
    assert!(
        wrap.contains("mail-host-nix-236-pin.nix"),
        "SURMOUNT_NIX must stay the 2.36.0 pin"
    );
    assert!(
        wrap.contains("$out/bin:${pin.storeDir}/bin")
            || wrap.contains("$out/bin:${pin.storeDir}/bin"),
        "wrap PATH must include $out/bin so update-flakes and audit-remote can exec deploy-host"
    );
    assert!(
        wrap.contains("ln -s $out/bin/surmount-deploy-host $out/bin/deploy-host"),
        "wrap must ship a deploy-host symlink of the same binary dry-run uses"
    );
    assert!(
        path.contains("pkgs.coreutils"),
        "wrap PATH must still include pkgs.coreutils: {path}"
    );
    assert!(
        path.contains("pkgs.bash"),
        "wrap PATH must still include pkgs.bash: {path}"
    );
    assert!(
        !path.contains("pkgs.openssh"),
        "do not wrap openssh: {path}"
    );
    assert!(
        !wrap.contains("pkgs.openssh"),
        "surmount-deploy-host wrap must not add pkgs.openssh"
    );
    assert!(
        !wrap.contains("8aks5953ia2xq173x9mbplnahbzlmxdn"),
        "wrap PATH nix must not be vendor Determinate 3.24.2"
    );
    assert!(
        !wrap.contains("determinate-nix"),
        "wrap PATH nix must not be Determinate"
    );

    let apps = include_str!("../../../nix/just-recipe-apps.nix");
    for name in [
        "vendor",
        "update-flakes",
        "audit-remote",
        "deploy-host",
        "deploy-dry-run",
    ] {
        assert!(
            apps.contains(&format!("\"{name}\"")),
            "just-recipe-apps must ship {name} on the same wrap as dry-run"
        );
    }
    assert!(
        apps.contains("path = bin"),
        "vendor, update-flakes, and audit-remote must be the same surmount-deploy-host wrap as deploy-dry-run"
    );
    assert!(
        apps.contains("/bin/surmount-deploy-host"),
        "recipe apps must exec the wrapped surmount-deploy-host binary"
    );

    let vendor = include_str!("../src/vendor_recipe.rs");
    assert!(
        vendor.contains("just vendor: nix is not on PATH")
            || vendor.contains("vendor_tool_not_on_path_message"),
        "vendor still fail-closes when nix is missing from wrap PATH"
    );
    assert!(
        vendor.contains("resolve_tool"),
        "vendor must resolve nix via wrap PATH / 2.36.0 pin, not Command::new(\"nix\")"
    );

    let flakes = include_str!("../src/update_maintenance.rs");
    assert!(
        flakes.contains("resolve_tool(\"nix\")") || flakes.contains("tool_path::command(\"nix\")"),
        "update-flakes must exec nix via resolve_tool so extra-disk --store does not ENOENT"
    );

    let audit = include_str!("../src/audit_remote_nix.rs");
    assert!(
        audit.contains("resolve_tool(\"nice\")")
            || audit.contains("tool_path::command(\"nice\")")
            || audit.contains("crate::tool_path::command(\"nice\")"),
        "audit-remote must exec nice from wrap PATH so extra-disk --store does not ENOENT"
    );
    assert!(
        audit.contains("resolve_tool(\"nix\")"),
        "audit-remote must pass wrap PATH nix 2.36.0 to nice, not a bare nix argv"
    );

    // Wrap sandbox: extra-disk vendor path is absent, so skip the live
    // pin. Dest-contract binds that vendor store and must still quote
    // extra-disk nix-2.36.0. Do not use pinned_nix_executable().is_some()
    // as the gate: extra-disk wrap chroot `/nix/store` can hold the pin
    // as a copied deployHostNix input after wrap PATH lists it.
    let extra_disk_vendor_present = Path::new(EXTRA_DISK_VENDOR_NIX_STORE).is_dir();
    if extra_disk_vendor_present {
        let pin = pinned_nix_executable()
            .expect("dest-contract extra-disk vendor store bound must yield pinned nix-2.36.0");
        let resolved = resolve_tool("nix");
        eprintln!("QUOTE_PROGRAM={}", resolved.display());
        assert_eq!(
            resolved,
            pin,
            "QUOTE_PROGRAM must be extra-disk nix-2.36.0 pin: {} vs {}",
            resolved.display(),
            pin.display()
        );
        assert_ne!(
            resolved.as_os_str(),
            "nix",
            "dest-contract must not exec PATH-only nix when extra-disk vendor store is bound: {resolved:?}"
        );
        let text = resolved.to_string_lossy();
        assert!(
            text.contains("nix-2.36.0"),
            "QUOTE_PROGRAM extra-disk nix-2.36.0: {text}"
        );
    }
}
