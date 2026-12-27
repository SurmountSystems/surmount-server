//! Bind the HA DNS control socket. Zone serve over Hickory waits on L2-REG deps.

use std::ffi::OsString;
use std::path::PathBuf;

use surmount_ha_dns::hickory_auth::HickoryAuthZone;
use surmount_ha_dns::{CONTROL_SOCK, USAGE, bind_control};

fn main() {
    std::process::exit(run(std::env::args_os()));
}

fn run<I>(args: I) -> i32
where
    I: IntoIterator<Item = OsString>,
{
    let args: Vec<OsString> = args.into_iter().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{USAGE}");
        return 0;
    }
    let sock = sock_path(&args);
    match bind_control(&sock) {
        Ok(_listener) => {
            eprintln!("surmount-ha-dns: bound {}", sock.display());
            // UDP is loopback until REG dest-eval load.
            let zone = HickoryAuthZone::new();
            match zone.serve_udp_loopback() {
                Ok((addr, _handle)) => {
                    eprintln!("surmount-ha-dns: hickory loopback {addr}");
                    0
                }
                Err(err) => {
                    eprintln!("surmount-ha-dns: hickory {err}");
                    1
                }
            }
        }
        Err(err) => {
            eprintln!("surmount-ha-dns: {err}");
            1
        }
    }
}

fn sock_path(args: &[OsString]) -> PathBuf {
    args.windows(2)
        .find(|w| w[0] == "--control-sock")
        .map(|w| PathBuf::from(&w[1]))
        .unwrap_or_else(|| PathBuf::from(CONTROL_SOCK))
}
