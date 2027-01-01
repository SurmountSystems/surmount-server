use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::Arc;

use tokio::sync::Mutex;

use crate::object_store::{ObjectStore, SealedStore, slice_range};
use crate::{
    BACKUP_ZSTD_LEVEL, HostPublic, HostSecret, LIVE_ZSTD_LEVEL, MAX_IN_MEMORY_OBJECT, ObjectMeta,
    SealedObject, StoreError, encode_with_level,
};

/// Object kinds bound into the envelope AAD.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ObjectKind {
    Blob = 0,
    Git = 1,
    Mail = 2,
    Splora = 3,
    Vaultwarden = 4,
    Backup = 5,
}

impl ObjectKind {
    pub fn as_u8(self) -> u8 {
        self as u8
    }

    pub fn from_u8(v: u8) -> Result<Self, StoreError> {
        match v {
            0 => Ok(Self::Blob),
            1 => Ok(Self::Git),
            2 => Ok(Self::Mail),
            3 => Ok(Self::Splora),
            4 => Ok(Self::Vaultwarden),
            5 => Ok(Self::Backup),
            _ => Err(StoreError::Envelope(format!("unknown object kind {v}"))),
        }
    }

    pub fn from_name(name: &str) -> Result<Self, StoreError> {
        match name {
            "blob" | "heartwood" => Ok(Self::Blob),
            "git" | "gitbolt" => Ok(Self::Git),
            "mail" => Ok(Self::Mail),
            "splora" => Ok(Self::Splora),
            "vaultwarden" => Ok(Self::Vaultwarden),
            "backup" => Ok(Self::Backup),
            _ => Err(StoreError::Envelope(format!("unknown object kind {name}"))),
        }
    }

    pub fn as_name(self) -> &'static str {
        match self {
            Self::Blob => "blob",
            Self::Git => "git",
            Self::Mail => "mail",
            Self::Splora => "splora",
            Self::Vaultwarden => "vaultwarden",
            Self::Backup => "backup",
        }
    }
}

/// Content-addressed object handle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectRef {
    pub namespace: String,
    pub ciphertext_blake3: [u8; 32],
    pub bao_root: [u8; 32],
    pub manifest_blake3: [u8; 32],
    pub len: u64,
}

/// Put request (Heartwood T1 ObjectStore).
#[derive(Clone, Debug)]
pub struct PutObject {
    pub namespace: String,
    pub kind: ObjectKind,
    pub payload: Vec<u8>,
    pub writer_host: String,
    pub epoch: u64,
    pub unix_user: String,
}

/// Replication mode. Normal requires both hosts to fsync before put returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplicationMode {
    Normal,
    Degraded,
}

#[derive(Clone)]
struct Stored {
    sealed: SealedObject,
    namespace: String,
    refs: u32,
    pinned: HashSet<String>,
    backup_retained: bool,
}

struct MemoryInner {
    objects: HashMap<[u8; 32], Stored>,
    fail_put: bool,
    fsyncs: u64,
    last_put_bytes: Vec<Vec<u8>>,
}

