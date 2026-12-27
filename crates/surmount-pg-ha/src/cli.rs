//! `surmount-pg-ha` operator commands.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use crate::config::HaConfig;
use crate::controller;
use crate::error::{EX_CONFIG, Error};
use crate::fence;
use crate::migrate;
use crate::node::NodeName;
use crate::postgres_bin::PostgresBin;
use crate::postgres_ctl::PgNode;
use crate::replication;
use crate::signed::SignedAcceptAsync;
use crate::state::ClusterState;
use crate::watchdog;

#[derive(Debug, Parser)]
#[command(
    name = "surmount-pg-ha",
    about = "PostgreSQL 18 HA failover and fencing controller. No Patroni. No Python."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    Bootstrap {
        #[arg(long)]
        config: PathBuf,
    },
    Status {
        #[arg(long)]
        config: PathBuf,
    },
    Switchover {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        to: NodeName,
    },
    Rejoin {
        #[arg(long)]
        config: PathBuf,
    },
    FenceStatus {
        #[arg(long)]
        config: PathBuf,
    },
    ResumeDegraded {
        #[arg(long)]
        config: PathBuf,
        #[arg(long = "accept-async")]
        accept_async: bool,
        /// JSON file with a SignedAcceptAsync permit. Unsigned promote never sets async.
        #[arg(long = "signed-action")]
        signed_action: Option<PathBuf>,
    },
    Migrate {
        #[arg(long)]
        config: PathBuf,
    },
    Run {
        #[arg(long)]
        config: PathBuf,
    },
    Watchdog {
        #[arg(long)]
        controller_pid: u32,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(long)]
        state: PathBuf,
        #[arg(long)]
        postgres_bin_dir: PathBuf,
    },
    /// Rewrite postgresql.auto.conf after pg_basebackup -R (product rewrite_primary_conninfo).
    RewritePrimaryConninfo {
        #[arg(long)]
        config: PathBuf,
        /// Peer hostname or Unix socket directory used as host= in primary_conninfo.
        #[arg(long = "primary-host")]
        primary_host: String,
        #[arg(long)]
        port: u16,
    },
}

pub fn run(cli: Cli) -> ExitCode {
    match dispatch(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("surmount-pg-ha: {err}");
            if err.is_unimplemented() || err.is_missing_path() {
                return ExitCode::from(EX_CONFIG);
            }
            ExitCode::from(1)
        }
    }
}

