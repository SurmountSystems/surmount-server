//! Extra-disk / horizon `nix run .#deploy-dry-run` wrap must exec pinned
//! Nix 2.36.0 that can load `libnixutil.so.2.36.0`.
//!
//! Unique remaining this dest-contract would have caught (quoted extra-disk
//! `nix run .#deploy-dry-run`, store `/mnt/hdd/projects/server/vendor/nix-store`,
//! CWD `/mnt/hdd/projects/server`, flake `.`):
//!
//! 1. EXIT=127 START=`2026-12-08T05:10:29Z` END=`05:10:36Z`
//!    interpolating extra-disk nix-2.36.0 ELF without its lib dir:
//!    `error while loading shared libraries: libnixutil.so.2.36.0`
//! 2. EXIT=126 START=`2026-12-08T05:13:35Z` END=`05:13:42Z`
//!    `exec: nix: cannot execute: Is a directory` (checkout `nix/`)
//! 3. EXIT=2 START=`2026-12-08T05:14:42Z` END=`05:14:49Z`
//!    `deploy-dry-run: /run/current-system/sw/bin/nix missing or not executable`
//!    (live generation is 26.05). Wrap PATH is pinned Nix 2.36, not that path.
//!
//! Do not set `require-sigs` false. Do not wrap `pkgs.openssh`. Do not add
//! git to wrap `makeBinPath`. Do not use flake ref `path:/mnt/hdd/projects/server`.

const UNIQUE_REMAINING_EXIT2: &str =
    "deploy-dry-run: /run/current-system/sw/bin/nix missing or not executable";
const LIBNIXUTIL: &str = "libnixutil.so.2.36.0";
const CURRENT_SYSTEM_NIX: &str = "/run/current-system/sw/bin/nix";
const EXTRA_DISK_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";
const CHECKOUT_NIX_DIR_EXEC: &str = "exec: nix: cannot execute: Is a directory";

fn driver_text() -> &'static str {
    include_str!("../../../nix/deploy-dry-run-horizon.nix")
}

fn exec_lines(driver: &str) -> Vec<&str> {
    driver
        .lines()
        .filter(|line| {
            let trimmed = line.trim();
            trimmed.contains("exec ") && !trimmed.starts_with('#')
        })
        .collect()
}

fn path_wraps_pinned_nix_bin_before_exec(driver: &str) -> bool {
    driver.contains("nix-2.36.0")
        && (driver.contains("export PATH=") || driver.contains("PATH=\""))
        && (driver.contains("/bin:") || driver.contains("/bin:$PATH") || driver.contains("/bin:$"))
}

fn lib_dir_on_dynamic_loader(driver: &str) -> bool {
    driver.contains("LD_LIBRARY_PATH")
        && (driver.contains("/lib") || driver.contains("makeLibraryPath"))
        && driver.contains(LIBNIXUTIL)
}

fn interpolates_store_nix_elf_without_lib(driver: &str) -> bool {
    let eval_interpolated = driver.contains("${pkgs.nix}/bin/nix")
        || driver.contains("${pkgs.nix.outPath}")
        || driver.contains("shebang") && driver.contains("nix-2.36.0/bin/nix");
    eval_interpolated && !lib_dir_on_dynamic_loader(driver)
}

fn make_bin_path_slice(driver: &str) -> Option<&str> {
    let start = driver.find("makeBinPath")?;
    let rest = &driver[start..];
    let end = rest.find(']').unwrap_or(rest.len());
    Some(&rest[..=end.min(rest.len().saturating_sub(1))])
}

