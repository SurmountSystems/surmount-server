//! Contributor setup: nix profile add the scanner, repo-local Git config hooks.

use std::io;
use std::process::exit;

#[path = "../setup.rs"]
mod setup;

fn main() {
    let opts = match setup::parse_args(std::env::args_os()) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("setup-git-hook: {e}");
            eprint!("{}", setup::usage());
            exit(1);
        }
    };
    if opts.help {
        eprint!("{}", setup::usage());
        exit(0);
    }
    let env = match setup::Env::from_process() {
        Ok(e) => e,
        Err(e) => {
            eprintln!("setup-git-hook: {e}");
            exit(1);
        }
    };
    exit(setup::run(
        &opts,
        &env,
        &mut io::stdout(),
        &mut io::stderr(),
    ));
}
