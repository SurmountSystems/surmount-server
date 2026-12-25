//! CLI / Nix ELF builder for the rustc 1.100.1 floor.

use std::env;
use std::process::ExitCode;

use surmount_rustc_floor_check::{nix_out_from_env, run};

fn main() -> ExitCode {
    run(env::args(), nix_out_from_env().as_deref())
}
