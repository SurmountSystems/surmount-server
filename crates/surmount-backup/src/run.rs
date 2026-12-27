//! Unified backup run: coverage, Splora checkpoint, Heartwood, Carbonado wrap.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

use crate::carbonado_blob;
use crate::chunks::{
    CHUNK_PLAINTEXT_MAX, build_chunk_index, decoded_is_chunk_index, encode_chunk_index,
    parse_chunk_index,
};
use crate::error::{Error, Result};
use crate::io;
use crate::paths;
use crate::postgres;

/// Spec 8.2 coverage table. Host private keys are excluded.
pub const COVERAGE_STORES: &[&str] = &[
    "postgres-surmount",
    "postgres-stalwart",
    "postgres-vaultwarden",
    "stalwart-cold",
    "heartwood",
    "git-bolt",
    "splora",
    "vaultwarden-attachments",
    "management-ui",
    "bus-relay",
    "carbonado",
    "static-sites",
];

pub const EXCLUDED_STORES: &[&str] = &["host-private-keys"];

pub const PLAINTEXT_CANARY: &str = "SURMOUNT_BACKUP_PLAINTEXT_CANARY";

/// Documented Splora checkpoint files. Live RocksDB (`*.sst`, `LOCK`, `LOG`,
/// `CURRENT`, `MANIFEST-*`) is not copied. The mechanism is: copy only these
/// names (and files under `checkpoint/`); refuse if none of them exist, so a
/// live open DB tree is never `copy_tree`'d.
const SPLORA_CHECKPOINT_FILES: &[&str] = &[
    "TIP",
    "CHECKPOINT",
    "checkpoint",
    "CHECKPOINT.json",
    "height",
    "root",
];

fn rel_display(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| path.to_string_lossy().into_owned())
}

fn is_live_db_name(name: &str) -> bool {
    name == "LOCK"
        || name == "LOG"
        || name == "CURRENT"
        || name.ends_with(".sst")
        || name.ends_with(".ldb")
        || name.starts_with("MANIFEST-")
        || (name.ends_with(".log") && name != "CHECKPOINT.log")
}

/// Packed store files. Never a `store={name}` coverage string.
const PACK_MAGIC: &[u8; 9] = b"SMBKPACK1";

fn env_dir(var: &str, default: &str) -> PathBuf {
    PathBuf::from(paths::env_or(var, default))
}

fn store_source_dir(name: &str) -> Result<PathBuf> {
    let (var, default): (&str, &str) = match name {
        "carbonado" => (
            "SURMOUNT_BACKUP_CARBONADO_DIR",
            "/var/lib/surmount-carbonado/backup",
        ),
        "splora" => ("SURMOUNT_BACKUP_SPLORA_DIR", "/var/lib/splora"),
        "heartwood" => (
            "SURMOUNT_BACKUP_HEARTWOOD_DIR",
            "/var/lib/surmount-heartwood",
        ),
        "git-bolt" => ("SURMOUNT_BACKUP_GIT_BOLT_DIR", "/var/lib/surmount-git-bolt"),
        "stalwart-cold" => ("SURMOUNT_BACKUP_STALWART_COLD_DIR", paths::COLD_LIVE_STORE),
        "vaultwarden-attachments" => (
            "SURMOUNT_BACKUP_VAULTWARDEN_ATTACHMENTS_DIR",
            "/var/lib/vaultwarden/attachments",
        ),
        "management-ui" => (
            "SURMOUNT_BACKUP_MANAGEMENT_UI_DIR",
            "/var/lib/surmount/console",
        ),
        "bus-relay" => (
            "SURMOUNT_BACKUP_BUS_RELAY_DIR",
            "/var/lib/surmount-bus-relay",
        ),
        "static-sites" => (
            "SURMOUNT_BACKUP_STATIC_SITES_DIR",
            "/var/lib/surmount/static-sites",
        ),
        other => {
            return Err(Error::fail(format!(
                "no source directory mapping for store {other}"
            )));
        }
    };
    Ok(env_dir(var, default))
}

fn file_has_magic(path: &Path, magic: &[u8]) -> bool {
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let mut buf = vec![0u8; magic.len()];
    f.read_exact(&mut buf).is_ok() && buf.as_slice() == magic
}

fn path_has_secrets_component(path: &Path) -> bool {
    path.components().any(|c| c.as_os_str() == "secrets")
}

