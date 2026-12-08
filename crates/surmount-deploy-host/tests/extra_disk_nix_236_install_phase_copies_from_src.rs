//! Extra-disk `--store` installPhase of `deploy-host-nix.nix` must copy
//! executable `bin/nix` from unpacked `$src` / source root
//! `nix-2.36.0-x86_64-linux` (official tarball) or from `pkgs.nix` when
//! that is src. It must not fail only because NVMe-absolute `4pzvkzvv`
//! is absent after unpackPhase already unpacked the tarball.
//!
//! Unique remaining extra-disk drv
//! `p82zv2gy3zrfrzpy9l8xnjp061mnl7f8-nix-2.36.0.drv` builder log:
//! unpacking `nix-2.36.0-x86_64-linux.tar.xz`, source root
//! `nix-2.36.0-x86_64-linux`, then
//! `mail-host 2.36.0 pin is not at /nix/store/4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0`.
//! The tarball lays out `bin/nix` under `store/*-nix-2.36.0`, not at
//! `./bin/nix`. Reject Determinate 3.24.2. `builtins.storePath` stays
//! absent. Named miss stays that 4pzvkzvv line.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

const NAMED_MISS: &str =
    "mail-host 2.36.0 pin is not at /nix/store/4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0";
const NVME_PIN_DIR: &str = "4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0";
const EXTRA_DISK_PIN_DIR: &str = "wz7l0s9y9j9dnj3dx3lvslh01abpg8m8-nix-2.36.0";
const DETERMINATE_DIR: &str = "8aks5953ia2xq173x9mbplnahbzlmxdn-determinate-nix-3.24.2";
const TARBALL_SOURCE_ROOT: &str = "nix-2.36.0-x86_64-linux";
const TARBALL_NAME: &str = "nix-2.36.0-x86_64-linux.tar.xz";
const EXTRA_DISK_VENDOR_NIX_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";

fn install_phase(body: &str) -> &str {
    let marker = "installPhase = ''";
    let start = body
        .find(marker)
        .expect("deploy-host-nix.nix must have installPhase");
    let after = &body[start + marker.len()..];
    let end = after
        .find("'';")
        .expect("deploy-host-nix.nix installPhase close");
    &after[..end]
}

fn is_exec_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    meta.is_file() && meta.permissions().mode() & 0o111 != 0
}

fn copies_from_unpacked_src_prefix(phase: &str) -> bool {
    phase.contains("$src/bin/nix") || phase.contains("$sourceRoot/bin/nix")
}

fn copies_from_tarball_nested_store(phase: &str) -> bool {
    phase.contains("$src/store/")
        || phase.contains("$sourceRoot/store/")
        || phase.contains("./store/")
        || phase.contains(&format!("{TARBALL_SOURCE_ROOT}/store/"))
}

fn first_index(hay: &str, needle: &str) -> Option<usize> {
    hay.find(needle)
}

