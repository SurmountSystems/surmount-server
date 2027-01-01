//! Durable on-disk store. `put` fsyncs the object file then the directory.

use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::future::Future;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::object_store::SealedStore;
use crate::{
    HostSecret, ObjectRef, SealedObject, StoreError, hex_encode, slice_range, verify_envelope,
};

const META_MAGIC: &[u8; 6] = b"CMETA1";

#[derive(Clone, Debug)]
struct ObjectMetaFile {
    refs: u32,
    backup_retained: bool,
    pins: BTreeSet<String>,
}

impl ObjectMetaFile {
    fn new() -> Self {
        Self {
            refs: 1,
            backup_retained: false,
            pins: BTreeSet::new(),
        }
    }

    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::from(&META_MAGIC[..]);
        out.extend_from_slice(&self.refs.to_le_bytes());
        out.push(u8::from(self.backup_retained));
        out.extend_from_slice(&(self.pins.len() as u32).to_le_bytes());
        for pin in &self.pins {
            let b = pin.as_bytes();
            let n = u16::try_from(b.len()).unwrap_or(u16::MAX);
            out.extend_from_slice(&n.to_le_bytes());
            out.extend_from_slice(&b[..n as usize]);
        }
        out
    }

    fn decode(bytes: &[u8]) -> Result<Self, StoreError> {
        if bytes.len() < 6 + 4 + 1 + 4 {
            return Err(StoreError::Io("object meta truncated".into()));
        }
        if &bytes[..6] != META_MAGIC {
            return Err(StoreError::Io("object meta magic".into()));
        }
        let refs = u32::from_le_bytes(bytes[6..10].try_into().unwrap());
        let backup_retained = bytes[10] != 0;
        let pin_count = u32::from_le_bytes(bytes[11..15].try_into().unwrap()) as usize;
        let mut cur = &bytes[15..];
        let mut pins = BTreeSet::new();
        for _ in 0..pin_count {
            if cur.len() < 2 {
                return Err(StoreError::Io("object meta pin truncated".into()));
            }
            let n = u16::from_le_bytes(cur[..2].try_into().unwrap()) as usize;
            cur = &cur[2..];
            if cur.len() < n {
                return Err(StoreError::Io("object meta pin body".into()));
            }
            let s = std::str::from_utf8(&cur[..n])
                .map_err(|_| StoreError::Io("object meta pin utf8".into()))?;
            pins.insert(s.to_owned());
            cur = &cur[n..];
        }
        Ok(Self {
            refs,
            backup_retained,
            pins,
        })
    }
}

struct DurableInner {
    root: PathBuf,
    fsyncs: AtomicU64,
    last_put_bytes: Mutex<Vec<Vec<u8>>>,
}

/// On-disk object store. Layout: `{root}/{namespace}/objects/{prefix}/{hex}`.
#[derive(Clone)]
pub struct DurableStore {
    inner: Arc<DurableInner>,
}

