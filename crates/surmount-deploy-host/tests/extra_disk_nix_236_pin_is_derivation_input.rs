//! Extra-disk `--store` eval of `deploy-host-nix.nix` must declare
//! Nix 2.36.0 as a derivation input (`src` / `buildInputs`) so
//! installPhase can copy `bin/nix` inside the builder sandbox. A string
//! `storeDir` plus installPhase glob of undeclared
//! `/nix/store/*-nix-2.36.0` is not enough.
//!
//! Flake pure eval forbids converting a store-dir string with that
//! builtin (named miss: not allowed in pure evaluation mode). The
//! declared input is `pkgs.nix` when version is 2.36.0 and not
//! Determinate, else the upstream 2.36.0 tarball `fetchurl`.
//!
//! Horizon eval must still not require NVMe `4pzvkzvv` as a Nix path
//! (keep the string pin in `mail-host-nix-236-pin.nix`). Reject
//! Determinate 3.24.2. Named miss stays
//! `mail-host 2.36.0 pin is not at /nix/store/4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0`.
//!
//! Unique remaining that proved the glob-only land insufficient:
//! `/nix/store/1l6zncnvkzlq9kh3989gvwaqlb49b8rk-nix-2.36.0.drv`.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

const NAMED_MISS: &str =
    "mail-host 2.36.0 pin is not at /nix/store/4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0";
const NVME_PIN_DIR: &str = "4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0";
const EXTRA_DISK_PIN_DIR: &str = "wz7l0s9y9j9dnj3dx3lvslh01abpg8m8-nix-2.36.0";
const DETERMINATE_DIR: &str = "8aks5953ia2xq173x9mbplnahbzlmxdn-determinate-nix-3.24.2";
const EXTRA_DISK_VENDOR_NIX_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const EXTRA_DISK_PHYSICAL_WZ7: &str = "/mnt/hdd/projects/server/vendor/nix-store/nix/store/wz7l0s9y9j9dnj3dx3lvslh01abpg8m8-nix-2.36.0";

fn is_exec_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    meta.is_file() && meta.permissions().mode() & 0o111 != 0
}

fn flake_pure_declared_nix_236_input(body: &str) -> bool {
    let has_src = body.contains("src =");
    let channel = body.contains("pkgs.nix") && body.contains("\"2.36.0\"");
    let tarball = body.contains("fetchurl") && body.contains("nix-2.36.0-x86_64-linux.tar.xz");
    has_src && channel && tarball && !body.contains("builtins.storePath")
}

fn install_phase_only_undeclared_glob(body: &str) -> bool {
    let has_glob = body.contains("*-nix-2.36.0");
    has_glob && !flake_pure_declared_nix_236_input(body)
}

#[test]
fn extra_disk_store_nix_236_pin_is_declared_derivation_input_not_only_string_scan() {
    let body = include_str!("../../../nix/packages/deploy-host-nix.nix");
    let pin = include_str!("../../../nix/packages/mail-host-nix-236-pin.nix");

    assert_eq!(
        NAMED_MISS,
        "mail-host 2.36.0 pin is not at /nix/store/4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0"
    );
    assert!(
        body.contains(NAMED_MISS)
            || body.contains("mail-host 2.36.0 pin is not at ${pin.storeDir}"),
        "fail-closed named miss must stay: {body}"
    );
    assert!(
        pin.contains(&format!("storeDir = \"/nix/store/{NVME_PIN_DIR}\"")),
        "mail-host-nix-236-pin.nix must keep the NVMe pin as a string so horizon eval does not require that path: {pin}"
    );
    assert!(
        !pin.contains("path /nix/store/")
            && !pin.contains("path:/nix/store/")
            && !pin.contains("builtins.storePath")
            && !pin.contains("/. +")
            && !pin.contains("builtins.pathExists"),
        "pin storeDir must stay a string, not a Nix path: {pin}"
    );

    assert!(
        !install_phase_only_undeclared_glob(body),
        "a string storeDir plus installPhase glob of undeclared /nix/store/*-nix-2.36.0 is not enough; 2.36.0 must be a declared src (pkgs.nix when version is 2.36.0, else fetchurl tarball): {body}"
    );
    assert!(
        flake_pure_declared_nix_236_input(body),
        "found 2.36.0 must be a flake-pure declared src (pkgs.nix when version is 2.36.0 and not Determinate, else fetchurl nix-2.36.0-x86_64-linux.tar.xz), not that forbidden builtin: {body}"
    );
    assert!(
        body.contains("src ="),
        "converted 2.36.0 must be derivation src so it is a declared input, not only an interpolated string: {body}"
    );
    assert!(
        body.contains(NVME_PIN_DIR) || pin.contains(NVME_PIN_DIR),
        "NVMe 4pzvkzvv stays a string candidate, not dropped: pin={pin} body={body}"
    );
    assert!(
        !body.contains(DETERMINATE_DIR),
        "deploy-host-nix.nix must not select Determinate 3.24.2 hash as an input: {body}"
    );
    assert!(
        !pin.contains(&format!("storeDir = \"/nix/store/{DETERMINATE_DIR}\""))
            && !pin.contains(&format!("nix = \"/nix/store/{DETERMINATE_DIR}")),
        "pin storeDir must not be Determinate 3.24.2: {pin}"
    );
    assert!(
        body.contains("mail-host-nix-236-pin.nix"),
        "deploy-host-nix.nix must still call the 2.36.0 pin file"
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
        assert!(
            is_exec_file(&Path::new(EXTRA_DISK_PHYSICAL_WZ7).join("bin").join("nix"))
                || is_exec_file(&sandbox_extra),
            "extra-disk wz7l0s9y bin/nix must exist in dest-contract bind"
        );
        eprintln!("QUOTE_PROGRAM={}", sandbox_extra.display());
        eprintln!("NAMED_MISS={NAMED_MISS}");
        eprintln!("DECLARED_INPUT=flake-pure pkgs.nix or nix-2.36.0-x86_64-linux.tar.xz");
    } else if extra_disk_vendor_present {
        let vendor_extra = Path::new(EXTRA_DISK_PHYSICAL_WZ7).join("bin").join("nix");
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
            "extra-disk vendor store must not hold NVMe {NVME_PIN_DIR}"
        );
        eprintln!("QUOTE_PROGRAM={}", vendor_extra.display());
        eprintln!("NAMED_MISS={NAMED_MISS}");
        eprintln!("DECLARED_INPUT=flake-pure pkgs.nix or nix-2.36.0-x86_64-linux.tar.xz");
    }
}