/// Carbonado objects live under `{ns}/objects/{prefix}/{hex}`, or are
/// sealed `SURMOUNT-COBJ1` envelopes. Legacy `SMBK1` files may still be
/// packed. `.meta` sidecars are not objects.
fn is_carbonado_object_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if name.ends_with(".meta") || is_live_db_name(name) || path_has_secrets_component(path) {
        return false;
    }
    let under_objects = path
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        == Some("objects");
    under_objects
        || file_has_magic(path, carbonado_blob::STORED_MAGIC)
        || file_has_magic(path, b"SMBK1")
}

fn pack_files(root: &Path, paths: &[PathBuf]) -> Result<Vec<u8>> {
    if paths.is_empty() {
        return Err(Error::fail(format!(
            "store {} has no files to pack; refuse empty coverage payload",
            root.display()
        )));
    }
    let mut out = PACK_MAGIC.to_vec();
    for path in paths {
        let rel = rel_display(root, path);
        if rel.is_empty() || rel.contains('\0') {
            return Err(Error::fail(format!("refusing pack path {rel:?}")));
        }
        let data = fs::read(path).map_err(|e| Error::io(path.clone(), e))?;
        let nb = rel.as_bytes();
        let nlen = u32::try_from(nb.len()).map_err(|_| Error::fail("pack path too long".into()))?;
        out.extend_from_slice(&nlen.to_be_bytes());
        out.extend_from_slice(nb);
        out.extend_from_slice(&(data.len() as u64).to_be_bytes());
        out.extend_from_slice(&data);
    }
    Ok(out)
}

fn collect_files(root: &Path, keep: impl Fn(&Path) -> bool) -> Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    io::walk_files(root, |path| {
        if keep(path) {
            paths.push(path.to_path_buf());
        }
        Ok(())
    })?;
    paths.sort();
    Ok(paths)
}

fn refuse_coverage_string_body(name: &str, bytes: &[u8]) -> Result<()> {
    if bytes.is_empty() {
        return Err(Error::fail(format!(
            "store {name} produced empty bytes; refuse coverage-string fallback"
        )));
    }
    if let Ok(text) = std::str::from_utf8(bytes)
        && text.starts_with("store=")
        && text.contains("kind=carbonado-c15")
    {
        return Err(Error::fail(format!(
            "store {name} body is a store-name coverage string; refuse"
        )));
    }
    Ok(())
}

fn encrypt_store_bytes(
    dest: &Path,
    name: &str,
    bytes: &[u8],
    extra: &str,
    id_src: &mut Sha256,
    manifest: &mut String,
) -> Result<()> {
    refuse_coverage_string_body(name, bytes)?;
    id_src.update(bytes);
    let object = format!("{name}.c15");
    let stored = store_encrypted(dest, &object, bytes)?;
    let mut extra_all = extra.to_string();
    extra_all.push_str(&stored.manifest_lines());
    append_object_manifest(manifest, name, &object, &extra_all);
    Ok(())
}

fn pack_carbonado_store(root: &Path) -> Result<Vec<u8>> {
    if !root.is_dir() {
        return Err(Error::fail(format!(
            "carbonado store {} is not a directory; refuse coverage-string fallback",
            root.display()
        )));
    }
    if !io::dir_is_nonempty(root)? {
        return Err(Error::fail(format!(
            "carbonado store {} is empty; refuse coverage-string fallback",
            root.display()
        )));
    }
    let paths = collect_files(root, is_carbonado_object_file)?;
    if paths.is_empty() {
        return Err(Error::fail(format!(
            "carbonado store {} has no carbonado objects; refuse coverage-string fallback",
            root.display()
        )));
    }
    pack_files(root, &paths)
}

fn pack_regular_store_files(root: &Path, name: &str) -> Result<Vec<u8>> {
    if !root.is_dir() {
        return Err(Error::fail(format!(
            "store {name} directory {} is not a directory; refuse coverage-string fallback",
            root.display()
        )));
    }
    if !io::dir_is_nonempty(root)? {
        return Err(Error::fail(format!(
            "store {name} directory {} is empty; refuse coverage-string fallback",
            root.display()
        )));
    }
    let paths = collect_files(root, |path| {
        !path_has_secrets_component(path)
            && !path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(is_live_db_name)
    })?;
    pack_files(root, &paths)
}

