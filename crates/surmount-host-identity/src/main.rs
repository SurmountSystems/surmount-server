//! Operator CLI for per-host DNS-01 TLS and DKIM identity.
//! Never prints private key material.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use surmount_host_identity::{
    EX_CONFIG, HostIdentityConfig, IdentityError, NodeId, cli_generate_publisher,
    generate_host_identity, looks_like_private_key_material, peer_public_bundle, persist_identity,
};

#[derive(Debug, Parser)]
#[command(
    name = "surmount-host-identity",
    about = "Per-host DNS-01 TLS certificates and DKIM selectors",
    long_about = "Generate TLS, ACME, and DKIM material on this machine.\n\
Private keys stay on this host. Peer export is public certificates and DKIM TXT only."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Generate this host's TLS, ACME, and DKIM keys. Writes host-local paths.
    Generate {
        #[arg(long)]
        node: String,
        #[arg(long = "secrets-root")]
        secrets_root: PathBuf,
    },
    /// Print the public peer bundle for this host. Never loads private keys.
    #[command(name = "export-public")]
    ExportPublic {
        #[arg(long)]
        node: String,
        #[arg(long = "secrets-root")]
        secrets_root: PathBuf,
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

fn emit_error(err: &IdentityError) {
    let text = format!("surmount-host-identity: {err}");
    if looks_like_private_key_material(&text) {
        eprintln!("surmount-host-identity: error (details omitted; private material)");
        return;
    }
    eprintln!("{text}");
}

fn run(cli: Cli) -> Result<(), IdentityError> {
    match cli.command {
        Commands::Generate { node, secrets_root } => {
            let cfg = load_config(&node, secrets_root)?;
            let mut publisher = cli_generate_publisher(cfg.node);
            let identity = generate_host_identity(&cfg, &mut publisher)?;
            persist_identity(&cfg, &identity)?;
            print_public_bundle(&identity.public)
        }
        Commands::ExportPublic { node, secrets_root } => {
            let cfg = load_config(&node, secrets_root)?;
            let path = cfg.tls_dir().join("public.json");
            let bytes = std::fs::read(&path).map_err(|e| IdentityError::Io {
                path: Some(path.clone()),
                detail: e.to_string(),
            })?;
            let public: surmount_host_identity::HostPublicIdentity = serde_json::from_slice(&bytes)
                .map_err(|e| IdentityError::Io {
                    path: Some(path),
                    detail: format!("public identity json: {e}"),
                })?;
            if public.node != cfg.node {
                return Err(IdentityError::forbidden(
                    "public.json node does not match --node",
                ));
            }
            print_public_bundle(&public)
        }
    }
}

fn load_config(node: &str, secrets_root: PathBuf) -> Result<HostIdentityConfig, IdentityError> {
    let node = NodeId::parse(node)?;
    let cfg = HostIdentityConfig::for_node(node, secrets_root);
    cfg.check()?;
    Ok(cfg)
}

fn print_public_bundle(
    public: &surmount_host_identity::HostPublicIdentity,
) -> Result<(), IdentityError> {
    let bundle = peer_public_bundle(public)?;
    let json = serde_json::to_string_pretty(&bundle).map_err(|e| IdentityError::Io {
        path: None,
        detail: format!("peer bundle json: {e}"),
    })?;
    if looks_like_private_key_material(&json) {
        return Err(IdentityError::forbidden(
            "refusing to print peer bundle that looks like private key material",
        ));
    }
    println!("{json}");
    Ok(())
}

#[allow(dead_code)]
fn unused_ex_config_marker() -> i32 {
    EX_CONFIG
}
