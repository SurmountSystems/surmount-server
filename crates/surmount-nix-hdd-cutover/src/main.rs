//! dest-nix-hdd-cutover CLI.

use std::process::ExitCode;

use surmount_nix_hdd_cutover::{USAGE, parse_args, run};

fn main() -> ExitCode {
    match parse_args(std::env::args()) {
        Ok(phase) => match run(phase) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("dest-nix-hdd-cutover: {e}");
                ExitCode::from(1)
            }
        },
        Err(e) => {
            eprintln!("dest-nix-hdd-cutover: {e}");
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
