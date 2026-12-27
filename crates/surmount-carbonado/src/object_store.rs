//! Heartwood T1 ObjectStore plus the sealed backend used by both stores.

use std::future::Future;

use crate::{ObjectRef, PutObject, SealedObject, StoreError};

/// Heartwood T1 object store. `put`/`get` are plaintext; backends persist
/// SURMOUNT-COBJ1 envelopes. Durable implementations fsync the object file
/// then its directory before `put` returns.
pub trait ObjectStore: Send + Sync {
    fn put(&self, req: PutObject) -> impl Future<Output = Result<ObjectRef, StoreError>> + Send;
    fn get(&self, obj: &ObjectRef) -> impl Future<Output = Result<Vec<u8>, StoreError>> + Send;
    fn get_range(
        &self,
        obj: &ObjectRef,
        offset: u64,
        len: u64,
    ) -> impl Future<Output = Result<Vec<u8>, StoreError>> + Send;
    fn pin(
        &self,
        obj: &ObjectRef,
        owner: &str,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    fn unpin(
        &self,
        obj: &ObjectRef,
        owner: &str,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
}

/// Sealed-envelope backend. [`crate::MemoryStore`] and [`crate::DurableStore`]
/// both implement this so [`crate::CarbonadoNode`] can replicate.
pub trait SealedStore: Clone + Send + Sync {
    fn put_sealed(
        &self,
        sealed: SealedObject,
        namespace: String,
    ) -> impl Future<Output = Result<ObjectRef, StoreError>> + Send;
    fn get_sealed(
        &self,
        obj: &ObjectRef,
    ) -> impl Future<Output = Result<SealedObject, StoreError>> + Send;
    fn remove(&self, obj: &ObjectRef) -> impl Future<Output = ()> + Send;
    fn pin(
        &self,
        obj: &ObjectRef,
        owner: &str,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    fn unpin(
        &self,
        obj: &ObjectRef,
        owner: &str,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
}

/// Slice plaintext after a full decode. Empty if `offset` is past the end.
pub fn slice_range(data: &[u8], offset: u64, len: u64) -> Result<Vec<u8>, StoreError> {
    let start = usize::try_from(offset).map_err(|_| StoreError::TooLarge(usize::MAX))?;
    if start > data.len() {
        return Ok(Vec::new());
    }
    let want = usize::try_from(len).unwrap_or(usize::MAX);
    let end = start.saturating_add(want).min(data.len());
    Ok(data[start..end].to_vec())
}