impl DurableStore {
    /// Open or create `root`. Does not write host private keys.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        fsync_dir(&root)?;
        Ok(Self {
            inner: Arc::new(DurableInner {
                root,
                fsyncs: AtomicU64::new(0),
                last_put_bytes: Mutex::new(Vec::new()),
            }),
        })
    }

    pub fn root(&self) -> &Path {
        &self.inner.root
    }

    pub fn fsync_count(&self) -> u64 {
        self.inner.fsyncs.load(Ordering::SeqCst)
    }

    pub fn last_put_bytes(&self) -> Vec<Vec<u8>> {
        self.inner
            .last_put_bytes
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    fn object_path(&self, namespace: &str, hash: &[u8; 32]) -> PathBuf {
        let hex = hex_encode(hash);
        let prefix = &hex[..2.min(hex.len())];
        self.inner
            .root
            .join(namespace)
            .join("objects")
            .join(prefix)
            .join(&hex)
    }

    fn meta_path(&self, namespace: &str, hash: &[u8; 32]) -> PathBuf {
        let mut p = self.object_path(namespace, hash);
        p.set_extension("meta");
        p
    }

    fn read_meta(&self, namespace: &str, hash: &[u8; 32]) -> Result<ObjectMetaFile, StoreError> {
        let path = self.meta_path(namespace, hash);
        let bytes = fs::read(&path)?;
        ObjectMetaFile::decode(&bytes)
    }

    fn write_meta(
        &self,
        namespace: &str,
        hash: &[u8; 32],
        meta: &ObjectMetaFile,
    ) -> Result<(), StoreError> {
        durable_replace(&self.meta_path(namespace, hash), &meta.encode())?;
        self.inner.fsyncs.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    pub async fn put_sealed(
        &self,
        sealed: SealedObject,
        namespace: String,
    ) -> Result<ObjectRef, StoreError> {
        let obj = ObjectRef {
            namespace: namespace.clone(),
            ciphertext_blake3: sealed.ciphertext_blake3,
            bao_root: sealed.bao_root,
            manifest_blake3: blake3::hash(&sealed.bytes).into(),
            len: sealed.bytes.len() as u64,
        };
        let path = self.object_path(&namespace, &sealed.ciphertext_blake3);
        if path.exists() {
            let mut meta = self.read_meta(&namespace, &sealed.ciphertext_blake3)?;
            meta.refs = meta.refs.saturating_add(1);
            self.write_meta(&namespace, &sealed.ciphertext_blake3, &meta)?;
            return Ok(obj);
        }
        durable_replace(&path, &sealed.bytes)?;
        self.inner.fsyncs.fetch_add(1, Ordering::SeqCst);
        self.write_meta(
            &namespace,
            &sealed.ciphertext_blake3,
            &ObjectMetaFile::new(),
        )?;
        if let Ok(mut last) = self.inner.last_put_bytes.lock() {
            last.push(sealed.bytes.clone());
        }
        Ok(obj)
    }

    pub async fn get_sealed(&self, obj: &ObjectRef) -> Result<SealedObject, StoreError> {
        let path = self.object_path(&obj.namespace, &obj.ciphertext_blake3);
        let bytes = match fs::read(&path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(StoreError::NotFound);
            }
            Err(e) => return Err(e.into()),
        };
        SealedObject::from_envelope_bytes(bytes)
    }

    pub async fn get(
        &self,
        obj: &ObjectRef,
        recipient: &HostSecret,
    ) -> Result<Vec<u8>, StoreError> {
        let sealed = self.get_sealed(obj).await?;
        crate::decode(&sealed, recipient)
    }

    pub async fn get_range(
        &self,
        obj: &ObjectRef,
        recipient: &HostSecret,
        offset: u64,
        len: u64,
    ) -> Result<Vec<u8>, StoreError> {
        let plain = self.get(obj, recipient).await?;
        slice_range(&plain, offset, len)
    }

    pub async fn pin(&self, obj: &ObjectRef, pin: impl Into<String>) -> Result<(), StoreError> {
        let mut meta = self.read_meta(&obj.namespace, &obj.ciphertext_blake3)?;
        meta.pins.insert(pin.into());
        self.write_meta(&obj.namespace, &obj.ciphertext_blake3, &meta)
    }

    pub async fn unpin(&self, obj: &ObjectRef, pin: impl Into<String>) -> Result<(), StoreError> {
        let mut meta = self.read_meta(&obj.namespace, &obj.ciphertext_blake3)?;
        meta.pins.remove(&pin.into());
        self.write_meta(&obj.namespace, &obj.ciphertext_blake3, &meta)
    }

    pub async fn unref(&self, obj: &ObjectRef) -> Result<(), StoreError> {
        let mut meta = self.read_meta(&obj.namespace, &obj.ciphertext_blake3)?;
        meta.refs = meta.refs.saturating_sub(1);
        self.write_meta(&obj.namespace, &obj.ciphertext_blake3, &meta)
    }

    pub async fn retain_backup(&self, obj: &ObjectRef) -> Result<(), StoreError> {
        let mut meta = self.read_meta(&obj.namespace, &obj.ciphertext_blake3)?;
        meta.backup_retained = true;
        self.write_meta(&obj.namespace, &obj.ciphertext_blake3, &meta)
    }

    pub async fn contains(&self, obj: &ObjectRef) -> bool {
        self.object_path(&obj.namespace, &obj.ciphertext_blake3)
            .exists()
    }

    pub async fn remove(&self, obj: &ObjectRef) {
        let path = self.object_path(&obj.namespace, &obj.ciphertext_blake3);
        let meta = self.meta_path(&obj.namespace, &obj.ciphertext_blake3);
        let dir = path.parent().map(Path::to_path_buf);
        let _ = fs::remove_file(&path);
        let _ = fs::remove_file(&meta);
        if let Some(dir) = dir {
            let _ = fsync_dir(&dir);
        }
    }

    /// Count objects GC would drop. Does not delete.
    pub async fn gc_dry_run_count(&self) -> Result<usize, StoreError> {
        let listed = self.list_objects()?;
        let mut n = 0usize;
        for (ns, hash) in listed {
            let meta = match self.read_meta(&ns, &hash) {
                Ok(m) => m,
                Err(_) => continue,
            };
            if meta.refs > 0 || !meta.pins.is_empty() || meta.backup_retained {
                continue;
            }
            n += 1;
        }
        Ok(n)
    }

    /// Delete objects with zero refs, no pins, and not backup-retained.
    /// Live store files cannot reach the backup directory.
    pub async fn gc(&self) -> Result<usize, StoreError> {
        let listed = self.list_objects()?;
        let mut removed = 0usize;
        for (ns, hash) in listed {
            let meta = match self.read_meta(&ns, &hash) {
                Ok(m) => m,
                Err(_) => continue,
            };
            if meta.refs > 0 || !meta.pins.is_empty() || meta.backup_retained {
                continue;
            }
            let obj = ObjectRef {
                namespace: ns,
                ciphertext_blake3: hash,
                bao_root: [0u8; 32],
                manifest_blake3: [0u8; 32],
                len: 0,
            };
            self.remove(&obj).await;
            removed += 1;
        }
        Ok(removed)
    }

    /// Verify every envelope. Fail closed on the first unrecoverable object.
    pub async fn verify_all(&self) -> Result<usize, StoreError> {
        let listed = self.list_objects()?;
        let mut n = 0usize;
        for (ns, hash) in listed {
            let path = self.object_path(&ns, &hash);
            let bytes = fs::read(&path)?;
            verify_envelope(&bytes)?;
            n += 1;
        }
        Ok(n)
    }

    /// Scrub every object. Fail closed on unrecoverable damage.
    pub async fn scrub_all(&self) -> Result<usize, StoreError> {
        let listed = self.list_objects()?;
        let mut n = 0usize;
        for (ns, hash) in listed {
            let path = self.object_path(&ns, &hash);
            let bytes = fs::read(&path)?;
            crate::scrub_envelope(&bytes)?;
            n += 1;
        }
        Ok(n)
    }

    fn list_objects(&self) -> Result<Vec<(String, [u8; 32])>, StoreError> {
        let mut out = Vec::new();
        let root = &self.inner.root;
        if !root.exists() {
            return Ok(out);
        }
        for ns_ent in fs::read_dir(root)? {
            let ns_ent = ns_ent?;
            if !ns_ent.file_type()?.is_dir() {
                continue;
            }
            let ns = ns_ent.file_name().to_string_lossy().into_owned();
            let objects = ns_ent.path().join("objects");
            if !objects.is_dir() {
                continue;
            }
            for prefix_ent in fs::read_dir(&objects)? {
                let prefix_ent = prefix_ent?;
                if !prefix_ent.file_type()?.is_dir() {
                    continue;
                }
                for obj_ent in fs::read_dir(prefix_ent.path())? {
                    let obj_ent = obj_ent?;
                    if !obj_ent.file_type()?.is_file() {
                        continue;
                    }
                    let name = obj_ent.file_name();
                    let name = name.to_string_lossy();
                    if name.starts_with('.') || name.ends_with(".meta") || name.ends_with(".tmp") {
                        continue;
                    }
                    match crate::hex_decode_32(&name) {
                        Ok(hash) => out.push((ns.clone(), hash)),
                        Err(_) => continue,
                    }
                }
            }
        }
        Ok(out)
    }
}

