//! Extra-disk `nix run .#deploy-dry-run` must not exec extra-disk
//! `ld-linux-x86-64.so.2` and must not glob extra-disk `*-glibc-2.44*/lib`.
//! Extra-disk `--store` must run as root, not as nixbuilder.
//!
//! Unique remaining this dest-contract would have caught (quoted extra-disk
//! `nix run .#deploy-dry-run`, store `/mnt/hdd/projects/server/vendor/nix-store`,
//! CWD `/mnt/hdd/projects/server`, flake `.`):
//!
//! 1. EXIT=127 START=`2026-12-08T05:32:14Z` END=`05:32:22Z`
//!    `exec extra-disk ld-linux-x86-64.so.2 --library-path globbed glibc-2.44`
//!    is not the glibc nix-2.36.0 was linked against:
//!    `undefined symbol: __pointer_chk_guard, version GLIBC_PRIVATE`
//!    against extra-disk `754mnxiiif3q5jm5qvczm0a0d50bp9zf-glibc-2.44-57`.
//! 2. EXIT=1 START=`2026-12-08T05:34:31Z` END=`05:34:39Z`
//!    extra-disk `--store` as nixbuilder:
//!    `error: changing ownership of "/mnt/hdd/projects/server/vendor/nix-store/nix/store": Invalid argument`
//!
//! Proven extra-disk wrap / systemd helper class: PATH wrap with the RPATH
//! glibc nix-2.36.0 was linked against (not a glob), extra-disk `--store`,
//! flake `.`, root. Do not set `require-sigs` false. Do not wrap
//! `pkgs.openssh`. Do not add git to wrap `makeBinPath`. Do not use flake
//! ref `path:/mnt/hdd/projects/server`.

const UNIQUE_REMAINING_GLIBC_PRIVATE: &str =
    "undefined symbol: __pointer_chk_guard, version GLIBC_PRIVATE";
const UNIQUE_REMAINING_CHOWN: &str = "changing ownership of \"/mnt/hdd/projects/server/vendor/nix-store/nix/store\": Invalid argument";
const LD_LINUX: &str = "ld-linux-x86-64.so.2";
const GLIBC_GLOB: &str = "*-glibc-2.44*/lib";
const LIBNIXUTIL: &str = "libnixutil.so.2.36.0";
const EXTRA_DISK_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const FORBIDDEN_PATH_FLAKE: &str = "path:/mnt/hdd/projects/server";
const NIXBUILDER_AT: &str = "nixbuilder@";

fn driver_text() -> &'static str {
    include_str!("../../../nix/deploy-dry-run-horizon.nix")
}

