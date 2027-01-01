//! Ensure a per-machine Nix binary-cache signing key pair.
//!
//! `nix-store --generate-binary-cache-key` is daemon-independent. An existing
//! secret file is never rewritten. There is no `--force`.

use std::fs::{self, OpenOptions, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

pub const USAGE: &str = "\
Usage:
  surmount-nix-store-key ensure --name NAME --secret PATH --public PATH
  surmount-nix-store-key --help

Ensure a Nix binary-cache signing key pair exists at SECRET and PUBLIC.
If SECRET is absent, run nix-store --generate-binary-cache-key (no nix-daemon).
If SECRET exists as a regular file, never rewrite its bytes.
If PUBLIC is missing, derive it with nix key convert-secret-to-public.
SECRET is mode 0400. PUBLIC is mode 0444.
Refuse a destination under /nix/store, a symlink SECRET, and any overwrite flag.
";

pub const SECRET_FILE_MODE: u32 = 0o400;
pub const PUBLIC_FILE_MODE: u32 = 0o444;
const LIB_DIR_MODE: u32 = 0o755;
const SECRETS_DIR_MODE: u32 = 0o700;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Help,
    Ensure {
        name: String,
        secret: PathBuf,
        public: PathBuf,
    },
}

#[derive(Debug)]
pub struct EnsureError {
    pub message: String,
    pub exit_code: i32,
}

impl EnsureError {
    fn usage(message: String) -> Self {
        Self {
            message,
            exit_code: 2,
        }
    }

    fn fail(message: String) -> Self {
        Self {
            message,
            exit_code: 1,
        }
    }
}

impl std::fmt::Display for EnsureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for EnsureError {}

pub fn parse_args<I, S>(args: I) -> Result<Mode, EnsureError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut iter = args.into_iter();
    let _argv0 = iter.next();
    let rest: Vec<String> = iter.map(|s| s.as_ref().to_string()).collect();
    if rest.is_empty() {
        return Err(EnsureError::usage(
            "ensure --name NAME --secret PATH --public PATH is required".into(),
        ));
    }

    let mut i = 0usize;
    if matches!(rest[0].as_str(), "-h" | "--help" | "help") {
        return Ok(Mode::Help);
    }
    let command = rest[0].as_str();
    if command != "ensure" {
        return Err(EnsureError::usage(format!("unknown command: {command}")));
    }
    i += 1;

    let mut name: Option<String> = None;
    let mut secret: Option<PathBuf> = None;
    let mut public: Option<PathBuf> = None;
    while i < rest.len() {
        match rest[i].as_str() {
            "-h" | "--help" => return Ok(Mode::Help),
            "--force" | "--overwrite" | "-f" => {
                return Err(EnsureError::usage(
                    "overwrite flags are refused; there is no --force".into(),
                ));
            }
            "--name" => {
                i += 1;
                let value = rest
                    .get(i)
                    .ok_or_else(|| EnsureError::usage("--name needs a value".into()))?;
                if name.is_some() {
                    return Err(EnsureError::usage("--name given twice".into()));
                }
                validate_name(value)?;
                name = Some(value.clone());
            }
            "--secret" => {
                i += 1;
                let value = rest
                    .get(i)
                    .ok_or_else(|| EnsureError::usage("--secret needs a value".into()))?;
                if secret.is_some() {
                    return Err(EnsureError::usage("--secret given twice".into()));
                }
                secret = Some(PathBuf::from(value));
            }
            "--public" => {
                i += 1;
                let value = rest
                    .get(i)
                    .ok_or_else(|| EnsureError::usage("--public needs a value".into()))?;
                if public.is_some() {
                    return Err(EnsureError::usage("--public given twice".into()));
                }
                public = Some(PathBuf::from(value));
            }
            other if other.starts_with('-') => {
                return Err(EnsureError::usage(format!("unknown argument: {other}")));
            }
            other => {
                return Err(EnsureError::usage(format!(
                    "unexpected positional argument: {other}"
                )));
            }
        }
        i += 1;
    }

    let name = name.ok_or_else(|| EnsureError::usage("--name is required".into()))?;
    let secret = secret.ok_or_else(|| EnsureError::usage("--secret is required".into()))?;
    let public = public.ok_or_else(|| EnsureError::usage("--public is required".into()))?;
    Ok(Mode::Ensure {
        name,
        secret,
        public,
    })
}

pub fn dispatch(mode: Mode) -> i32 {
    match mode {
        Mode::Help => {
            print!("{USAGE}");
            0
        }
        Mode::Ensure {
            name,
            secret,
            public,
        } => match ensure(&name, &secret, &public) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("surmount-nix-store-key: {e}");
                e.exit_code
            }
        },
    }
}

