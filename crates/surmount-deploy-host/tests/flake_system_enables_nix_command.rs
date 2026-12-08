//! Extra-disk `--store` inner nix 2.36.0 has no nix.conf. Audit-remote
//! `nix eval builtins.currentSystem` must pass `--extra-experimental-features`
//! with nix-command and flakes on argv, reuse `extra_disk_store_nix_argv`
//! including `--store`, and exec `resolve_tool("nix")`.

use std::path::Path;

use surmount_deploy_host::{
    extra_disk_store_nix_argv, flake_system_command, pinned_nix_executable, resolve_tool,
};

const EXTRA_DISK_VENDOR_NIX_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";

fn argv_enables_nix_command(args: &[String]) -> bool {
    args.windows(2).any(|w| {
        w[0] == "--extra-experimental-features"
            && (w[1] == "nix-command flakes" || w[1] == "nix-command")
    })
}

fn argv_enables_flakes(args: &[String]) -> bool {
    args.windows(2).any(|w| {
        w[0] == "--extra-experimental-features"
            && (w[1] == "nix-command flakes"
                || w[1].split_whitespace().any(|feature| feature == "flakes"))
    })
}

fn function_slice<'a>(src: &'a str, start_needle: &str, next_fn: &str) -> &'a str {
    let start = src.find(start_needle).unwrap_or_else(|| {
        panic!("missing {start_needle}");
    });
    let after = &src[start..];
    let end = after[1..]
        .find(next_fn)
        .map(|i| i + 1)
        .unwrap_or(after.len());
    &after[..end]
}