impl SealedStore for DurableStore {
    fn put_sealed(
        &self,
        sealed: SealedObject,
        namespace: String,
    ) -> impl Future<Output = Result<ObjectRef, StoreError>> + Send {
        DurableStore::put_sealed(self, sealed, namespace)
    }

    fn get_sealed(
        &self,
        obj: &ObjectRef,
    ) -> impl Future<Output = Result<SealedObject, StoreError>> + Send {
        DurableStore::get_sealed(self, obj)
    }

    fn remove(&self, obj: &ObjectRef) -> impl Future<Output = ()> + Send {
        DurableStore::remove(self, obj)
    }

    fn pin(
        &self,
        obj: &ObjectRef,
        owner: &str,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        DurableStore::pin(self, obj, owner)
    }

    fn unpin(
        &self,
        obj: &ObjectRef,
        owner: &str,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        DurableStore::unpin(self, obj, owner)
    }
}

/// Write `data` to `path` with fsync of the file then fsync of the directory.
fn durable_replace(path: &Path, data: &[u8]) -> Result<(), StoreError> {
    let dir = path
        .parent()
        .ok_or_else(|| StoreError::Io("object path has no directory".into()))?;
    fs::create_dir_all(dir)?;
    fsync_dir(dir)?;
    let tmp = dir.join(format!(
        ".{}.tmp",
        path.file_name().unwrap_or_default().to_string_lossy()
    ));
    {
        let mut f = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    fsync_dir(dir)?;
    Ok(())
}

fn fsync_dir(path: &Path) -> Result<(), StoreError> {
    let dir = File::open(path)?;
    dir.sync_all()?;
    Ok(())
}

#[allow(dead_code)]
fn _read_file(path: &Path) -> Result<Vec<u8>, StoreError> {
    let mut f = File::open(path)?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf)?;
    Ok(buf)
}
