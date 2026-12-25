//! Already-working mail-host Nix 2.36.0 tarball pin.
//!
//! Same store path as `nix/packages/mail-host-nix-pin.nix`. That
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
    fn pin_is_upstream_nix_not_determinate() {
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

    #[test]
    fn resolve_tool_nix_is_236_not_vendor_determinate() {
        let got = crate::tool_path::resolve_tool("nix");
        assert!(
            !is_determinate_nix_path(&got),
            "resolve_tool(nix) = {}",
            got.display()
        );
        let pin = pinned_store_nix();
        if pin.is_file() {
            if std::env::var_os("SURMOUNT_NIX").is_none() {
                assert_eq!(got, pin, "{}", got.display());
                let inner = crate::pinned_nix::pinned_nix_executable();
                assert_eq!(inner.as_ref(), Some(&pin), "{inner:?}");
            }
            let out = std::process::Command::new(&got)
                .arg("--version")
                .output()
                .expect("nix --version");
            let stdout = String::from_utf8_lossy(&out.stdout);
            assert!(
                out.status.success(),
                "nix --version failed: {stdout} {}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert!(stdout.contains("2.36.0"), "{stdout}");
            assert!(!stdout.contains("Determinate"), "{stdout}");
        }
    }
}
