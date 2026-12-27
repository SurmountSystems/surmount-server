//! PostgreSQL 18 HA failover and fencing controller.
//! No Patroni. No Python. Dest tests use real PostgreSQL 18.

pub mod cli;
pub mod config;
pub mod controller;
pub mod epoch;
pub mod error;
pub mod fence;
pub mod forward;
pub mod interlink;
pub mod lease;
pub mod migrate;
pub mod node;
pub mod postgres_bin;
pub mod postgres_ctl;
pub mod promote;
pub mod python_scan;
pub mod rejoin;
pub mod replication;
pub mod signed;
pub mod state;
pub mod switchover;
pub mod watchdog;

pub use config::{HaConfig, HaTimings};
pub use error::{EX_CONFIG, Error, Result};
pub use node::{NodeName, Role};
pub use postgres_bin::PostgresBin;
pub use postgres_ctl::PgNode;
pub use state::ClusterState;
