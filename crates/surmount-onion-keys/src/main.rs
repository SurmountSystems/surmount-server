//! Operator CLI for per-host onion identity and signed directory publication.
//! Never prints private key material.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use surmount_onion_keys::supervise::{self, SuperviseStatus};
use surmount_onion_keys::types::{
    ClientAuthConfig, DirectoryConfig, IdentityMode, KeyError, PublicIdentity, PublicIdentitySet,
    QuorumCertificate, ServiceKeyConfig, SignedEnvelope, looks_like_private_key_material,
};
use surmount_onion_keys::{client_auth, directory, identity, migrate};

#[derive(Debug, Parser)]
#[command(
    name = "surmount-onion-keys",
    about = "Per-host Arti onion identity lifecycle and signed directory publication",
    long_about = "Generate, verify, migrate, and publish per-host onion identities.\n\
Private keys stay on this machine. Missing expected identities exit 78.\n\
Never prints private key material."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// First-time generation. Requires identity.mode = bootstrap and no identity yet.
    Init {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        service: Option<String>,
    },
    /// Verify an existing identity. Never generates.
    Verify {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        service: Option<String>,
    },
    /// Verify, then exec Arti in this process (systemd ExecStart).
    Run {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        service: Option<String>,
    },
    /// Same-host migration after the old shared daemon has stopped.
    Migrate {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        service: Option<String>,
    },
    /// Alias of migrate (spec command name).
    #[command(name = "migrate-local")]
    MigrateLocal {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        service: Option<String>,
    },
    /// Publish this node's signed public directory.
    Publish {
        #[arg(long)]
        config: PathBuf,
    },
    /// Verify peer envelopes and atomically write the combined directory.
    Merge {
        #[arg(long)]
        config: PathBuf,
    },
    /// Generate a restricted-discovery client key on this host only.
    #[command(name = "client-init")]
    ClientInit {
        #[arg(long)]
        config: PathBuf,
    },
    /// Verify a restricted-discovery client key. Never generates.
    #[command(name = "client-verify")]
    ClientVerify {
        #[arg(long)]
        config: PathBuf,
    },
    /// Explicit rotation only. Requires --confirm-old-onion.
    Rotate {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        service: String,
        #[arg(long = "confirm-old-onion")]
        confirm_old_onion: String,
    },
    /// Public identity status (replaces the scaffold status script).
    Status {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        service: Option<String>,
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

fn emit_error(err: &KeyError) {
    let text = format!("surmount-onion-keys: {err}");
    if looks_like_private_key_material(&text) {
        eprintln!("surmount-onion-keys: error (details omitted; private material)");
        return;
    }
    eprintln!("{text}");
}

fn run(cli: Cli) -> Result<(), KeyError> {
    match cli.command {
        Commands::Init { config, service } => {
            let cfg = load_service(&config, service.as_deref())?;
            if cfg.identity.mode != IdentityMode::Bootstrap {
                return Err(KeyError::ConfigMissing {
                    path: Some(config),
                    detail: "init requires identity.mode = bootstrap".to_string(),
                });
            }
            print_public_identity(&identity::ensure_identity(&cfg)?)
        }
        Commands::Verify { config, service } => {
            let cfg = load_service(&config, service.as_deref())?;
            print_public_identity(&identity::verify_identity(&cfg)?)
        }
        Commands::Run { config, service } => {
            let cfg = load_service(&config, service.as_deref())?;
            match supervise::run_exec_start(&cfg)? {}
        }
        Commands::Migrate { config, service } | Commands::MigrateLocal { config, service } => {
            let cfg = load_service(&config, service.as_deref())?;
            print_public_identity(&migrate::migrate_local(&cfg)?)
        }
        Commands::Publish { config } => {
            let dir = DirectoryConfig::from_json_path(&config)?;
            let set = PublicIdentitySet::new(dir.node);
            let env = directory::publish_node(&dir, &set)?;
            print_envelope_public(&env)
        }
        Commands::Merge { config } => {
            let dir = DirectoryConfig::from_json_path(&config)?;
            let incoming = load_incoming_envelopes(&dir)?;
            let cert = load_certificate(&dir)?;
            let bundle = directory::merge_directory(&dir, &incoming, &cert)?;
            print_json(&bundle)
        }
        Commands::ClientInit { config } => {
            let cfg = ClientAuthConfig::from_json_path(&config)?;
            let key = client_auth::client_init(&cfg)?;
            print_json(&key)
        }
        Commands::ClientVerify { config } => {
            let cfg = ClientAuthConfig::from_json_path(&config)?;
            let key = client_auth::client_verify(&cfg)?;
            print_json(&key)
        }
        Commands::Rotate {
            config,
            service,
            confirm_old_onion,
        } => {
            let cfg = load_service(&config, Some(&service))?;
            rotate(&cfg, &confirm_old_onion)
        }
        Commands::Status { config, service } => {
            let cfg = load_service(&config, service.as_deref())?;
            let status = supervise::status_report(&cfg)?;
            print_status(&status)
        }
    }
}

fn load_service(path: &Path, service: Option<&str>) -> Result<ServiceKeyConfig, KeyError> {
    let mut cfg = ServiceKeyConfig::from_json_path(path)?;
    if let Some(name) = service {
        if cfg.service.trim().is_empty() {
            cfg.service = name.to_string();
            if cfg.nickname.is_empty() {
                cfg.nickname = name.to_string();
            }
        } else if cfg.service != name {
            return Err(KeyError::ConfigMissing {
                path: Some(path.to_path_buf()),
                detail: format!(
                    "config service {} does not match --service {name}",
                    cfg.service
                ),
            });
        }
    }
    cfg.check()?;
    Ok(cfg)
}

fn load_incoming_envelopes(dir: &DirectoryConfig) -> Result<Vec<SignedEnvelope>, KeyError> {
    let Some(incoming) = dir.incoming_dir.as_ref() else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    let entries = std::fs::read_dir(incoming).map_err(|e| KeyError::Io {
        path: Some(incoming.clone()),
        detail: format!("read incoming dir: {e}"),
    })?;
    for entry in entries {
        let entry = entry.map_err(|e| KeyError::Io {
            path: Some(incoming.clone()),
            detail: format!("incoming entry: {e}"),
        })?;
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let bytes = std::fs::read(&path).map_err(|e| KeyError::Io {
            path: Some(path.clone()),
            detail: format!("read envelope: {e}"),
        })?;
        let env: SignedEnvelope =
            serde_json::from_slice(&bytes).map_err(|e| KeyError::DirectoryVerify {
                detail: format!("incoming {}: {e}", path.display()),
            })?;
        out.push(env);
    }
    Ok(out)
}

fn load_certificate(dir: &DirectoryConfig) -> Result<QuorumCertificate, KeyError> {
    let Some(path) = dir.certificate_path.as_ref() else {
        return Ok(QuorumCertificate {
            epoch: dir.epoch,
            writer: dir.node,
            votes: Vec::new(),
        });
    };
    let bytes = std::fs::read(path).map_err(|e| KeyError::Io {
        path: Some(path.clone()),
        detail: format!("read certificate: {e}"),
    })?;
    serde_json::from_slice(&bytes).map_err(|e| KeyError::DirectoryVerify {
        detail: format!("certificate JSON: {e}"),
    })
}

fn rotate(cfg: &ServiceKeyConfig, confirm_old_onion: &str) -> Result<(), KeyError> {
    let current = identity::verify_identity(cfg)?;
    if current.onion != confirm_old_onion {
        return Err(KeyError::IdentityMismatch {
            service: cfg.service.clone(),
            expected: confirm_old_onion.to_string(),
            actual: current.onion,
        });
    }
    Err(KeyError::Forbidden {
        detail: format!(
            "rotate of {} is explicit and not completed by this command without operator overlap publication",
            cfg.service
        ),
    })
}

fn print_public_identity(id: &PublicIdentity) -> Result<(), KeyError> {
    print_json(id)
}

fn print_status(status: &SuperviseStatus) -> Result<(), KeyError> {
    let json = status.to_json()?;
    println!("{json}");
    Ok(())
}

fn print_envelope_public(env: &SignedEnvelope) -> Result<(), KeyError> {
    print_json(env)
}

fn print_json<T: serde::Serialize>(value: &T) -> Result<(), KeyError> {
    let json = serde_json::to_string(value).map_err(|e| KeyError::Io {
        path: None,
        detail: format!("json: {e}"),
    })?;
    if looks_like_private_key_material(&json) {
        return Err(KeyError::Forbidden {
            detail: "refusing to print private key material".to_string(),
        });
    }
    println!("{json}");
    Ok(())
}
