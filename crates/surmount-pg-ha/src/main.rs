//! Operator CLI for PostgreSQL 18 HA. Never prints private key material.

use std::process::ExitCode;

use clap::Parser;
use surmount_pg_ha::cli::Cli;

fn main() -> ExitCode {
    surmount_pg_ha::cli::run(Cli::parse())
}