fn backup_git_bundle_store(
    dest: &Path,
    name: &str,
    extra: &str,
    id_src: &mut Sha256,
    manifest: &mut String,
) -> Result<()> {
    let repo = store_source_dir(name)?;
    let work = dest.join(format!("{name}-bundle"));
    heartwood_backup(&repo, &work)?;
    let bundle = work.join("heartwood.bundle");
    if !bundle.is_file() {
        return Err(Error::fail(format!(
            "store {name} git bundle {} is missing; refuse coverage-string fallback",
            bundle.display()
        )));
    }
    let bytes = fs::read(&bundle).map_err(|e| Error::io(bundle.clone(), e))?;
    encrypt_store_bytes(dest, name, &bytes, extra, id_src, manifest)
}

fn backup_splora_store(dest: &Path, id_src: &mut Sha256, manifest: &mut String) -> Result<()> {
    let live = store_source_dir("splora")?;
    let chk = dest.join("splora-checkpoint");
    splora_checkpoint(&live, &chk)?;
    let paths = collect_files(&chk, |path| {
        !path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(is_live_db_name)
    })?;
    let bytes = pack_files(&chk, &paths)?;
    encrypt_store_bytes(
        dest,
        "splora",
        &bytes,
        "splora=checkpoint-files-not-live-db\n",
        id_src,
        manifest,
    )
}

/// Result of wrapping one logical backup object. Large payloads become a
/// SURMOUNT-CHUNKS1 index plus SURMOUNT-COBJ1 parts under Carbonado's 16 MiB cap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredObject {
    pub name: String,
    pub parts: Vec<String>,
    pub total_bytes: usize,
    pub chunk_max: usize,
}

impl StoredObject {
    pub fn manifest_lines(&self) -> String {
        let mut extra = format!(
            "carbonado_chunk_max={}\ncarbonado_chunks={}\ncarbonado_total_bytes={}\n",
            self.chunk_max,
            self.parts.len().max(1),
            self.total_bytes
        );
        for part in &self.parts {
            extra.push_str("carbonado_chunk=");
            extra.push_str(part);
            extra.push('\n');
        }
        extra
    }
}

fn write_one_envelope(dest: &Path, name: &str, plaintext: &[u8]) -> Result<()> {
    if plaintext.len() > CHUNK_PLAINTEXT_MAX {
        return Err(Error::fail(format!(
            "envelope encode: object too large: {} bytes (Carbonado max {CHUNK_PLAINTEXT_MAX})",
            plaintext.len()
        )));
    }
    let stored = carbonado_blob::encode_blob(plaintext)?;
    carbonado_blob::stored_lacks_plaintext_content_key(&stored)?;
    io::durable_write(&dest.join("objects").join(name), &stored)?;
    Ok(())
}

/// Carbonado-wrap plaintext into `dest/objects/<name>` as SURMOUNT-COBJ1.
/// Payloads larger than [`CHUNK_PLAINTEXT_MAX`] (16 MiB) are split. Each
/// chunk is its own SURMOUNT-COBJ1 envelope to host and recovery public keys.
/// `dest/objects/<name>` then holds a SURMOUNT-COBJ1 envelope of a
/// SURMOUNT-CHUNKS1 manifest. No SMBK1. No plaintext content keys.
pub fn store_encrypted(dest: &Path, name: &str, plaintext: &[u8]) -> Result<StoredObject> {
    paths::refuse_unified_dest(dest)?;
    if name.is_empty() || name.contains('/') || name.contains('\0') {
        return Err(Error::fail(format!(
            "object name {name:?} is not a single path component"
        )));
    }
    if plaintext.len() <= CHUNK_PLAINTEXT_MAX {
        write_one_envelope(dest, name, plaintext)?;
        return Ok(StoredObject {
            name: name.to_string(),
            parts: Vec::new(),
            total_bytes: plaintext.len(),
            chunk_max: CHUNK_PLAINTEXT_MAX,
        });
    }
    let index = build_chunk_index(name, plaintext)?;
    let mut offset = 0usize;
    for part in &index.parts {
        let end = offset
            .checked_add(part.bytes)
            .ok_or_else(|| Error::fail("internal: chunk offset overflow".into()))?;
        if end > plaintext.len() || offset >= end {
            return Err(Error::fail(format!(
                "internal: chunk {} range {offset}..{end} is outside plaintext {}",
                part.index,
                plaintext.len()
            )));
        }
        write_one_envelope(dest, &part.name, &plaintext[offset..end])?;
        offset = end;
    }
    let index_bytes = encode_chunk_index(&index).into_bytes();
    write_one_envelope(dest, name, &index_bytes)?;
    Ok(StoredObject {
        name: name.to_string(),
        parts: index.parts.iter().map(|p| p.name.clone()).collect(),
        total_bytes: plaintext.len(),
        chunk_max: CHUNK_PLAINTEXT_MAX,
    })
}