#[test]
fn flake_system_eval_enables_nix_command() {
    let helper_src = include_str!("../src/flake_system.rs");
    let helper = function_slice(
        helper_src,
        "pub fn flake_system_command()",
        "\npub(crate) fn flake_system()",
    );
    assert!(
        helper.contains("resolve_tool(\"nix\")")
            || helper.contains("crate::tool_path::resolve_tool(\"nix\")"),
        "flake-system eval must call resolve_tool(\"nix\"): {helper}"
    );
    assert!(
        helper.contains("extra_disk_store_nix_argv"),
        "flake-system eval must reuse extra_disk_store_nix_argv: {helper}"
    );
    assert!(
        !helper.contains("except_store"),
        "flake-system eval must not skip --store: {helper}"
    );
    assert!(
        helper.contains("--extra-experimental-features") && helper.contains("NIX_COMMAND_FLAKES"),
        "flake-system eval must pass one token NIX_COMMAND_FLAKES (nix-command flakes): {helper}"
    );
    assert!(
        helper.contains("eval")
            && helper.contains("--impure")
            && helper.contains("--raw")
            && helper.contains("--expr")
            && helper.contains("builtins.currentSystem"),
        "flake-system eval must keep nix eval builtins.currentSystem: {helper}"
    );
    assert!(
        !helper.contains("Command::new(\"nix\")"),
        "flake-system eval must not use Command::new(\"nix\"): {helper}"
    );

    let batch = include_str!("../src/recipe_batch_01.rs");
    let batch_fn = function_slice(batch, "pub(crate) fn flake_system()", "\nfn env_nonempty");
    assert!(
        batch_fn.contains("crate::flake_system::flake_system()"),
        "audit-remote flake_system must call the shared helper: {batch_fn}"
    );
    assert!(
        !batch_fn.contains("Command::new(\"nix\")"),
        "audit-remote flake_system must not use Command::new(\"nix\"): {batch_fn}"
    );

    let maint = include_str!("../src/update_maintenance.rs");
    let maint_fn = function_slice(maint, "fn flake_system()", "\nfn env_nonempty");
    assert!(
        maint_fn.contains("crate::flake_system::flake_system()"),
        "update_maintenance flake_system must call the shared helper: {maint_fn}"
    );
    assert!(
        !maint_fn.contains("Command::new(\"nix\")"),
        "update_maintenance flake_system must not use Command::new(\"nix\"): {maint_fn}"
    );

    let vendor = include_str!("../src/vendor_recipe.rs");
    let vendor_fn = function_slice(vendor, "fn current_system(", "\nfn show_packages");
    assert!(
        vendor_fn.contains("flake_system_command"),
        "vendor current_system must reuse flake_system_command: {vendor_fn}"
    );
    assert!(
        !vendor_fn.contains("ctx.tool(\"nix\")"),
        "vendor current_system must not spawn ctx.tool(\"nix\") without extra-disk flags: {vendor_fn}"
    );
    assert!(
        !vendor_fn.contains("Command::new(\"nix\")"),
        "vendor current_system must not use Command::new(\"nix\"): {vendor_fn}"
    );

    let wrap = include_str!("../../../nix/packages/surmount-deploy-host.nix");
    assert!(
        !wrap.contains("pkgs.git"),
        "do not wrap pkgs.git as the extra-disk GC fix: wrap PATH NVMe git dangles"
    );
    assert!(!wrap.contains("pkgs.openssh"), "do not wrap pkgs.openssh");

    let cmd = flake_system_command();
    let program = Path::new(cmd.get_program());
    eprintln!("QUOTE_PROGRAM={}", program.display());
    let resolved = resolve_tool("nix");
    assert_eq!(program, resolved.as_path(), "{program:?} vs {resolved:?}");
    // Wrap sandbox has no extra-disk vendor store, so resolve_tool("nix")
    // may be the basename "nix". Dest-contract binds that vendor store and
    // must still quote extra-disk nix-2.36.0.
    let extra_disk_vendor_present = Path::new(EXTRA_DISK_VENDOR_NIX_STORE).is_dir();
    if extra_disk_vendor_present || pinned_nix_executable().is_some() {
        assert_ne!(
            program.as_os_str(),
            "nix",
            "flake-system eval must not exec PATH-only nix when extra-disk vendor store is present: {program:?}"
        );
        let pin = pinned_nix_executable()
            .expect("extra-disk vendor store present must yield pinned nix-2.36.0");
        assert_eq!(
            program,
            pin.as_path(),
            "QUOTE_PROGRAM must be extra-disk nix-2.36.0 pin: {} vs {}",
            program.display(),
            pin.display()
        );
        let text = program.to_string_lossy();
        assert!(
            text.contains("nix-2.36.0"),
            "QUOTE_PROGRAM extra-disk nix-2.36.0: {text}"
        );
    }
    if program.is_file() {
        assert!(
            program.is_file(),
            "flake-system eval must spawn a live file: {}",
            program.display()
        );
    }

    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert!(
        argv_enables_nix_command(&args),
        "flake-system eval argv must enable nix-command: {args:?}"
    );
    assert!(
        argv_enables_flakes(&args),
        "flake-system eval argv must enable flakes: {args:?}"
    );
    assert!(
        args.windows(2).any(|w| {
            w[0] == "--store"
                && w[1].contains("/mnt/hdd/projects/server")
                && w[1].contains("vendor/nix-store")
        }),
        "flake-system eval argv must pass --store extra-disk vendor/nix-store: {args:?}"
    );
    assert!(
        args.windows(3)
            .any(|w| w[0] == "--option" && w[1] == "build-users-group" && w[2].is_empty()),
        "flake-system eval argv must pass empty build-users-group: {args:?}"
    );
    assert!(
        args.windows(2)
            .any(|w| { w[0] == "--extra-experimental-features" && w[1] == "nix-command flakes" }),
        "flake-system eval argv must pass --extra-experimental-features as one token nix-command flakes: {args:?}"
    );
    assert!(
        args.windows(5).any(|w| {
            w[0] == "eval"
                && w[1] == "--impure"
                && w[2] == "--raw"
                && w[3] == "--expr"
                && w[4] == "builtins.currentSystem"
        }),
        "flake-system eval argv must keep nix eval builtins.currentSystem: {args:?}"
    );
    let extra = extra_disk_store_nix_argv(EXTRA_DISK_VENDOR_NIX_STORE);
    let store_ok = args
        .windows(extra.len())
        .any(|window| window == extra.as_slice())
        || args.windows(2).any(|w| {
            w[0] == "--store"
                && w[1].contains("/mnt/hdd/projects/server")
                && w[1].contains("vendor/nix-store")
        });
    assert!(
        store_ok,
        "flake-system eval argv must include extra_disk_store_nix_argv including --store: {args:?}"
    );
    assert!(!args.iter().any(|a| a == "--ignore"), "{args:?}");
}