pub fn ensure(name: &str, secret: &Path, public: &Path) -> Result<(), EnsureError> {
    validate_name(name)?;
    let secret = normalize_path(secret);
    let public = normalize_path(public);
    refuse_store_dest("secret", &secret)?;
    refuse_store_dest("public", &public)?;
    refuse_relative("secret", &secret)?;
    refuse_relative("public", &public)?;

    let secret_kind = dest_kind(&secret)?;
    let public_kind = dest_kind(&public)?;
    if secret_kind == DestKind::Symlink {
        return Err(EnsureError::fail(format!(
            "{}: secret path is a symlink",
            secret.display()
        )));
    }
    if public_kind == DestKind::Symlink {
        return Err(EnsureError::fail(format!(
            "{}: public path is a symlink",
            public.display()
        )));
    }
    if secret_kind == DestKind::Other {
        return Err(EnsureError::fail(format!(
            "{}: secret exists and is not a regular file",
            secret.display()
        )));
    }
    if public_kind == DestKind::Other {
        return Err(EnsureError::fail(format!(
            "{}: public exists and is not a regular file",
            public.display()
        )));
    }

    ensure_parent_dirs(&secret)?;
    ensure_parent_dirs(&public)?;

    if secret_kind == DestKind::Missing {
        generate_pair(name, &secret, &public)?;
        require_regular_file(&secret, "secret")?;
        require_regular_file(&public, "public")?;
        chmod_if_needed(&secret, SECRET_FILE_MODE)?;
        chmod_if_needed(&public, PUBLIC_FILE_MODE)?;
        return Ok(());
    }

    // Secret exists as a regular file: never rewrite its bytes.
    if public_kind == DestKind::Missing {
        convert_secret_to_public(&secret, &public)?;
        require_regular_file(&public, "public")?;
    }
    chmod_if_needed(&secret, SECRET_FILE_MODE)?;
    chmod_if_needed(&public, PUBLIC_FILE_MODE)?;
    Ok(())
}

fn validate_name(name: &str) -> Result<(), EnsureError> {
    if name.is_empty() {
        return Err(EnsureError::usage("--name must not be empty".into()));
    }
    if name.starts_with('-') {
        return Err(EnsureError::usage("--name must not start with '-'".into()));
    }
    if name.contains('/') || name.contains('\0') || name.contains(':') {
        return Err(EnsureError::usage(
            "--name must be a single Nix key name, not a path".into(),
        ));
    }
    Ok(())
}

fn refuse_relative(label: &str, path: &Path) -> Result<(), EnsureError> {
    if !path.is_absolute() {
        return Err(EnsureError::fail(format!(
            "{}: {label} path must be absolute",
            path.display()
        )));
    }
    Ok(())
}

fn refuse_store_dest(label: &str, path: &Path) -> Result<(), EnsureError> {
    if is_nix_store_dest(path) {
        return Err(EnsureError::fail(format!(
            "{}: {label} destination must not be under /nix/store",
            path.display()
        )));
    }
    Ok(())
}

fn is_nix_store_dest(path: &Path) -> bool {
    let text = path.to_string_lossy();
    text == "/nix/store" || text.starts_with("/nix/store/")
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::RootDir => out.push("/"),
            Component::CurDir => {}
            Component::Prefix(p) => out.push(p.as_os_str()),
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(s) => out.push(s),
        }
    }
    if out.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DestKind {
    Missing,
    File,
    Symlink,
    Other,
}

fn dest_kind(path: &Path) -> Result<DestKind, EnsureError> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Ok(DestKind::Symlink),
        Ok(meta) if meta.file_type().is_file() => Ok(DestKind::File),
        Ok(_) => Ok(DestKind::Other),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(DestKind::Missing),
        Err(e) => Err(EnsureError::fail(format!("{}: {e}", path.display()))),
    }
}

fn require_regular_file(path: &Path, label: &str) -> Result<(), EnsureError> {
    match dest_kind(path)? {
        DestKind::File => Ok(()),
        DestKind::Missing => Err(EnsureError::fail(format!(
            "{}: {label} was not created",
            path.display()
        ))),
        DestKind::Symlink => Err(EnsureError::fail(format!(
            "{}: {label} path is a symlink",
            path.display()
        ))),
        DestKind::Other => Err(EnsureError::fail(format!(
            "{}: {label} is not a regular file",
            path.display()
        ))),
    }
}

fn mkdir_mode(dir: &Path) -> u32 {
    let name = dir.file_name().and_then(|s| s.to_str()).unwrap_or("");
    let parent_name = dir
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("");
    // /var/lib/surmount/secrets is 0700; /var/lib/surmount and other parents are 0755.
    if name == "secrets" && parent_name == "surmount" {
        SECRETS_DIR_MODE
    } else {
        LIB_DIR_MODE
    }
}