/// In-memory ObjectStore used by spec 3.6 tests and CarbonadoNode.
#[derive(Clone)]
pub struct MemoryStore {
    inner: Arc<Mutex<MemoryInner>>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(MemoryInner {
                objects: HashMap::new(),
                fail_put: false,
                fsyncs: 0,
                last_put_bytes: Vec::new(),
            })),
        }
    }

    /// Peer that refuses to fsync. Normal-mode put must fail closed.
    pub fn failing_puts() -> Self {
        Self {
            inner: Arc::new(Mutex::new(MemoryInner {
                objects: HashMap::new(),
                fail_put: true,
                fsyncs: 0,
                last_put_bytes: Vec::new(),
            })),
        }
    }

    pub async fn fsync_count(&self) -> u64 {
        self.inner.lock().await.fsyncs
    }

    pub async fn len(&self) -> usize {
        self.inner.lock().await.objects.len()
    }

    pub async fn contains(&self, obj: &ObjectRef) -> bool {
        self.inner
            .lock()
            .await
            .objects
            .contains_key(&obj.ciphertext_blake3)
    }

    pub async fn last_put_bytes(&self) -> Vec<Vec<u8>> {
        self.inner.lock().await.last_put_bytes.clone()
    }

    pub async fn put_sealed(
        &self,
        sealed: SealedObject,
        namespace: String,
    ) -> Result<ObjectRef, StoreError> {
        let mut inner = self.inner.lock().await;
        if inner.fail_put {
            return Err(StoreError::PeerAckRequired);
        }
        let obj = ObjectRef {
            namespace: namespace.clone(),
            ciphertext_blake3: sealed.ciphertext_blake3,
            bao_root: sealed.bao_root,
            manifest_blake3: blake3::hash(&sealed.bytes).into(),
            len: sealed.bytes.len() as u64,
        };
        inner.last_put_bytes.push(sealed.bytes.clone());
        inner.objects.insert(
            sealed.ciphertext_blake3,
            Stored {
                sealed,
                namespace,
                refs: 1,
                pinned: HashSet::new(),
                backup_retained: false,
            },
        );
        inner.fsyncs += 1;
        Ok(obj)
    }

    pub async fn get_sealed(&self, obj: &ObjectRef) -> Result<SealedObject, StoreError> {
        let inner = self.inner.lock().await;
        inner
            .objects
            .get(&obj.ciphertext_blake3)
            .map(|s| s.sealed.clone())
            .ok_or(StoreError::NotFound)
    }

    pub async fn unref(&self, obj: &ObjectRef) -> Result<(), StoreError> {
        let mut inner = self.inner.lock().await;
        let stored = inner
            .objects
            .get_mut(&obj.ciphertext_blake3)
            .ok_or(StoreError::NotFound)?;
        stored.refs = stored.refs.saturating_sub(1);
        Ok(())
    }

    pub async fn pin(&self, obj: &ObjectRef, pin: impl Into<String>) -> Result<(), StoreError> {
        let mut inner = self.inner.lock().await;
        let stored = inner
            .objects
            .get_mut(&obj.ciphertext_blake3)
            .ok_or(StoreError::NotFound)?;
        stored.pinned.insert(pin.into());
        Ok(())
    }

    pub async fn unpin(&self, obj: &ObjectRef, pin: impl Into<String>) -> Result<(), StoreError> {
        let mut inner = self.inner.lock().await;
        let stored = inner
            .objects
            .get_mut(&obj.ciphertext_blake3)
            .ok_or(StoreError::NotFound)?;
        stored.pinned.remove(&pin.into());
        Ok(())
    }

    pub async fn get_range(
        &self,
        obj: &ObjectRef,
        recipient: &HostSecret,
        offset: u64,
        len: u64,
    ) -> Result<Vec<u8>, StoreError> {
        let sealed = self.get_sealed(obj).await?;
        let plain = crate::decode(&sealed, recipient)?;
        slice_range(&plain, offset, len)
    }

    pub async fn retain_backup(&self, obj: &ObjectRef) -> Result<(), StoreError> {
        let mut inner = self.inner.lock().await;
        let stored = inner
            .objects
            .get_mut(&obj.ciphertext_blake3)
            .ok_or(StoreError::NotFound)?;
        stored.backup_retained = true;
        Ok(())
    }

    pub async fn gc(&self) -> usize {
        let mut inner = self.inner.lock().await;
        let before = inner.objects.len();
        inner
            .objects
            .retain(|_, s| s.refs > 0 || !s.pinned.is_empty() || s.backup_retained);
        before - inner.objects.len()
    }

    pub async fn remove(&self, obj: &ObjectRef) {
        self.inner
            .lock()
            .await
            .objects
            .remove(&obj.ciphertext_blake3);
    }
}