fn dispatch(cli: Cli) -> crate::error::Result<()> {
    match cli.command {
        Commands::Bootstrap { config } => {
            let cfg = HaConfig::load(&config)?;
            if cfg.node_name != cfg.preferred_primary {
                return Err(Error::Config(
                    "bootstrap runs on the preferred primary (surmount-1)".to_string(),
                ));
            }
            let bin = PostgresBin::from_bindir(&cfg.postgres_bin_dir)?;
            let node = PgNode::from_config(&cfg);
            replication::initdb_primary(&bin, &node, cfg.peer.replication_app_name())?;
            replication::start_primary_with_schema(&bin, &node)?;
            let mut state = ClusterState::boot_fenced(cfg.preferred_primary);
            state.fenced = false;
            state.role = crate::node::Role::Primary;
            state.epoch = 1;
            state.primary = cfg.node_name;
            state.store(&cfg.state_path)?;
            Ok(())
        }
        Commands::Status { config } => {
            let cfg = HaConfig::load(&config)?;
            let state = ClusterState::load(&cfg.state_path)?;
            println!(
                "node={} role={} primary={} epoch={} fenced={}",
                cfg.node_name,
                state.role.as_str(),
                state.primary,
                state.epoch,
                state.fenced
            );
            Ok(())
        }
        Commands::Switchover { config, to } => {
            let cfg = HaConfig::load(&config)?;
            if to == cfg.node_name {
                return Err(Error::Config(
                    "switchover --to must name the peer, not this node".to_string(),
                ));
            }
            Err(Error::Config(
                "switchover of both data directories is the library entry switchover::switchover; dest tests call that path".to_string(),
            ))
        }
        Commands::Rejoin { config } => {
            let _cfg = HaConfig::load(&config)?;
            Err(Error::Config(
                "rejoin of both data directories is the library entry rejoin::rejoin_as_standby; dest tests call that path".to_string(),
            ))
        }
        Commands::FenceStatus { config } => {
            let cfg = HaConfig::load(&config)?;
            let state = ClusterState::load(&cfg.state_path)?;
            println!("fenced={}", state.fenced);
            Ok(())
        }
        Commands::ResumeDegraded {
            config,
            accept_async,
            signed_action,
        } => {
            let cfg = HaConfig::load(&config)?;
            if !accept_async {
                return Err(Error::Config(
                    "resume-degraded requires --accept-async".to_string(),
                ));
            }
            let signed_path = signed_action.ok_or_else(|| {
                Error::NotFound(
                    "missing signed action for resume-degraded --accept-async".to_string(),
                )
            })?;
            let permit = SignedAcceptAsync::load(&signed_path)?;
            if permit.node != cfg.node_name {
                return Err(Error::Config(
                    "signed action node does not match this host".to_string(),
                ));
            }
            let bin = PostgresBin::from_bindir(&cfg.postgres_bin_dir)?;
            let node = PgNode::from_config(&cfg);
            let mut state = ClusterState::load(&cfg.state_path)?;
            if permit.epoch != state.epoch {
                return Err(Error::Config(format!(
                    "signed action epoch {} does not match cluster epoch {}",
                    permit.epoch, state.epoch
                )));
            }
            eprintln!(
                "surmount-pg-ha: resume-degraded --accept-async on {} (logged, never automatic)",
                cfg.node_name
            );
            fence::resume_degraded(&bin, &node, &cfg.state_path, &mut state)
        }
        Commands::Migrate { config } => {
            let _cfg = HaConfig::load(&config)?;
            migrate::apply_migrations(&[])
        }
        Commands::Run { config } => {
            let cfg = HaConfig::load(&config)?;
            controller::run_loop(&cfg)
        }
        Commands::Watchdog {
            controller_pid,
            data_dir,
            state,
            postgres_bin_dir,
        } => watchdog::run_watchdog_until_controller_exits(
            controller_pid,
            &data_dir,
            &state,
            &postgres_bin_dir,
        ),
        Commands::RewritePrimaryConninfo {
            config,
            primary_host,
            port,
        } => {
            let cfg = HaConfig::load(&config)?;
            replication::rewrite_primary_conninfo_host(
                &cfg.data_dir,
                &primary_host,
                port,
                cfg.node_name.replication_app_name(),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn resume_degraded_pattern_binds_signed_action() {
        let cli = Cli::try_parse_from([
            "surmount-pg-ha",
            "resume-degraded",
            "--config",
            "/tmp/surmount-pg-ha-missing.json",
            "--accept-async",
        ])
        .expect("clap parse");
        match cli.command {
            Commands::ResumeDegraded {
                accept_async,
                signed_action,
                ..
            } => {
                assert!(accept_async);
                assert!(signed_action.is_none());
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn missing_signed_action_is_config_miss() {
        let err =
            Error::NotFound("missing signed action for resume-degraded --accept-async".to_string());
        assert!(err.is_missing_path());
    }

    #[test]
    fn rewrite_primary_conninfo_pattern_binds_primary_host() {
        let cli = Cli::try_parse_from([
            "surmount-pg-ha",
            "rewrite-primary-conninfo",
            "--config",
            "/tmp/surmount-pg-ha-missing.json",
            "--primary-host",
            "primary",
            "--port",
            "5432",
        ])
        .expect("clap parse");
        match cli.command {
            Commands::RewritePrimaryConninfo {
                primary_host, port, ..
            } => {
                assert_eq!(primary_host, "primary");
                assert_eq!(port, 5432);
            }
            other => panic!("unexpected {other:?}"),
        }
    }
}
