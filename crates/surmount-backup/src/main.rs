//! Unified PITR backup CLI. Horizon never rustc; dest cargo proves tests.

use std::process::ExitCode;

use surmount_backup::run;

fn main() -> ExitCode {
    match run(std::env::args()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("surmount-backup: {err}");
            ExitCode::from(err.exit_code.min(255) as u8)
        }
    }
}
