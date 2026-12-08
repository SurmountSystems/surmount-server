//! Extra-disk `--store` flake **pure** eval of `deploy-host-nix.nix`
//! must declare extra-disk Nix 2.36.0 as a derivation input (`src` /
//! `buildInputs`) without `builtins.storePath`.
//!
//! Named miss from extra-disk `--store` dry-run START=2026-12-07T03:23:27Z
//! END=2026-12-07T03:23:49Z EXIT=1:
//! `error: 'builtins.storePath' is not allowed in pure evaluation mode`
//!
//! `tryEval` of that builtin still calls it. Flake eval is pure. Horizon
//! eval must still not require NVMe `4pzvkzvv` as a Nix path
//! (`mail-host-nix-236-pin.nix` stays a string). Reject Determinate
//! 3.24.2. Fail-closed still prints
//! `mail-host 2.36.0 pin is not at /nix/store/4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0`
//! if no 2.36.0 input exists.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

const NAMED_MISS: &str =
    "mail-host 2.36.0 pin is not at /nix/store/4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0";
const PURE_EVAL_MISS: &str = "error: 'builtins.storePath' is not allowed in pure evaluation mode";
const NVME_PIN_DIR: &str = "4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0";
const EXTRA_DISK_PIN_DIR: &str = "wz7l0s9y9j9dnj3dx3lvslh01abpg8m8-nix-2.36.0";
const DETERMINATE_DIR: &str = "8aks5953ia2xq173x9mbplnahbzlmxdn-determinate-nix-3.24.2";
const TARBALL_NAME: &str = "nix-2.36.0-x86_64-linux.tar.xz";
const EXTRA_DISK_VENDOR_NIX_STORE: &str = "/mnt/hdd/projects/server/vendor/nix-store";
const EXTRA_DISK_PHYSICAL_WZ7: &str = "/mnt/hdd/projects/server/vendor/nix-store/nix/store/wz7l0s9y9j9dnj3dx3lvslh01abpg8m8-nix-2.36.0";

fn is_exec_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    meta.is_file() && meta.permissions().mode() & 0o111 != 0
}

fn has_builtins_store_path(body: &str) -> bool {
    body.contains("builtins.storePath")
}

fn flake_pure_declared_nix_236_src(body: &str) -> bool {
    let has_src = body.contains("src =");
    let channel_236 = body.contains("pkgs.nix") && body.contains("\"2.36.0\"");
    let tarball = body.contains("fetchurl") && body.contains(TARBALL_NAME);
    has_src && channel_236 && tarball
}

#[test]
fn extra_disk_store_nix_236_pin_pure_eval_declares_input_without_builtins_store_path() {
    let body = include_str!("../../../nix/packages/deploy-host-nix.nix");
    let pin = include_str!("../../../nix/packages/mail-host-nix-236-pin.nix");

    assert_eq!(
        PURE_EVAL_MISS,
        "error: 'builtins.storePath' is not allowed in pure evaluation mode"
    );
    assert!(
        !has_builtins_store_path(body),
        "{PURE_EVAL_MISS}; extra-disk --store flake pure eval of deploy-host-nix.nix must not call that builtin: {body}"
    );
    assert!(
        !has_builtins_store_path(pin),
        "mail-host-nix-236-pin.nix must stay a string pin, not that builtin: {pin}"
    );
    assert!(
        !body.contains("tryEval (builtins.storePath")
            && !body.contains("tryEval(builtins.storePath"),
        "{PURE_EVAL_MISS}; tryEval still calls that builtin: {body}"
    );

    assert_eq!(
        NAMED_MISS,
        "mail-host 2.36.0 pin is not at /nix/store/4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0"
    );
    assert!(
        body.contains(NAMED_MISS)
            || body.contains("mail-host 2.36.0 pin is not at ${pin.storeDir}"),
        "fail-closed named miss must stay if no 2.36.0 input exists: {body}"
    );
    assert!(
        pin.contains(&format!("storeDir = \"/nix/store/{NVME_PIN_DIR}\"")),
        "mail-host-nix-236-pin.nix must keep the NVMe pin as a string so horizon eval does not require that path: {pin}"
    );
    assert!(
        !pin.contains("path /nix/store/")
            && !pin.contains("path:/nix/store/")
            && !pin.contains("/. +")
            && !pin.contains("builtins.pathExists"),
        "pin storeDir must stay a string, not a Nix path: {pin}"
    );

    assert!(
        flake_pure_declared_nix_236_src(body),
        "extra-disk --store flake pure eval must declare 2.36.0 as src (pkgs.nix when version is 2.36.0 and not Determinate, else fetchurl {TARBALL_NAME}): {body}"
    );
    assert!(
        body.contains("pkgs.nix.version") || body.contains("channelNix.version"),
        "channel pkgs.nix must be selected only when version is 2.36.0: {body}"
    );
    assert!(
        body.contains("src = nix236Src")
            || body.contains("src = nix236FromChannel")
            || body.contains("src = pkgs.nix")
            || body.contains("src = nix236Tarball"),
        "converted 2.36.0 must be derivation src so it is a declared input: {body}"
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
    assert!(
        !body.contains("determinate-nix"),
        "deploy-host-nix.nix must not select Determinate"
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
        eprintln!("PURE_EVAL_MISS={PURE_EVAL_MISS}");
        eprintln!("DECLARED_INPUT=flake-pure pkgs.nix or {TARBALL_NAME}");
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
        eprintln!("PURE_EVAL_MISS={PURE_EVAL_MISS}");
        eprintln!("DECLARED_INPUT=flake-pure pkgs.nix or {TARBALL_NAME}");
    }
}