pub fn verify_stored(dest: &Path, name: &str) -> Result<Vec<u8>> {
    paths::refuse_unified_dest(dest)?;
    let path = dest.join("objects").join(name);
    let stored = fs::read(&path).map_err(|e| Error::io(path, e))?;
    let decoded = carbonado_blob::decode_blob(&stored).map_err(|e| {
        Error::fail(format!(
            "tamper detected: carbonado object {name} failed verification: {e}"
        ))
    })?;
    if !decoded_is_chunk_index(&decoded) {
        return Ok(decoded);
    }
    let index = parse_chunk_index(name, &decoded)?;
    let mut out = Vec::with_capacity(index.total_bytes);
    for part in &index.parts {
        let part_path = dest.join("objects").join(&part.name);
        let part_stored = fs::read(&part_path).map_err(|e| Error::io(part_path, e))?;
        carbonado_blob::stored_lacks_plaintext_content_key(&part_stored)?;
        let part_plain = carbonado_blob::decode_blob(&part_stored).map_err(|e| {
            Error::fail(format!(
                "tamper detected: carbonado chunk {} failed verification: {e}",
                part.name
            ))
        })?;
        if part_plain.len() != part.bytes {
            return Err(Error::fail(format!(
                "tamper detected: chunk {} decoded {} bytes, index says {}",
                part.name,
                part_plain.len(),
                part.bytes
            )));
        }
        if io::sha256_hex(&part_plain) != part.sha256_hex {
            return Err(Error::fail(format!(
                "tamper detected: chunk {} sha256 mismatch",
                part.name
            )));
        }
        out.extend_from_slice(&part_plain);
    }
    if out.len() != index.total_bytes {
        return Err(Error::fail(format!(
            "tamper detected: reassembled {} bytes, index says {}",
            out.len(),
            index.total_bytes
        )));
    }
    Ok(out)
}

fn append_object_manifest(manifest: &mut String, store: &str, object: &str, extra: &str) {
    manifest.push_str("store=");
    manifest.push_str(store);
    manifest.push('\n');
    manifest.push_str("object=");
    manifest.push_str(object);
    manifest.push('\n');
    manifest.push_str("carbonado_magic=SURMOUNT-COBJ1\n");
    manifest.push_str("carbonado_format=15\n");
    if !extra.is_empty() {
        manifest.push_str(extra);
        if !extra.ends_with('\n') {
            manifest.push('\n');
        }
    }
}

fn backup_postgres_cluster(dest: &Path, id_src: &mut Sha256) -> Result<(String, String)> {
    if !postgres::tools_available() {
        return Err(Error::fail(
            "pg_basebackup/pg_verifybackup not available; refuse coverage-string fallback".into(),
        ));
    }
    if !postgres::server_ready() {
        return Err(Error::fail(
            "postgres is not ready; refuse coverage-string fallback".into(),
        ));
    }
    let pg_dir = dest.join("pg-base");
    postgres::take_basebackup(&pg_dir)?;
    let tar = pg_dir.join("base.tar");
    if !tar.is_file() {
        return Err(Error::fail(format!(
            "pg_basebackup dest {} has no base.tar; refuse coverage-string fallback",
            pg_dir.display()
        )));
    }
    let bytes = fs::read(&tar).map_err(|e| Error::io(tar.clone(), e))?;
    refuse_coverage_string_body("postgres-cluster", &bytes)?;
    id_src.update(&bytes);
    let stored = store_encrypted(dest, "postgres-cluster.c15", &bytes)?;
    let mut extra = String::from("pg_basebackup=pg-base\npg_verifybackup=ok\n");
    extra.push_str(&stored.manifest_lines());
    Ok(("postgres-cluster.c15".into(), extra))
}