#[test]
fn horizon_deploy_dry_run_must_wrap_pinned_nix_236_lib_not_exec_checkout_nix_dir_or_require_current_system()
 {
    let driver = driver_text();
    let flake = include_str!("../../../flake.nix");

    assert!(
        flake.contains("./nix/deploy-dry-run-horizon.nix"),
        "flake apps.deploy-dry-run must still import the horizon driver"
    );

    // EXIT=126: exec of PATH `nix` that is checkout nix/ directory.
    let execs = exec_lines(driver);
    for line in &execs {
        let bare_nix = line.contains("exec nix ")
            || line.contains("exec nix\n")
            || line.trim_end().ends_with("exec nix")
            || line.contains("exec nix --");
        if bare_nix {
            assert!(
                path_wraps_pinned_nix_bin_before_exec(driver),
                "bare `exec nix` without wrapping extra-disk nix-2.36.0/bin first on PATH resolves to checkout nix/ ({CHECKOUT_NIX_DIR_EXEC}): {line}"
            );
        }
        assert!(
            !line.contains("exec ./nix") && !line.contains("exec nix/"),
            "driver must not exec checkout nix/ directory: {line}"
        );
    }
    assert!(
        path_wraps_pinned_nix_bin_before_exec(driver),
        "wrap PATH must put extra-disk nix-2.36.0/bin first so `nix` is the ELF, not checkout nix/ ({CHECKOUT_NIX_DIR_EXEC}): {driver}"
    );
    assert!(
        !driver.contains("PATH=\".:") && !driver.contains("PATH=.:"),
        "wrap PATH must not put checkout `.` first (that makes `nix` the nix/ directory): {driver}"
    );

    // EXIT=2: fail closed solely because live 26.05 current-system nix is missing.
    assert!(
        !driver.contains(UNIQUE_REMAINING_EXIT2),
        "driver must not fail closed with unique remaining {UNIQUE_REMAINING_EXIT2}"
    );
    assert!(
        !driver.contains(CURRENT_SYSTEM_NIX),
        "wrap PATH is pinned Nix 2.36, not live 26.05 {CURRENT_SYSTEM_NIX}: {driver}"
    );

    // EXIT=127: extra-disk nix-2.36.0 must load libnixutil.so.2.36.0.
    assert!(
        driver.contains(LIBNIXUTIL),
        "driver must name {LIBNIXUTIL} so extra-disk nix-2.36.0 can load it (EXIT=127): {driver}"
    );
    assert!(
        lib_dir_on_dynamic_loader(driver),
        "interpolating or execing extra-disk nix-2.36.0 without its lib dir is EXIT=127; wrap must put that lib dir on LD_LIBRARY_PATH: {driver}"
    );
    assert!(
        !interpolates_store_nix_elf_without_lib(driver),
        "Nix-eval interpolation of a store nix ELF without its lib dir is EXIT=127: {driver}"
    );

    // Adjacent unsigned-cargo dest-contract must stay green.
    assert!(
        driver.contains(&format!("--store {EXTRA_DISK_STORE}")),
        "horizon driver must pass extra-disk --store on surmount-1: {driver}"
    );
    assert!(
        !driver.contains("require-sigs"),
        "do not set require-sigs false: {driver}"
    );
    assert!(
        !driver.contains("pkgs.openssh"),
        "do not wrap pkgs.openssh: {driver}"
    );
    assert!(
        !driver.contains("packages.surmount-deploy-host")
            && !driver.contains("surmount-just-recipe-apps"),
        "horizon driver must not realize the crane farm (unsigned extra-disk cargo): {driver}"
    );
    let forbidden_checkout_ref = format!("{FORBIDDEN_PATH_FLAKE}\"");
    assert!(
        !driver.contains(&forbidden_checkout_ref)
            && !driver.contains(&format!("{FORBIDDEN_PATH_FLAKE}#")),
        "forbidden extra-disk checkout flake ref {FORBIDDEN_PATH_FLAKE}: {driver}"
    );
    if let Some(bin_path) = make_bin_path_slice(driver) {
        assert!(
            !bin_path.contains("git") && !bin_path.contains("pkgs.git"),
            "do not add git to wrap makeBinPath: {bin_path}"
        );
        assert!(
            !bin_path.contains("openssh") && !bin_path.contains("pkgs.openssh"),
            "do not wrap pkgs.openssh in makeBinPath: {bin_path}"
        );
    }
    assert!(
        !driver.contains("pkgs.git"),
        "do not add git to wrap makeBinPath: {driver}"
    );
    assert!(
        driver.contains("run .#surmount-deploy-host") || driver.contains("run .#deploy-dry-run"),
        "extra-disk --store must still run a real dry-run that builds the closure and does not switch: {driver}"
    );
    assert!(
        driver.contains("max-jobs 32") && driver.contains("cores 32"),
        "extra-disk dry-run stays 32 jobs: {driver}"
    );
    assert!(
        driver.contains("program = \"${program}\""),
        "flake apps.deploy-dry-run.program must interpolate the writeTextFile derivation to a string: {driver}"
    );
}
