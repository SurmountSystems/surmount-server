//! Surmount Carbonado 0.7.2 object store with SURMOUNT-COBJ1 envelopes
//! and two-host replication (carbonado-node 0.1.0 class).
//!
//! Host private keys stay on the host. Only wrapped per-object content keys
//! travel with the ciphertext.

#![forbid(unsafe_code)]

mod config;
mod envelope;
mod error;
mod keys;
mod object_store;
mod store;
mod store_durable;

pub use config::{GeneratedConfig, load_generated_config, load_host_secret};
pub use envelope::{
    BACKUP_ZSTD_LEVEL, ENVELOPE_MAGIC, ENVELOPE_VERSION, FORMAT_C15, LIVE_ZSTD_LEVEL,
    MAX_IN_MEMORY_OBJECT, ObjectMeta, SealedObject, decode, decode_bytes, decode_existing_v2,
    encode, encode_with_level, nick_one_fec_data_leaf, scrub_envelope, verify_envelope,
};
pub use error::StoreError;
pub use keys::{
    HostPublic, HostSecret, MLKEM768_DK_LEN, MLKEM768_EK_LEN, hex_decode, hex_decode_32, hex_encode,
};
pub use object_store::{ObjectStore, SealedStore, slice_range};
pub use store::{
    CarbonadoNode, MemoryStore, ObjectKind, ObjectRef, PutObject, ReplicationMode,
    check_namespace_acl, replicate,
};
pub use store_durable::DurableStore;

#[cfg(test)]
mod tests_spec_3_6;
