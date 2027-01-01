//! Persist keys on this host. Never overwrite on ensure. Never follow symlinks.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use crate::error::HostKeysError;
use crate::generate::generate_key;
use crate::types::{
    DIR_MODE, HostKeysConfig, KeySpec, PRIVATE_FILE_MODE, PUBLIC_FILE_MODE, PublicRecord,
    hex_encode, refuse_forbidden_dest,
};

const STATUS_CREATED: &str = "created";
const STATUS_EXISTS: &str = "exists";
const STATUS_ROTATED: &str = "rotated";

/// Create missing keys. Existing private files are left untouched.
pub fn ensure_keys(config: &HostKeysConfig) -> Result<Vec<PublicRecord>, HostKeysError> {
    config.check()?;
    prepare_root(config)?;
    let mut out = Vec::with_capacity(config.keys.len());
    for spec in &config.keys {
        out.push(ensure_one(config, spec)?);
    }
    Ok(out)
}

/// Public material only. Never reads private bytes onto stdout.
pub fn show_public(config: &HostKeysConfig, name: &str) -> Result<PublicRecord, HostKeysError> {
    config.check()?;
    let spec = config.find(name)?;
    refuse_path(config, spec)?;
    let public_path = config.public_path(spec);
    if !public_path.exists() {
        return Err(HostKeysError::config(
            Some(public_path),
            format!("{}: public key missing; run ensure", spec.name),
        ));
    }
    refuse_symlink(&public_path)?;
    let public_hex = read_public_hex(&public_path)?;
    let previous_public_hex = read_previous_public(config, spec)?;
    Ok(record(spec, public_hex, previous_public_hex, STATUS_EXISTS))
}

/// New local key. Previous public stays for overlap. Old private is replaced.
pub fn rotate_key(config: &HostKeysConfig, name: &str) -> Result<PublicRecord, HostKeysError> {
    config.check()?;
    let spec = config.find(name)?;
    prepare_root(config)?;
    refuse_path(config, spec)?;
    let private_path = config.private_path(spec);
    let public_path = config.public_path(spec);
    if !private_path.exists() {
        return Err(HostKeysError::config(
            Some(private_path),
            format!(
                "{}: private key missing; run ensure before rotate",
                spec.name
            ),
        ));
    }
    refuse_symlink(&private_path)?;
    refuse_symlink(&public_path)?;
    let previous_hex = if public_path.exists() {
        Some(read_public_hex(&public_path)?)
    } else {
        None
    };
    let generated = generate_key(spec.algorithm)?;
    let public_hex = hex_encode(&generated.public);
    if let Some(prev) = previous_hex.as_ref() {
        write_file_replace(
            &config.previous_public_path(spec),
            format!("{prev}\n").as_bytes(),
            PUBLIC_FILE_MODE,
        )?;
    }
    write_file_replace(
        &public_path,
        format!("{public_hex}\n").as_bytes(),
        PUBLIC_FILE_MODE,
    )?;
    write_file_replace(
        &private_path,
        generated.private.as_slice(),
        PRIVATE_FILE_MODE,
    )?;
    Ok(record(spec, public_hex, previous_hex, STATUS_ROTATED))
}

/// Contract failure if this ever returns private bytes.
pub fn copy_private_to_peer(_config: &HostKeysConfig) -> Result<Vec<u8>, HostKeysError> {
    Err(HostKeysError::forbidden(
        "host private keys never leave this host",
    ))
}

fn ensure_one(config: &HostKeysConfig, spec: &KeySpec) -> Result<PublicRecord, HostKeysError> {
    refuse_path(config, spec)?;
    let service_dir = config.service_dir(spec);
    mkdir_mode(&service_dir, DIR_MODE)?;
    let private_path = config.private_path(spec);
    let public_path = config.public_path(spec);
    refuse_symlink(&private_path)?;
    refuse_symlink(&public_path)?;
    let private_exists = private_path.exists();
    let public_exists = public_path.exists();
    match (private_exists, public_exists) {
        (true, true) => {
            set_mode(&private_path, PRIVATE_FILE_MODE)?;
            set_mode(&public_path, PUBLIC_FILE_MODE)?;
            let public_hex = read_public_hex(&public_path)?;
            let previous_public_hex = read_previous_public(config, spec)?;
            Ok(record(spec, public_hex, previous_public_hex, STATUS_EXISTS))
        }
        (false, false) => {
            let generated = generate_key(spec.algorithm)?;
            let public_hex = hex_encode(&generated.public);
            write_file_exclusive(
                &private_path,
                generated.private.as_slice(),
                PRIVATE_FILE_MODE,
            )?;
            write_file_exclusive(
                &public_path,
                format!("{public_hex}\n").as_bytes(),
                PUBLIC_FILE_MODE,
            )?;
            Ok(record(spec, public_hex, None, STATUS_CREATED))
        }
        (true, false) => Err(HostKeysError::config(
            Some(public_path),
            format!(
                "{}: incomplete pair (private exists, public missing)",
                spec.name
            ),
        )),
        (false, true) => Err(HostKeysError::config(
            Some(private_path),
            format!(
                "{}: incomplete pair (public exists, private missing)",
                spec.name
            ),
        )),
    }
}