fn backup_one_store(
    dest: &Path,
    name: &str,
    pg_object: Option<&(String, String)>,
    id_src: &mut Sha256,
    manifest: &mut String,
) -> Result<()> {
    match name {
        n if n.starts_with("postgres-") => {
            let (object, extra) = pg_object
                .ok_or_else(|| Error::fail("internal: postgres cluster object missing".into()))?;
            id_src.update(n.as_bytes());
            append_object_manifest(manifest, n, object, extra);
        }
        "carbonado" => {
            let root = store_source_dir("carbonado")?;
            let bytes = pack_carbonado_store(&root)?;
            encrypt_store_bytes(
                dest,
                "carbonado",
                &bytes,
                "carbonado_envelope=SURMOUNT-COBJ1\n",
                id_src,
                manifest,
            )?;
        }
        "splora" => backup_splora_store(dest, id_src, manifest)?,
        "heartwood" => backup_git_bundle_store(
            dest,
            "heartwood",
            "heartwood=git-bundle-all\n",
            id_src,
            manifest,
        )?,
        "git-bolt" => backup_git_bundle_store(
            dest,
            "git-bolt",
            "git-bolt=git-bundle-all\n",
            id_src,
            manifest,
        )?,
        other => {
            let root = store_source_dir(other)?;
            let bytes = pack_regular_store_files(&root, other)?;
            encrypt_store_bytes(dest, other, &bytes, "", id_src, manifest)?;
        }
    }
    Ok(())
}

pub fn backup_run(dest: &Path, enabled: &[&str]) -> Result<String> {
    paths::refuse_unified_dest(dest)?;
    for name in enabled {
        if EXCLUDED_STORES.contains(name) {
            return Err(Error::fail(format!(
                "refusing to back up excluded store {name}"
            )));
        }
        if !COVERAGE_STORES.contains(name) {
            return Err(Error::fail(format!(
                "unknown store {name}; not in the 8.2 coverage table"
            )));
        }
    }
    fs::create_dir_all(dest).map_err(|e| Error::io(dest.to_path_buf(), e))?;
    let mut manifest = String::new();
    let mut id_src = Sha256::new();
    id_src.update(b"surmount-backup-run");
    let needs_pg = enabled.iter().any(|n| n.starts_with("postgres-"));
    let pg_object = if needs_pg {
        Some(backup_postgres_cluster(dest, &mut id_src)?)
    } else {
        None
    };
    for name in enabled {
        backup_one_store(dest, name, pg_object.as_ref(), &mut id_src, &mut manifest)?;
    }
    let id = io::to_lower_hex(id_src.finalize().as_ref());
    let mut body = format!("backup_id={id}\n");
    body.push_str(&manifest);
    io::durable_write(&dest.join("MANIFEST"), body.as_bytes())?;
    Ok(id)
}

pub fn read_manifest_stores(dest: &Path) -> Result<Vec<String>> {
    let path = dest.join("MANIFEST");
    let body = fs::read_to_string(&path).map_err(|e| Error::io(path.clone(), e))?;
    let mut stores = Vec::new();
    for line in body.lines() {
        if let Some(name) = line.strip_prefix("store=") {
            stores.push(name.to_string());
        }
    }
    Ok(stores)
}

fn copy_splora_checkpoint_file(live: &Path, dest: &Path, name: &str) -> Result<bool> {
    let from = live.join(name);
    if !from.exists() {
        return Ok(false);
    }
    if from.is_dir() {
        io::copy_tree(&from, &dest.join(name))?;
        return Ok(true);
    }
    if from.is_file() {
        fs::create_dir_all(dest).map_err(|e| Error::io(dest.to_path_buf(), e))?;
        fs::copy(&from, dest.join(name)).map_err(|e| Error::io(dest.join(name), e))?;
        return Ok(true);
    }
    Ok(false)
}

/// Consistent Splora checkpoint: documented files only.
///
/// Does not `copy_tree` the live directory. Live RocksDB files (`*.sst` and
/// friends) stay uncopied so an in-flight write is not in the checkpoint.
pub fn splora_checkpoint(live: &Path, dest: &Path) -> Result<()> {
    paths::refuse_unified_dest(dest)?;
    if !live.is_dir() {
        return Err(Error::fail(format!(
            "splora live {} is not a directory",
            live.display()
        )));
    }
    if dest.exists() && io::dir_is_nonempty(dest)? {
        return Err(Error::fail(format!(
            "splora checkpoint dest {} is not empty",
            dest.display()
        )));
    }
    fs::create_dir_all(dest).map_err(|e| Error::io(dest.to_path_buf(), e))?;
    let mut copied = 0usize;
    for name in SPLORA_CHECKPOINT_FILES {
        if copy_splora_checkpoint_file(live, dest, name)? {
            copied += 1;
        }
    }
    if copied == 0 {
        return Err(Error::fail(format!(
            "splora live {} has no documented checkpoint files (TIP/CHECKPOINT); refuse live DB copy of open sst/ldb",
            live.display()
        )));
    }
    let mut sums = String::new();
    io::walk_files(dest, |path| {
        if path.file_name().is_some_and(|n| n == "CHECKPOINT_SHA256") {
            return Ok(());
        }
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(is_live_db_name)
        {
            return Err(Error::fail(format!(
                "refusing live DB file in checkpoint: {}",
                path.display()
            )));
        }
        let hex = io::sha256_file(path)?;
        sums.push_str(&rel_display(dest, path));
        sums.push(' ');
        sums.push_str(&hex);
        sums.push('\n');
        Ok(())
    })?;
    io::durable_write(&dest.join("CHECKPOINT_SHA256"), sums.as_bytes())?;
    Ok(())
}

