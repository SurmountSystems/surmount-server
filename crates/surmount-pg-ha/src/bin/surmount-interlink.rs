//! rustls TLS 1.3 inter-node tunnel. Mutual auth. Fail closed.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use surmount_pg_ha::error::EX_CONFIG;
use surmount_pg_ha::interlink::{self, InterlinkRuntime};

#[derive(Debug, Parser)]
#[command(
    name = "surmount-interlink",
    about = "TLS 1.3 inter-node tunnel (rustls). No Python. No Patroni."
)]
struct InterlinkCli {
    #[arg(long)]
    cert: PathBuf,
    #[arg(long)]
    key: PathBuf,
    #[arg(long, default_value_t = 7443)]
    listen_port: u16,
    #[arg(long)]
    peer_cert: PathBuf,
    #[arg(long)]
    peer_address: Option<String>,
}

fn main() -> ExitCode {
    let cli = InterlinkCli::parse();
    let cfg = InterlinkRuntime {
        cert: cli.cert,
        key: cli.key,
        peer_cert: cli.peer_cert,
        listen_port: cli.listen_port,
        peer_address: cli.peer_address,
    };
    match interlink::run_blocking(cfg) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("surmount-interlink: {err}");
            if err.is_missing_path() {
                ExitCode::from(EX_CONFIG)
            } else {
                ExitCode::from(1)
            }
        }
    }
}
