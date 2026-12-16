//! surmount-bus-ingest: run by grok-oss as `ssh surmount-1 surmount-bus-ingest`.
//! Reads one JSON event per stdin line and prints exactly one line per input
//! line: `ok <dedupe_key>`, `dup <dedupe_key>`, or `err <reason>`. Exit 0
//! when every line got ok, dup, or a schema err; exit 1 when a valid line
//! could not be queued (resend it).

use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

use surmount_bus_relay::DEFAULT_INGEST_SOCKET;
use surmount_bus_relay::ingest::{self, IngestStatus};

const USAGE: &str =
    "usage: surmount-bus-ingest [--socket <path>]  (events on stdin, one JSON object per line)";

fn main() -> ExitCode {
    let mut socket = PathBuf::from(DEFAULT_INGEST_SOCKET);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--socket" => match args.next() {
                Some(path) => socket = PathBuf::from(path),
                None => {
                    eprintln!("surmount-bus-ingest: --socket needs a path\n{USAGE}");
                    return ExitCode::from(2);
                }
            },
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("surmount-bus-ingest: unknown argument {other}\n{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    match ingest::run(io::stdin().lock(), io::stdout().lock(), &socket) {
        Ok(IngestStatus::AllAnswered) => ExitCode::SUCCESS,
        Ok(IngestStatus::RelayUnavailable) => ExitCode::from(1),
        Err(e) => {
            eprintln!("surmount-bus-ingest: {e}");
            ExitCode::from(1)
        }
    }
}