pub fn splora_restore(checkpoint: &Path, dest: &Path) -> Result<()> {
    paths::refuse_unified_dest(dest)?;
    if !checkpoint.is_dir() {
        return Err(Error::fail(format!(
            "splora checkpoint {} is not a directory",
            checkpoint.display()
        )));
    }
    if dest.exists() && io::dir_is_nonempty(dest)? {
        return Err(Error::fail(format!(
            "splora restore dest {} is not empty",
            dest.display()
        )));
    }
    io::copy_tree(checkpoint, dest)?;
    Ok(())
}

fn git(dir: Option<&Path>, args: &[&str]) -> Result<std::process::Output> {
    let mut cmd = Command::new("git");
    if let Some(dir) = dir {
        cmd.current_dir(dir);
    }
    cmd.args(args);
    cmd.env("GIT_AUTHOR_NAME", "Surmount");
    cmd.env("GIT_AUTHOR_EMAIL", "backup@surmount.systems");
    cmd.env("GIT_COMMITTER_NAME", "Surmount");
    cmd.env("GIT_COMMITTER_EMAIL", "backup@surmount.systems");
    let out = cmd
        .output()
        .map_err(|e| Error::fail(format!("git {args:?}: {e}")))?;
    if !out.status.success() {
        return Err(Error::fail(format!(
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        )));
    }
    Ok(out)
}

pub fn heartwood_backup(repo: &Path, dest: &Path) -> Result<()> {
    paths::refuse_unified_dest(dest)?;
    if !repo.is_dir() {
        return Err(Error::fail(format!(
            "heartwood repo {} is not a directory",
            repo.display()
        )));
    }
    fs::create_dir_all(dest).map_err(|e| Error::io(dest.to_path_buf(), e))?;
    let bundle = dest.join("heartwood.bundle");
    git(
        Some(repo),
        &[
            "bundle",
            "create",
            bundle
                .to_str()
                .ok_or_else(|| Error::fail("heartwood bundle path is not UTF-8".into()))?,
            "--all",
        ],
    )?;
    Ok(())
}

pub fn heartwood_restore(backup: &Path, dest: &Path) -> Result<()> {
    paths::refuse_unified_dest(dest)?;
    let bundle = if backup.is_dir() {
        backup.join("heartwood.bundle")
    } else {
        backup.to_path_buf()
    };
    if !bundle.is_file() {
        return Err(Error::fail(format!(
            "heartwood bundle {} is missing",
            bundle.display()
        )));
    }
    if dest.exists() && io::dir_is_nonempty(dest)? {
        return Err(Error::fail(format!(
            "heartwood restore dest {} is not empty",
            dest.display()
        )));
    }
    if dest.exists() {
        fs::remove_dir(dest).map_err(|e| Error::io(dest.to_path_buf(), e))?;
    }
    git(
        None,
        &[
            "clone",
            bundle
                .to_str()
                .ok_or_else(|| Error::fail("heartwood bundle path is not UTF-8".into()))?,
            dest.to_str()
                .ok_or_else(|| Error::fail("heartwood restore dest is not UTF-8".into()))?,
        ],
    )?;
    Ok(())
}

pub fn stored_contains_plaintext_canary(dest: &Path) -> Result<bool> {
    if !dest.exists() {
        return Ok(false);
    }
    let needle = PLAINTEXT_CANARY.as_bytes();
    let mut found = false;
    io::walk_files(dest, |path| {
        let bytes = fs::read(path).map_err(|e| Error::io(path.to_path_buf(), e))?;
        if bytes.windows(needle.len()).any(|w| w == needle) {
            found = true;
        }
        Ok(())
    })?;
    Ok(found)
}