#[test]
fn extra_disk_store_install_phase_copies_from_src() {
    let body = include_str!("../../../nix/packages/deploy-host-nix.nix");
    let pin = include_str!("../../../nix/packages/mail-host-nix-236-pin.nix");
    let phase = install_phase(body);

    assert_eq!(
        NAMED_MISS,
        "mail-host 2.36.0 pin is not at /nix/store/4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0"
    );
    assert!(
        !body.contains("builtins.storePath"),
        "deploy-host-nix.nix must not call builtins.storePath: {body}"
    );
    assert!(
        copies_from_unpacked_src_prefix(phase),
        "extra-disk --store installPhase must copy executable bin/nix from unpacked $src/bin/nix or $sourceRoot/bin/nix (pkgs.nix when that is src, or tarball source root {TARBALL_SOURCE_ROOT}), not fail only because NVMe {NVME_PIN_DIR} is absent after unpackPhase unpacked {TARBALL_NAME}: {phase}"
    );
    assert!(
        copies_from_tarball_nested_store(phase),
        "official {TARBALL_NAME} source root {TARBALL_SOURCE_ROOT} lays out bin/nix under store/*-nix-2.36.0, not ./bin/nix; installPhase must copy from that unpacked nested store: {phase}"
    );
    assert!(
        phase.contains(TARBALL_SOURCE_ROOT),
        "installPhase must name tarball source root {TARBALL_SOURCE_ROOT}: {phase}"
    );
    assert!(
        body.contains("src = nix236Src")
            || body.contains("src = nix236FromChannel")
            || body.contains("src = pkgs.nix")
            || body.contains("src = nix236Tarball"),
        "2.36.0 must stay derivation src: {body}"
    );
    assert!(
        pin.contains(&format!("storeDir = \"/nix/store/{NVME_PIN_DIR}\"")),
        "mail-host-nix-236-pin.nix must keep the NVMe pin as a string so horizon eval does not require that path: {pin}"
    );
    assert!(
        !pin.contains("path /nix/store/") && !pin.contains("path:/nix/store/"),
        "pin storeDir must stay a string, not a Nix path: {pin}"
    );

    let src_idx = first_index(phase, "$src/bin/nix")
        .into_iter()
        .chain(first_index(phase, "$sourceRoot/bin/nix"))
        .chain(first_index(phase, "./store/"))
        .chain(first_index(phase, "$src/store/"))
        .chain(first_index(phase, "$sourceRoot/store/"))
        .min()
        .expect("unpacked src candidate must appear in installPhase");
    let glob_idx = first_index(phase, "/nix/store/*-nix-2.36.0")
        .expect("installPhase glob /nix/store/*-nix-2.36.0 must stay after src");
    assert!(
        src_idx < glob_idx,
        "unpacked src must be copied before the sandbox glob, not only pin.storeDir 4pzvkzvv: {phase}"
    );
    let pin_dir_idx = first_index(phase, "pin.storeDir")
        .or_else(|| first_index(phase, NVME_PIN_DIR))
        .expect("pin.storeDir must stay as a later candidate or fail-closed named miss");
    assert!(
        src_idx < pin_dir_idx || phase.contains("${pin.storeDir}"),
        "unpacked src first, then pin.storeDir, then glob: {phase}"
    );

    assert!(
        phase.contains("mail-host 2.36.0 pin is not at"),
        "fail-closed named miss must stay if no unpacked src, pin.storeDir, or glob works: {phase}"
    );
    assert!(
        body.contains(NAMED_MISS)
            || body.contains("mail-host 2.36.0 pin is not at ${pin.storeDir}"),
        "named miss must stay {NAMED_MISS}: {body}"
    );
    assert!(
        phase.contains("bin/nix"),
        "installPhase must copy executable bin/nix: {phase}"
    );
    assert!(
        phase.contains("2.36.0"),
        "installPhase must still require nix 2.36.0: {phase}"
    );
    assert!(
        !phase.contains(DETERMINATE_DIR),
        "installPhase must not select Determinate 3.24.2: {phase}"
    );
    assert!(
        !body.contains(DETERMINATE_DIR),
        "deploy-host-nix.nix must not select Determinate 3.24.2"
    );
    assert!(
        !body.contains("determinate-nix"),
        "deploy-host-nix.nix must not select Determinate"
    );
    assert!(
        !body.contains("builtins.storePath"),
        "storePath must stay absent"
    );
    assert!(
        !phase.contains("--impure"),
        "--impure is not the fix: {phase}"
    );

    let extra_disk_vendor_present = Path::new(EXTRA_DISK_VENDOR_NIX_STORE).is_dir();
    let sandbox_extra = Path::new("/nix/store")
        .join(EXTRA_DISK_PIN_DIR)
        .join("bin")
        .join("nix");
    let sandbox_nvme = Path::new("/nix/store")
        .join(NVME_PIN_DIR)
        .join("bin")
        .join("nix");
    let dest_contract_bind =
        extra_disk_vendor_present && is_exec_file(&sandbox_extra) && !sandbox_nvme.exists();

    if dest_contract_bind {
        assert!(
            !sandbox_nvme.exists(),
            "dest-contract extra-disk sandbox must not see NVMe {NVME_PIN_DIR}"
        );
        assert!(
            is_exec_file(&sandbox_extra),
            "dest-contract extra-disk sandbox must have executable {EXTRA_DISK_PIN_DIR}/bin/nix"
        );
        eprintln!("QUOTE_PROGRAM={}", sandbox_extra.display());
        eprintln!("NAMED_MISS={NAMED_MISS}");
        eprintln!("TARBALL_SOURCE_ROOT={TARBALL_SOURCE_ROOT}");
        eprintln!("COPIES_FROM_SRC=unpacked $src/$sourceRoot then nested store/*-nix-2.36.0");
    } else if extra_disk_vendor_present {
        let vendor_extra = Path::new(EXTRA_DISK_VENDOR_NIX_STORE)
            .join("nix")
            .join("store")
            .join(EXTRA_DISK_PIN_DIR)
            .join("bin")
            .join("nix");
        let vendor_nvme = Path::new(EXTRA_DISK_VENDOR_NIX_STORE)
            .join("nix")
            .join("store")
            .join(NVME_PIN_DIR);
        assert!(
            is_exec_file(&vendor_extra),
            "extra-disk vendor store must have wz7l0s9y bin/nix: {}",
            vendor_extra.display()
        );
        assert!(
            !vendor_nvme.exists(),
            "extra-disk vendor store must not hold NVMe {NVME_PIN_DIR}; installPhase must copy from unpacked src instead of requiring that path"
        );
        eprintln!("QUOTE_PROGRAM={}", vendor_extra.display());
        eprintln!("NAMED_MISS={NAMED_MISS}");
        eprintln!("TARBALL_SOURCE_ROOT={TARBALL_SOURCE_ROOT}");
        eprintln!("COPIES_FROM_SRC=unpacked $src/$sourceRoot then nested store/*-nix-2.36.0");
    }
}