fn ensure_parent_dirs(path: &Path) -> Result<(), EnsureError> {
    let Some(parent) = path.parent() else {
        return Err(EnsureError::fail(format!(
            "{}: destination has no parent directory",
            path.display()
        )));
    };
    if parent.as_os_str().is_empty() || parent == Path::new("/") {
        return Ok(());
    }
    let mut missing = Vec::new();
    for anc in parent.ancestors() {
        if anc.as_os_str().is_empty() || anc == Path::new("/") {
            break;
        }
        match fs::symlink_metadata(anc) {
            Ok(meta) => {
                if !meta.file_type().is_dir() {
                    return Err(EnsureError::fail(format!(
                        "{}: parent is not a directory",
                        anc.display()
                    )));
                }
                break;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                missing.push(anc.to_path_buf());
            }
            Err(e) => {
                return Err(EnsureError::fail(format!("{}: {e}", anc.display())));
            }
        }
    }
    missing.reverse();
    for dir in missing {
        fs::create_dir(&dir)
            .map_err(|e| EnsureError::fail(format!("{}: mkdir: {e}", dir.display())))?;
        fs::set_permissions(&dir, Permissions::from_mode(mkdir_mode(&dir)))
            .map_err(|e| EnsureError::fail(format!("{}: chmod: {e}", dir.display())))?;
    }
    Ok(())
}

fn chmod_if_needed(path: &Path, want: u32) -> Result<(), EnsureError> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| EnsureError::fail(format!("{}: {e}", path.display())))?;
    if meta.file_type().is_symlink() {
        return Err(EnsureError::fail(format!(
            "{}: path is a symlink",
            path.display()
        )));
    }
    let have = meta.mode() & 0o7777;
    if have != want {
        fs::set_permissions(path, Permissions::from_mode(want))
            .map_err(|e| EnsureError::fail(format!("{}: chmod {want:04o}: {e}", path.display())))?;
    }
    Ok(())
}

fn generate_pair(name: &str, secret: &Path, public: &Path) -> Result<(), EnsureError> {
    let output = Command::new("nix-store")
        .arg("--generate-binary-cache-key")
        .arg(name)
        .arg(secret)
        .arg(public)
        .output()
        .map_err(|e| EnsureError::fail(format!("nix-store --generate-binary-cache-key: {e}")))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let err = err.trim();
        if err.is_empty() {
            return Err(EnsureError::fail(
                "nix-store --generate-binary-cache-key failed".into(),
            ));
        }
        return Err(EnsureError::fail(format!(
            "nix-store --generate-binary-cache-key failed: {err}"
        )));
    }
    Ok(())
}

fn convert_secret_to_public(secret: &Path, public: &Path) -> Result<(), EnsureError> {
    let secret_bytes = fs::read(secret)
        .map_err(|e| EnsureError::fail(format!("{}: read secret: {e}", secret.display())))?;
    let mut child = Command::new("nix")
        .args(["key", "convert-secret-to-public"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| EnsureError::fail(format!("nix key convert-secret-to-public: {e}")))?;
    {
        let mut stdin = child.stdin.take().ok_or_else(|| {
            EnsureError::fail("nix key convert-secret-to-public: stdin pipe missing".into())
        })?;
        stdin.write_all(&secret_bytes).map_err(|e| {
            EnsureError::fail(format!(
                "nix key convert-secret-to-public: write stdin: {e}"
            ))
        })?;
    }
    let output = child
        .wait_with_output()
        .map_err(|e| EnsureError::fail(format!("nix key convert-secret-to-public: {e}")))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let err = err.trim();
        if err.is_empty() {
            return Err(EnsureError::fail(
                "nix key convert-secret-to-public failed".into(),
            ));
        }
        return Err(EnsureError::fail(format!(
            "nix key convert-secret-to-public failed: {err}"
        )));
    }
    if output.stdout.is_empty() {
        return Err(EnsureError::fail(
            "nix key convert-secret-to-public wrote no public key".into(),
        ));
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PUBLIC_FILE_MODE)
        .open(public)
        .map_err(|e| EnsureError::fail(format!("{}: {e}", public.display())))?;
    file.write_all(&output.stdout)
        .map_err(|e| EnsureError::fail(format!("{}: write public: {e}", public.display())))?;
    file.sync_all()
        .map_err(|e| EnsureError::fail(format!("{}: sync public: {e}", public.display())))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_refuses_force() {
        let err = parse_args([
            "surmount-nix-store-key",
            "ensure",
            "--name",
            "surmount-builder-2",
            "--secret",
            "/tmp/s",
            "--public",
            "/tmp/p",
            "--force",
        ])
        .unwrap_err();
        assert_eq!(err.exit_code, 2);
        assert!(err.message.contains("--force"));
    }

    #[test]
    fn store_path_shape() {
        assert!(is_nix_store_dest(Path::new("/nix/store")));
        assert!(is_nix_store_dest(Path::new("/nix/store/foo")));
        assert!(!is_nix_store_dest(Path::new("/nix/store-foo")));
        assert!(!is_nix_store_dest(Path::new("/var/lib/surmount/secrets/k")));
    }
}