impl Default for MemoryStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SealedStore for MemoryStore {
    fn put_sealed(
        &self,
        sealed: SealedObject,
        namespace: String,
    ) -> impl Future<Output = Result<ObjectRef, StoreError>> + Send {
        MemoryStore::put_sealed(self, sealed, namespace)
    }

    fn get_sealed(
        &self,
        obj: &ObjectRef,
    ) -> impl Future<Output = Result<SealedObject, StoreError>> + Send {
        MemoryStore::get_sealed(self, obj)
    }

    fn remove(&self, obj: &ObjectRef) -> impl Future<Output = ()> + Send {
        MemoryStore::remove(self, obj)
    }

    fn pin(
        &self,
        obj: &ObjectRef,
        owner: &str,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        MemoryStore::pin(self, obj, owner)
    }

    fn unpin(
        &self,
        obj: &ObjectRef,
        owner: &str,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        MemoryStore::unpin(self, obj, owner)
    }
}

/// Two-host Carbonado node: local plus peer, per-object keys sealed to each
/// host public key. Host private keys stay in this process. CLI and daemon
/// use [`crate::DurableStore`]; spec 3.6 tests keep [`MemoryStore`].
pub struct CarbonadoNode<S: SealedStore = MemoryStore> {
    local: S,
    peer: S,
    mode: ReplicationMode,
    writer: HostSecret,
    recipients: Vec<HostPublic>,
    zstd_level: i32,
}

impl<S: SealedStore> CarbonadoNode<S> {
    pub fn normal(local: S, peer: S, writer: HostSecret, recipients: Vec<HostPublic>) -> Self {
        Self {
            local,
            peer,
            mode: ReplicationMode::Normal,
            writer,
            recipients,
            zstd_level: LIVE_ZSTD_LEVEL,
        }
    }

    pub fn backup(local: S, peer: S, writer: HostSecret, recipients: Vec<HostPublic>) -> Self {
        Self {
            local,
            peer,
            mode: ReplicationMode::Normal,
            writer,
            recipients,
            zstd_level: BACKUP_ZSTD_LEVEL,
        }
    }

    pub fn with_zstd_level(mut self, level: i32) -> Self {
        self.zstd_level = level;
        self
    }

    pub fn local_store(&self) -> &S {
        &self.local
    }

    pub fn peer_store(&self) -> &S {
        &self.peer
    }

    pub fn writer_public(&self) -> HostPublic {
        self.writer.public()
    }

    pub fn writer(&self) -> &HostSecret {
        &self.writer
    }

    pub async fn put(&self, req: PutObject) -> Result<ObjectRef, StoreError> {
        check_namespace_acl(&req)?;
        if req.payload.len() > MAX_IN_MEMORY_OBJECT {
            return Err(StoreError::TooLarge(req.payload.len()));
        }
        let meta = ObjectMeta {
            namespace: req.namespace.clone(),
            kind: req.kind,
            writer_host: req.writer_host.clone(),
            epoch: req.epoch,
        };
        let sealed = encode_with_level(
            &req.payload,
            &self.recipients,
            &self.writer,
            &meta,
            self.zstd_level,
        )?;
        replicate(&sealed, &self.local, &self.peer, self.mode, &req.namespace).await
    }

