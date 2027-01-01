//! fleet-scanner: write one 0015 fleet-probe framed postcard row.
//! This binary does not open a network listener and is not the session bus.

use std::io::{self, Write};
use std::process::exit;

use fleet_scanner::{ORIGIN_BOUND, encode_fleet_probe};

fn main() {
    match run() {
        Ok(()) => {}
        Err(e) => {
            eprintln!("fleet-scanner: {e}");
            exit(1);
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut session = fleet_scanner::SessionSeq::new();
    let health = fleet_scanner::sample_local_ci_health();
    let fields = fleet_scanner::local_probe_fields_with_health(&health);
    let framed = encode_fleet_probe(session.next_seq(), ORIGIN_BOUND, &fields)?;
    io::stdout().write_all(&framed)?;
    Ok(())
}
