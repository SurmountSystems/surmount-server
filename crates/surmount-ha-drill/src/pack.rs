//! Copy Nix store files into a disposable HA drill initrd-root.
//!
//! Never chmod the live `/nix/store`. chmod u+w the dest copy under
//! initrd-root before overwrite so a second pack can replace
//! `libgcc_s.so.1` (Nix mode 444).

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct PackError {
    pub message: String,
}

impl PackError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PackError {}

impl From<io::Error> for PackError {
    fn from(e: io::Error) -> Self {
        PackError::new(e.to_string())
    }
}

/// Live store paths start at `/nix/store`. Dest initrd-root copies do not.
pub fn is_live_nix_store(path: &Path) -> bool {
    path.starts_with(Path::new("/nix/store"))
}

fn chmod_u_plus_w(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    let mut perms = meta.permissions();
    perms.set_mode(perms.mode() | 0o200);
    fs::set_permissions(path, perms)
}

/// Make dest writable then unlink a file so overwrite can replace mode 444.
/// Never chmod `src`. Never chmod live `/nix/store`.
pub fn prepare_writable_dest(dest: &Path) -> Result<(), PackError> {
    if is_live_nix_store(dest) {
        return Err(PackError::new(format!(
            "refusing to chmod live nix store {}",
            dest.display()
        )));
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
        if parent.exists() && !is_live_nix_store(parent) {
            let _ = chmod_u_plus_w(parent);
        }
    }
    if let Ok(meta) = dest.symlink_metadata() {
        if meta.is_dir() {
            return Err(PackError::new(format!(
                "refusing to replace dest dir {}",
                dest.display()
            )));
        }
        let _ = chmod_u_plus_w(dest);
        fs::remove_file(dest)?;
    }
    Ok(())
}

/// Copy `src` into `root` preserving the store path suffix.
/// chmod u+w dest after copy. Never chmod live `/nix/store`.
pub fn copy_store_path_into_initrd(root: &Path, src: &Path) -> Result<PathBuf, PackError> {
    if !src.exists() {
        return Err(PackError::new(format!("missing {}", src.display())));
    }
    let rel = src.strip_prefix("/").unwrap_or(src);
    let dest = root.join(rel);
    if is_live_nix_store(&dest) {
        return Err(PackError::new(format!(
            "dest resolved to live nix store {}",
            dest.display()
        )));
    }
    prepare_writable_dest(&dest)?;
    fs::copy(src, &dest)?;
    let _ = chmod_u_plus_w(&dest);
    if src
        .symlink_metadata()
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        if let Ok(target) = fs::canonicalize(src) {
            if target != src {
                copy_store_path_into_initrd(root, &target)?;
            }
        }
    }
    Ok(dest)
}

/// chmod -R u+w on dest `initrd-root/nix` only. Never live `/nix/store`.
pub fn chmod_dest_nix_copy(root: &Path) -> Result<(), PackError> {
    let dest_nix = root.join("nix");
    if !dest_nix.is_dir() {
        return Ok(());
    }
    if is_live_nix_store(&dest_nix) {
        return Err(PackError::new(
            "refusing to chmod live nix store from dest nix copy".into(),
        ));
    }
    chmod_tree_u_plus_w(&dest_nix)
}

fn chmod_tree_u_plus_w(path: &Path) -> Result<(), PackError> {
    if is_live_nix_store(path) {
        return Err(PackError::new(format!(
            "refusing to chmod live nix store {}",
            path.display()
        )));
    }
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    let _ = chmod_u_plus_w(path);
    if meta.is_dir() {
        for entry in fs::read_dir(path)? {
            chmod_tree_u_plus_w(&entry?.path())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_root() -> PathBuf {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p = std::env::temp_dir().join(format!("ha-drill-pack-{n}"));
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn mode_of(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn second_copy_replaces_mode_444_dest() {
        let root = tmp_root();
        let src_dir = root.join("src");
        fs::create_dir_all(&src_dir).unwrap();
        let src = src_dir.join("libgcc_s.so.1");
        fs::write(&src, b"one").unwrap();
        let dest_dir = root.join("initrd-root/nix/store/fake-libgcc/lib");
        fs::create_dir_all(&dest_dir).unwrap();
        let dest = dest_dir.join("libgcc_s.so.1");
        fs::copy(&src, &dest).unwrap();
        let mut perms = fs::metadata(&dest).unwrap().permissions();
        perms.set_mode(0o444);
        fs::set_permissions(&dest, perms).unwrap();
        assert_eq!(mode_of(&dest), 0o444);
        fs::write(&src, b"two").unwrap();
        prepare_writable_dest(&dest).unwrap();
        fs::copy(&src, &dest).unwrap();
        let _ = chmod_u_plus_w(&dest);
        assert_eq!(fs::read(&dest).unwrap(), b"two");
        assert_ne!(mode_of(&dest) & 0o200, 0);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn prepare_writable_dest_does_not_chmod_src() {
        let root = tmp_root();
        let src = root.join("src.so");
        fs::write(&src, b"lib").unwrap();
        let mut perms = fs::metadata(&src).unwrap().permissions();
        perms.set_mode(0o444);
        fs::set_permissions(&src, perms).unwrap();
        let dest = root.join("initrd-root/lib/src.so");
        prepare_writable_dest(&dest).unwrap();
        fs::copy(&src, &dest).unwrap();
        assert_eq!(mode_of(&src), 0o444);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn refuses_live_nix_store_dest() {
        let err =
            prepare_writable_dest(Path::new("/nix/store/not-a-real-path")).expect_err("live store");
        assert!(err.message.contains("live nix store"), "{}", err.message);
    }
}
