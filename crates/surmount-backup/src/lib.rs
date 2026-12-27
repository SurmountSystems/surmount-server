//! Unified PITR backups. No Python. Independent of replication.

pub mod carbonado_blob;
pub mod chunks;
pub mod cli;
pub mod error;
pub mod io;
pub mod paths;
pub mod pitr;
pub mod postgres;
pub mod run;
pub mod wal;

pub use error::{Error, Result};
pub use paths::{
    ALIAS_TO_HISTORICAL, ARCHIVE_COMMAND, ARCHIVE_COMMAND_ARGS, HISTORICAL_STALWART_PARENT,
};

pub fn run<I: IntoIterator<Item = String>>(args: I) -> Result<()> {
    let cmd = cli::parse_args(args)?;
    cli::run_command(cmd)
}
