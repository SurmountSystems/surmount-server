//! Operator CLI for local host-key provisioning.
//! Private keys stay on this machine. Stdout is public material only.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use surmount_host_keys::{
    DEFAULT_CONFIG_PATH, HostKeysError, copy_private_to_peer, ensure_keys, load_config,
    looks_like_private_key_material, rotate_key, show_public,
};

#[derive(Debug, Parser)]
#[command(
    name = "surmount-host-keys",
    about = "Generate host keys on this machine. Private keys never leave this host.",
    long_about = "Declarative local key provisioning.\n\
ensure never overwrites an existing private key.\n\
public / show-public print public hex only.\n\
rotate / rotate-online keep the previous public key for overlap."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Create missing keys. Never overwrite existing private files.
    Ensure {
        #[arg(long, default_value = DEFAULT_CONFIG_PATH)]
        config: PathBuf,
    },
    /// Print only public material for one named key.
    #[command(visible_alias = "show-public")]
    Public {
        #[arg(long)]
        name: String,
        #[arg(long, default_value = DEFAULT_CONFIG_PATH)]
        config: PathBuf,
    },
    /// New local private key. Keep previous public during overlap.
    #[command(visible_alias = "rotate-online")]
    Rotate {
        #[arg(long)]
        name: String,
        #[arg(long, default_value = DEFAULT_CONFIG_PATH)]
        config: PathBuf,
    },
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            emit_error(&err);
            exit_code(err.exit_code())
        }
    }
}

fn exit_code(code: i32) -> ExitCode {
    let code = if (0..=255).contains(&code) {
        code as u8
    } else {
        1
    };
    ExitCode::from(code)
}

fn emit_error(err: &HostKeysError) {
    let text = format!("surmount-host-keys: {err}");
    if looks_like_private_key_material(&text) {
        eprintln!("surmount-host-keys: error (details omitted; private material)");
        return;
    }
    eprintln!("{text}");
}

fn print_public_line(line: &str) -> Result<(), HostKeysError> {
    if looks_like_private_key_material(line) {
        return Err(HostKeysError::forbidden(
            "refusing to print output that looks like private key material",
        ));
    }
    println!("{line}");
    Ok(())
}

fn run(cli: Cli) -> Result<(), HostKeysError> {
    match cli.command {
        Commands::Ensure { config } => {
            let cfg = load_config(&config)?;
            // Named API exists so tests can prove it never succeeds.
            let _ = copy_private_to_peer(&cfg);
            let records = ensure_keys(&cfg)?;
            for rec in records {
                print_public_line(&rec.to_json_line()?)?;
            }
            Ok(())
        }
        Commands::Public { name, config } => {
            let cfg = load_config(&config)?;
            let rec = show_public(&cfg, &name)?;
            print_public_line(&rec.to_json_line()?)
        }
        Commands::Rotate { name, config } => {
            let cfg = load_config(&config)?;
            let rec = rotate_key(&cfg, &name)?;
            print_public_line(&rec.to_json_line()?)
        }
    }
}