fn non_comment_lines(driver: &str) -> Vec<&str> {
    driver
        .lines()
        .filter(|line| !line.trim().starts_with('#'))
        .collect()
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

fn nix_lib_on_dynamic_loader(driver: &str) -> bool {
    driver.contains("LD_LIBRARY_PATH")
        && (driver.contains("/lib") || driver.contains("makeLibraryPath"))
        && driver.contains(LIBNIXUTIL)
}

fn glibc_from_nix_elf_rpath_or_interpreter(driver: &str) -> bool {
    let rpath = driver.contains("patchelf --print-rpath")
        || driver.contains("patchelf --print-interpreter")
        || driver.contains("print-interpreter")
        || driver.contains("print-rpath");
    let needed = driver.contains("patchelf --print-needed") || driver.contains("readelf -d");
    rpath || needed
}

fn extra_disk_store_as_nixbuilder(driver: &str) -> bool {
    let joined = non_comment_lines(driver).join("\n");
    if !joined.contains(&format!("--store {EXTRA_DISK_STORE}")) {
        return false;
    }
    joined.contains(NIXBUILDER_AT) || joined.contains("nixbuilder@surmount-1")
}

fn extra_disk_local_exec_requires_root(driver: &str) -> bool {
    let joined = non_comment_lines(driver).join("\n");
    let id_root = joined.contains("id -u")
        && (joined.contains("id -u\"")
            || joined.contains("$(id -u)")
            || joined.contains("`id -u`")
            || joined.contains("id -u "));
    let euid = joined.contains("EUID") && (joined.contains("EUID") && joined.contains("0"));
    let root_eq = joined.contains("id -u") && joined.contains("!= 0")
        || joined.contains("id -u") && joined.contains("-ne 0")
        || joined.contains("EUID") && joined.contains("-ne 0")
        || joined.contains("EUID") && joined.contains("!= 0");
    (id_root && root_eq) || (euid && root_eq)
}

fn make_bin_path_slice(driver: &str) -> Option<&str> {
    let start = driver.find("makeBinPath")?;
    let rest = &driver[start..];
    let end = rest.find(']').unwrap_or(rest.len());
    Some(&rest[..=end.min(rest.len().saturating_sub(1))])
}

#[test]
fn horizon_deploy_dry_run_must_not_exec_extra_disk_ld_linux_or_glob_glibc_244_or_store_as_nixbuilder()
 {
    let driver = driver_text();
    let flake = include_str!("../../../flake.nix");

    assert!(
        flake.contains("./nix/deploy-dry-run-horizon.nix"),
        "flake apps.deploy-dry-run must still import the horizon driver"
    );

    // EXIT=127: exec extra-disk ld-linux with globbed glibc-2.44 is GLIBC_PRIVATE.
    let execs = exec_lines(driver);
    assert!(
        !execs.is_empty(),
        "horizon driver must still exec extra-disk --store dry-run"
    );
    for line in &execs {
        assert!(
            !line.contains(LD_LINUX),
            "exec extra-disk {LD_LINUX} is not the glibc nix-2.36.0 was linked against ({UNIQUE_REMAINING_GLIBC_PRIVATE}): {line}"
        );
        assert!(
            !line.contains("--library-path"),
            "exec extra-disk ld-linux --library-path globbed glibc-2.44 is {UNIQUE_REMAINING_GLIBC_PRIVATE}: {line}"
        );
        assert!(
            !line.contains(NIXBUILDER_AT),
            "extra-disk --store must not exec as nixbuilder ({UNIQUE_REMAINING_CHOWN}): {line}"
        );
    }
    let body = non_comment_lines(driver).join("\n");
    assert!(
        !body.contains(LD_LINUX),
        "driver must not name extra-disk {LD_LINUX} (do not exec extra-disk ld-linux; unique remaining {UNIQUE_REMAINING_GLIBC_PRIVATE}): {driver}"
    );
    assert!(
        !body.contains(GLIBC_GLOB) && !body.contains("*-glibc-2.44"),
        "driver must not glob extra-disk {GLIBC_GLOB} (that is not the glibc nix-2.36.0 was linked against; unique remaining {UNIQUE_REMAINING_GLIBC_PRIVATE}): {driver}"
    );

    // PATH wrap with the RPATH glibc nix-2.36.0 was linked against, not a glob.
    assert!(
        path_wraps_pinned_nix_bin_before_exec(driver),
        "wrap PATH must put extra-disk nix-2.36.0/bin first: {driver}"
    );
    assert!(
        driver.contains(LIBNIXUTIL),
        "driver must still name {LIBNIXUTIL} so extra-disk nix-2.36.0 can load it: {driver}"
    );
    assert!(
        nix_lib_on_dynamic_loader(driver),
        "PATH wrap must put extra-disk nix-2.36.0 lib on LD_LIBRARY_PATH / RPATH: {driver}"
    );
    assert!(
        !body.contains("glibc_lib=") || glibc_from_nix_elf_rpath_or_interpreter(driver),
        "if the driver names a glibc lib dir, it must come from extra-disk nix-2.36.0 ELF RPATH or interpreter, not a glob of extra-disk glibc-2.44: {driver}"
    );

    // EXIT=1: extra-disk --store as nixbuilder cannot chown extra-disk store.
    assert!(
        !extra_disk_store_as_nixbuilder(driver),
        "extra-disk --store as nixbuilder is {UNIQUE_REMAINING_CHOWN}: {driver}"
    );
    assert!(
        extra_disk_local_exec_requires_root(driver),
        "extra-disk --store local exec must fail-closed unless root (proven systemd helper class; unique remaining {UNIQUE_REMAINING_CHOWN}): {driver}"
    );
    assert!(
        driver.contains("root@surmount-1"),
        "ssh extra-disk --store stays root@surmount-1, not nixbuilder: {driver}"
    );
    assert!(
        !body.contains("User=nixbuilder") && !body.contains("user nixbuilder"),
        "extra-disk --store must not run as nixbuilder: {driver}"
    );

    // Adjacent wrap and unsigned-cargo dest-contracts must stay green.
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
