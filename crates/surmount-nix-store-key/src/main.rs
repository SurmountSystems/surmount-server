//! dest Nix store signing key: `ensure --name --secret --public`.

use std::process::exit;

use surmount_nix_store_key::{USAGE, dispatch, parse_args};

fn main() {
    match parse_args(std::env::args()) {
        Ok(mode) => exit(dispatch(mode)),
        Err(e) => {
            eprintln!("surmount-nix-store-key: {e}");
            eprint!("{USAGE}");
            exit(e.exit_code);
        }
    }
}