fn prepare_root(config: &HostKeysConfig) -> Result<(), HostKeysError> {
    refuse_forbidden_dest(&config.secrets_root)?;
    refuse_symlink(&config.secrets_root)?;
    mkdir_mode(&config.secrets_root, DIR_MODE)?;
    Ok(())
}

fn refuse_path(config: &HostKeysConfig, spec: &KeySpec) -> Result<(), HostKeysError> {
    refuse_forbidden_dest(&config.service_dir(spec))?;
    refuse_forbidden_dest(&config.private_path(spec))?;
    refuse_forbidden_dest(&config.public_path(spec))?;
    refuse_symlink(&config.service_dir(spec))?;
    Ok(())
}

fn refuse_symlink(path: &Path) -> Result<(), HostKeysError> {
    match path.symlink_metadata() {
        Ok(meta) if meta.file_type().is_symlink() => Err(HostKeysError::forbidden(format!(
            "refusing symlink destination: {}",
            path.display()
        ))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(HostKeysError::io(Some(path.to_path_buf()), e.to_string())),
        Ok(_) => Ok(()),
    }
}

fn mkdir_mode(path: &Path, mode: u32) -> Result<(), HostKeysError> {
    if path.exists() {
        refuse_symlink(path)?;
        set_mode(path, mode)?;
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        if parent != path {
            if parent.exists() {
                refuse_symlink(parent)?;
            }
        }
    }
    fs::create_dir_all(path)
        .map_err(|e| HostKeysError::io(Some(path.to_path_buf()), e.to_string()))?;
    refuse_symlink(path)?;
    set_mode(path, mode)?;
    Ok(())
}

fn set_mode(path: &Path, mode: u32) -> Result<(), HostKeysError> {
    let perms = fs::Permissions::from_mode(mode);
    fs::set_permissions(path, perms)
        .map_err(|e| HostKeysError::io(Some(path.to_path_buf()), e.to_string()))
}

fn write_file_exclusive(path: &Path, data: &[u8], mode: u32) -> Result<(), HostKeysError> {
    refuse_forbidden_dest(path)?;
    refuse_symlink(path)?;
    let mut opts = OpenOptions::new();
    opts.write(true)
        .create_new(true)
        .mode(mode)
        .custom_flags(libc::O_NOFOLLOW);
    let mut file = opts
        .open(path)
        .map_err(|e| HostKeysError::io(Some(path.to_path_buf()), e.to_string()))?;
    file.write_all(data)
        .map_err(|e| HostKeysError::io(Some(path.to_path_buf()), e.to_string()))?;
    file.sync_all()
        .map_err(|e| HostKeysError::io(Some(path.to_path_buf()), e.to_string()))?;
    drop(file);
    set_mode(path, mode)
}

fn write_file_replace(path: &Path, data: &[u8], mode: u32) -> Result<(), HostKeysError> {
    refuse_forbidden_dest(path)?;
    refuse_symlink(path)?;
    let tmp = tmp_path(path);
    if tmp.exists() {
        refuse_symlink(&tmp)?;
        fs::remove_file(&tmp).map_err(|e| HostKeysError::io(Some(tmp.clone()), e.to_string()))?;
    }
    write_file_exclusive(&tmp, data, mode)?;
    fs::rename(&tmp, path)
        .map_err(|e| HostKeysError::io(Some(path.to_path_buf()), e.to_string()))?;
    set_mode(path, mode)
}

fn tmp_path(path: &Path) -> PathBuf {
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".tmp");
    PathBuf::from(tmp)
}

fn read_public_hex(path: &Path) -> Result<String, HostKeysError> {
    let text = fs::read_to_string(path)
        .map_err(|e| HostKeysError::io(Some(path.to_path_buf()), e.to_string()))?;
    let hex = text.trim();
    if hex.is_empty() || !hex.chars().all(|c| c.is_ascii_hexdigit()) || hex.len() % 2 != 0 {
        return Err(HostKeysError::config(
            Some(path.to_path_buf()),
            "public file is not hex",
        ));
    }
    Ok(hex.to_ascii_lowercase())
}

fn read_previous_public(
    config: &HostKeysConfig,
    spec: &KeySpec,
) -> Result<Option<String>, HostKeysError> {
    let path = config.previous_public_path(spec);
    match path.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(HostKeysError::io(Some(path), e.to_string())),
        Ok(meta) if meta.file_type().is_symlink() => Err(HostKeysError::forbidden(format!(
            "refusing symlink destination: {}",
            path.display()
        ))),
        Ok(_) => Ok(Some(read_public_hex(&path)?)),
    }
}

fn record(
    spec: &KeySpec,
    public_hex: String,
    previous_public_hex: Option<String>,
    status: &str,
) -> PublicRecord {
    PublicRecord {
        name: spec.name.clone(),
        service: spec.service.clone(),
        algorithm: spec.algorithm.as_str().to_string(),
        public_hex,
        previous_public_hex,
        status: status.to_string(),
    }
}
