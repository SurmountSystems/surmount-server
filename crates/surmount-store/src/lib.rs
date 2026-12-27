//! PostgreSQL 18 HaStore (Heartwood T2 / Arti L2-2D).
//!
//! Isolated dest crate until L2-REG enrolls the workspace member. Private
//! keys never live in rows. No Python. No Patroni.

pub mod error;
pub mod ha_store;
pub mod migrate;
pub mod pool;
pub mod python_scan;
pub mod tls;
pub mod types;

pub use error::{Result, StoreError};
pub use ha_store::PgHaStore;
pub use migrate::{
    Migration, apply_crate_migrations, apply_migrations, crate_migrations_dir,
    verify_counts_and_digests,
};
pub use pool::{PgPool, connect, map_fence_err};
pub use types::{
    Epoch, FenceToken, HaPhase, HaStatusSnapshot, HaStore, NodeId, ProbeSample, ServiceHaStatus,
    SlotColor, StoreConfig, SyncPosition,
};
