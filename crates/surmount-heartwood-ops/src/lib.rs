//! Heartwood host ops: per-host keys, transport policy, and seed helpers.
//!
//! Commands: `init-key`, `check-key-file`, `import-sqlite`, `rebuild-metadata`,
//! `restore`. rustls/mTLS stays in the Heartwood fork. This crate does not
//! copy per-host Radicle keys and does not invoke Python.

pub mod commands;
pub mod error;
pub mod hexutil;
pub mod keys;
pub mod policy;

pub use commands::{
    DEFAULT_STORAGE, ImportReport, RebuildReport, RestoreReport, import_sqlite, rebuild_metadata,
    restore,
};
pub use error::OpsError;
pub use keys::{
    CheckKeyFileResult, DEFAULT_RADICLE_KEY_PATH, InitKeyResult, KEY_FILE_MODE, check_key_file,
    copy_key_between_hosts, init_key,
};
pub use policy::{
    LEGACY_PROTOCOL_VERSION, PeerAuth, REQUIRED_ALPN, RepoRecord, SECURE_PROTOCOL_VERSION,
    SeedObject, TransportPolicy, Visibility, accept_transport, control_socket_target_allowed,
    inventory_for, object_for, outbound_via_socks, private_seeding_permitted,
    refuse_direct_outbound,
};

use std::path::PathBuf;

use clap::{Parser, Subcommand};

const ABOUT: &str = "Heartwood host ops: per-host Radicle keys, transport policy, and seed helpers";

#[derive(Debug, Parser)]
#[command(name = "surmount-heartwood-ops", version, about = ABOUT)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Generate a per-host Radicle key (OpenSSH Ed25519, mode 0600). Never copies.
    #[command(name = "init-key")]
    InitKey {
        /// Secret file path. Default is this host's Radicle key path.
        #[arg(long, default_value = DEFAULT_RADICLE_KEY_PATH)]
        path: PathBuf,
        /// Overwrite a key already on this host with a newly generated key.
        #[arg(long)]
        force: bool,
        /// Forbidden. Per-host keys are never copied between machines.
        #[arg(long = "from-host")]
        from_host: Option<PathBuf>,
    },
    /// Fail closed unless PATH exists, is readable, and parses as this crate's node secret.
    #[command(name = "check-key-file")]
    CheckKeyFile {
        /// Secret file path. Default is this host's Radicle key path.
        #[arg(long, default_value = DEFAULT_RADICLE_KEY_PATH)]
        path: PathBuf,
    },
    /// One-shot offline SQLite reader. PostgreSQL write is T4.
    #[command(name = "import-sqlite")]
    ImportSqlite {
        #[arg(long)]
        source: PathBuf,
    },
    /// Reconstruct caches, refs, and COB indexes from bare repos under storage/<rid>.
    #[command(name = "rebuild-metadata")]
    RebuildMetadata {
        #[arg(long, default_value = DEFAULT_STORAGE)]
        storage: PathBuf,
    },
    /// Recreate a bare Git repository from a Carbonado manifest id and run git fsck.
    Restore {
        #[arg(long)]
        rid: String,
        #[arg(long)]
        manifest: String,
        #[arg(long)]
        dest: Option<PathBuf>,
    },
}

/// Run the CLI. `args[0]` is argv0.
pub fn run(args: &[String]) -> Result<(), OpsError> {
    let cli = match Cli::try_parse_from(args.iter()) {
        Ok(cli) => cli,
        Err(err) => {
            let kind = err.kind();
            if kind == clap::error::ErrorKind::DisplayHelp
                || kind == clap::error::ErrorKind::DisplayVersion
            {
                let _ = err.print();
                return Ok(());
            }
            return Err(OpsError::Config(err.to_string()));
        }
    };
    match cli.command {
        Commands::InitKey {
            path,
            force,
            from_host,
        } => {
            if from_host.is_some() {
                return Err(OpsError::NeverCopyPerHostKeys);
            }
            let result = init_key(&path, force)?;
            println!("wrote {} mode {KEY_FILE_MODE:04o}", result.path.display());
            println!("public {}", result.public_hex);
            Ok(())
        }
        Commands::CheckKeyFile { path } => {
            let result = check_key_file(&path)?;
            println!("ok {} public {}", result.path.display(), result.public_hex);
            Ok(())
        }
        Commands::ImportSqlite { source } => {
            let report = import_sqlite(&source)?;
            println!(
                "import-sqlite: read {} sqlite files; postgres write not performed",
                report.found.len()
            );
            for name in &report.found {
                println!("  {name}");
            }
            Ok(())
        }
        Commands::RebuildMetadata { storage } => {
            let report = rebuild_metadata(&storage)?;
            println!(
                "rebuild-metadata: reconstructed {} rids, {} refs from {}",
                report.rids.len(),
                report.refs,
                storage.display()
            );
            for rid in &report.rids {
                println!("  {rid}");
            }
            Ok(())
        }
        Commands::Restore {
            rid,
            manifest,
            dest,
        } => {
            let dest = dest.unwrap_or_else(|| PathBuf::from(DEFAULT_STORAGE).join(&rid));
            let report = restore(&rid, &manifest, &dest)?;
            println!(
                "restore: bare repo at {} (rid {}, manifest {}, fsck_ok {})",
                report.dest.display(),
                report.rid,
                report.manifest,
                report.fsck_ok
            );
            Ok(())
        }
    }
}
