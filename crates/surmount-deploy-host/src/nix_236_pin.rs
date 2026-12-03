//! Already-working mail-host Nix 2.36.0 tarball pin.
//!
//! Same store path as `nix/packages/mail-host-nix-236-pin.nix`. That
//! directory is the realized `nix-upstream-binary` linked to glibc
//! 2.44. It is not Determinate Nix. Vendor `determinate-nix-3.24.2`
//! is missing `libsentry.so`.

use std::path::{Path, PathBuf};

pub const STORE_DIR: &str = "/nix/store/4pzvkzvvx1v1kx1vjxscaza7nqkk8ls6-nix-2.36.0";

pub fn pinned_store_nix() -> PathBuf {
    Path::new(STORE_DIR).join("bin").join("nix")
}

pub fn is_determinate_nix_path(program: &Path) -> bool {
    program.components().any(|c| {
        c.as_os_str()
            .to_str()
            .is_some_and(|s| s.contains("determinate-nix"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_is_nix_236_not_determinate() {
        assert!(STORE_DIR.ends_with("-nix-2.36.0"), "{STORE_DIR}");
        assert!(!STORE_DIR.contains("determinate"), "{STORE_DIR}");
        assert_eq!(
            pinned_store_nix(),
            Path::new(STORE_DIR).join("bin").join("nix")
        );
        assert!(is_determinate_nix_path(Path::new(
            "/mnt/hdd/projects/server/vendor/nix-store/nix/store/8aks5953ia2xq173x9mbplnahbzlmxdn-determinate-nix-3.24.2/bin/nix"
        )));
        assert!(!is_determinate_nix_path(&pinned_store_nix()));
    }
}