    pub async fn get(
        &self,
        obj: &ObjectRef,
        recipient: &HostSecret,
    ) -> Result<Vec<u8>, StoreError> {
        let sealed = match self.local.get_sealed(obj).await {
            Ok(s) => s,
            Err(StoreError::NotFound) => self.peer.get_sealed(obj).await?,
            Err(e) => return Err(e),
        };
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

    pub async fn rewrap(
        &self,
        obj: &ObjectRef,
        recipient: &HostSecret,
        new_recipients: &[HostPublic],
    ) -> Result<ObjectRef, StoreError> {
        let plain = self.get(obj, recipient).await?;
        let sealed = self.local.get_sealed(obj).await?;
        let parsed_ns = obj.namespace.clone();
        let meta = ObjectMeta {
            namespace: parsed_ns.clone(),
            kind: ObjectKind::Blob,
            writer_host: self.writer.public().host.clone(),
            epoch: 1,
        };
        let _ = sealed;
        let new_sealed =
            encode_with_level(&plain, new_recipients, &self.writer, &meta, self.zstd_level)?;
        replicate(&new_sealed, &self.local, &self.peer, self.mode, &parsed_ns).await
    }
}

impl<S: SealedStore> ObjectStore for CarbonadoNode<S> {
    fn put(&self, req: PutObject) -> impl Future<Output = Result<ObjectRef, StoreError>> + Send {
        CarbonadoNode::put(self, req)
    }

    fn get(&self, obj: &ObjectRef) -> impl Future<Output = Result<Vec<u8>, StoreError>> + Send {
        CarbonadoNode::get(self, obj, &self.writer)
    }

    fn get_range(
        &self,
        obj: &ObjectRef,
        offset: u64,
        len: u64,
    ) -> impl Future<Output = Result<Vec<u8>, StoreError>> + Send {
        CarbonadoNode::get_range(self, obj, &self.writer, offset, len)
    }

    fn pin(
        &self,
        obj: &ObjectRef,
        owner: &str,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        SealedStore::pin(&self.local, obj, owner)
    }

    fn unpin(
        &self,
        obj: &ObjectRef,
        owner: &str,
    ) -> impl Future<Output = Result<(), StoreError>> + Send {
        SealedStore::unpin(&self.local, obj, owner)
    }
}

/// Replicate a sealed object to local and peer. Normal mode requires both fsyncs.
pub async fn replicate<S: SealedStore>(
    sealed: &SealedObject,
    local: &S,
    peer: &S,
    mode: ReplicationMode,
    namespace: &str,
) -> Result<ObjectRef, StoreError> {
    let obj = local
        .put_sealed(sealed.clone(), namespace.to_string())
        .await?;
    match peer.put_sealed(sealed.clone(), namespace.to_string()).await {
        Ok(_) => Ok(obj),
        Err(e) => {
            local.remove(&obj).await;
            if mode == ReplicationMode::Normal {
                Err(StoreError::PeerAckRequired)
            } else {
                Err(e)
            }
        }
    }
}

pub fn check_namespace_acl(req: &PutObject) -> Result<(), StoreError> {
    let allowed = match req.namespace.as_str() {
        "mail" => {
            req.kind == ObjectKind::Mail
                && matches!(req.unix_user.as_str(), "mail" | "stalwart" | "root")
        }
        "vaultwarden" => {
            req.kind == ObjectKind::Vaultwarden
                && matches!(req.unix_user.as_str(), "vaultwarden" | "root")
        }
        "splora" => {
            req.kind == ObjectKind::Splora && matches!(req.unix_user.as_str(), "splora" | "root")
        }
        "heartwood" => {
            req.kind == ObjectKind::Blob
                && matches!(
                    req.unix_user.as_str(),
                    "surmount-carbonado" | "surmount-heartwood" | "root"
                )
        }
        "gitbolt" => {
            req.kind == ObjectKind::Git
                && matches!(
                    req.unix_user.as_str(),
                    "surmount-carbonado" | "surmount-git-bolt" | "root"
                )
        }
        "git" => req.kind == ObjectKind::Git,
        "backup" => req.kind == ObjectKind::Backup,
        _ => false,
    };
    let host_ok = matches!(req.writer_host.as_str(), "surmount-1" | "surmount-2");
    if allowed && host_ok {
        Ok(())
    } else {
        Err(StoreError::NamespaceAclDenied {
            namespace: req.namespace.clone(),
            writer_host: req.writer_host.clone(),
            unix_user: req.unix_user.clone(),
        })
    }
}
