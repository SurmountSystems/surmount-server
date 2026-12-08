//! Extra-disk `--store` installPhase of `deploy-host-nix.nix` must
//! accept extra-disk sandbox `/nix/store/*-nix-2.36.0` with executable
//! `bin/nix` (wz7l0s9y extra-disk pin). It must not fail only because
//! NVMe-absolute `4pzvkzvv` is absent. Reject Determinate 3.24.2.
//!
//! Named miss from extra-disk `--store` dry-run of drv
//! `4ln52cvcjwmaq4zlr3yp8fc87ssyzhva-nix-2.36.0.drv`:
//! `mail-host 2.36.0 pin is not at /nix/store/4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0`

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

const NAMED_MISS: &str =
    "mail-host 2.36.0 pin is not at /nix/store/4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0";
const NVME_PIN_DIR: &str = "4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0";
const EXTRA_DISK_PIN_DIR: &str = "wz7l0s9y9j9dnj3dx3lvslh01abpg8m8-nix-2.36.0";
const DETERMINATE_DIR: &str = "8aks5953ia2xq173x9mbplnahbzlmxdn-determinate-nix-3.24.2";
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

fn is_nix_236_dir(dir_name: &str) -> bool {
    let Some(dash) = dir_name.find('-') else {
        return false;
    };
    &dir_name[dash + 1..] == "nix-2.36.0"
}

fn is_exec_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    meta.is_file() && meta.permissions().mode() & 0o111 != 0
}

#[test]
fn extra_disk_store_install_phase_accepts_sandbox_nix_236_not_only_nvme_4pzvkzvv() {
    let body = include_str!("../../../nix/packages/deploy-host-nix.nix");
    let pin = include_str!("../../../nix/packages/mail-host-nix-236-pin.nix");
    let phase = install_phase(body);

    assert!(
        pin.contains(&format!("storeDir = \"/nix/store/{NVME_PIN_DIR}\"")),
        "mail-host-nix-236-pin.nix must keep the NVMe pin as a string so horizon eval does not require that path: {pin}"
    );
    assert!(
        !pin.contains("path /nix/store/") && !pin.contains("path:/nix/store/"),
        "pin storeDir must stay a string, not a Nix path: {pin}"
    );

    assert!(
        phase.contains("*-nix-2.36.0"),
        "extra-disk --store installPhase must scan sandbox /nix/store/*-nix-2.36.0 the way pinned_nix::nix_236_in_store does, not fail only because NVMe {NVME_PIN_DIR} is absent: {phase}"
    );
    assert!(
        phase.contains("/nix/store/*-nix-2.36.0") || phase.contains("*-nix-2.36.0"),
        "installPhase glob must be extra-disk sandbox /nix/store/*-nix-2.36.0: {phase}"
    );
    assert!(
        phase.contains("bin/nix"),
        "installPhase scan must require executable bin/nix: {phase}"
    );
    assert!(
        phase.contains("2.36.0"),
        "installPhase must still require nix --version 2.36.0: {phase}"
    );
    assert!(
        phase.contains("mail-host 2.36.0 pin is not at"),
        "installPhase must still fail-closed with the named miss prefix: {phase}"
    );
    assert!(
        body.contains("mail-host-nix-236-pin.nix"),
        "deploy-host-nix.nix must still call the 2.36.0 pin file"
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
        !is_nix_236_dir(DETERMINATE_DIR),
        "Determinate 3.24.2 dir name is not the 2.36.0 pin"
    );
    assert!(
        is_nix_236_dir(EXTRA_DISK_PIN_DIR),
        "wz7l0s9y extra-disk pin dir name is nix-2.36.0"
    );
    assert!(
        is_nix_236_dir(NVME_PIN_DIR),
        "4pzvkzvv NVMe pin dir name is nix-2.36.0"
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
        let determinate = Path::new("/nix/store")
            .join(DETERMINATE_DIR)
            .join("bin")
            .join("nix");
        assert!(
            !is_nix_236_dir(DETERMINATE_DIR),
            "do not treat Determinate 3.24.2 as the 2.36.0 pin"
        );
        let _ = determinate;

        let mut found: Option<std::path::PathBuf> = None;
        if let Ok(rd) = fs::read_dir("/nix/store") {
            for ent in rd.flatten() {
                let name = ent.file_name();
                let name = name.to_string_lossy();
                if !is_nix_236_dir(&name) {
                    continue;
                }
                let nix = ent.path().join("bin").join("nix");
                if !is_exec_file(&nix) {
                    continue;
                }
                found = Some(nix);
                break;
            }
        }
        let found = found.expect(
            "dest-contract extra-disk sandbox /nix/store must contain *-nix-2.36.0 with bin/nix",
        );
        let text = found.to_string_lossy();
        assert!(
            text.contains("nix-2.36.0"),
            "scanned extra-disk pin must be nix-2.36.0: {text}"
        );
        assert!(
            !text.contains("determinate-nix"),
            "scanned extra-disk pin must not be Determinate: {text}"
        );
        eprintln!("QUOTE_PROGRAM={}", sandbox_extra.display());
        eprintln!("NAMED_MISS={NAMED_MISS}");
        assert!(
            is_exec_file(&sandbox_extra),
            "QUOTE_PROGRAM extra-disk wz7l0s9y must be executable"
        );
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
            "extra-disk vendor store must not hold NVMe {NVME_PIN_DIR}; installPhase must scan *-nix-2.36.0 instead of requiring that path"
        );
        eprintln!("QUOTE_PROGRAM={}", vendor_extra.display());
        eprintln!("NAMED_MISS={NAMED_MISS}");
    }
}
