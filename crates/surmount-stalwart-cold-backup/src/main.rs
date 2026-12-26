//! Cold backup of `/var/lib/stalwart-mail` onto the extra-disk warm copy.

use std::process::exit;

use surmount_stalwart_cold_backup::{USAGE, run};

fn main() {
    match run(std::env::args()) {
        Ok(()) => {}
        Err(e) => {
            eprintln!("surmount-stalwart-cold-backup: {e}");
            if e.exit_code == 2 {
                eprint!("{USAGE}");
            }
            exit(e.exit_code.min(255));
        }
    }
}
